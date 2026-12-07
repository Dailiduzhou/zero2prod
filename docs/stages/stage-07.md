# Stage 07：生产级错误处理体系与初版群发接口

> **所属分支**：`stage-07-error-handling`  
> **对应学习内容**：自定义错误封装、错误链排查与故障注入测试（建议在学完 Go 的 `error` 接口、哨兵错误与 `fmt.Errorf("%w", err)` 后阅读）  
> **对比上一阶段变动**：`git diff stage-06-http-client-mock-and-tx..stage-07-error-handling`

---

## 1. 当前阶段现状与新增实现

在 Stage 06 中，遇到数据库或网络错误时我们只能用一堆 `if ...is_err() { return HttpResponse::InternalServerError() }` 硬塞——不仅丢失了底层报错根因，而且路由函数充斥着重复的分支判断。本阶段建立起 Rust 后端最经典的**双层错误处理体系**，并落地初版群发业务接口：

- **`thiserror` + `anyhow` 分层错误体系**：
  - 在 `subscriptions.rs` 与 `subscriptions_confirm.rs` 定义强类型错误枚举（`SubscribeError`、`ConfirmationError`），清晰区分 `400` / `401`（用户可感知契约）与 `500`（内部不可预期错误）；
  - 通过 `error_chain_fmt` 遍历 `std::error::Error::source()`，让 `TracingLogger` 在日志中输出完整 `Caused by:` 根因链，而客户端只收到干净的 HTTP 状态码，绝不泄露内部表名与堆栈。
- **初版期刊群发接口 `POST /newsletters`**：接收 JSON 期刊正文，向所有 `status = 'confirmed'` 的订阅者群发邮件，示范单条脏数据告警跳过而不拖垮整批发送的容错写法。
- **故障注入集成测试**：在 `tests/api/subscriptions.rs` 新增 `subscribe_fails_if_there_is_a_fatal_database_error`，主动执行 `ALTER TABLE ... DROP COLUMN` 破坏测试库表结构，验证异常路径与错误链日志。

### 本阶段新增 / 核心修改文件

| 文件 | 变更类型 | 职责 |
| :--- | :---: | :--- |
| [src/routes/subscriptions.rs](../../src/routes/subscriptions.rs) | 修改 | 引入 `SubscribeError`、`StoreTokenError`、`error_chain_fmt` 与 `ResponseError` 映射 |
| [src/routes/subscriptions_confirm.rs](../../src/routes/subscriptions_confirm.rs) | 修改 | 引入 `ConfirmationError`，路由签名升级为 `Result<HttpResponse, ConfirmationError>` |
| [src/routes/newsletters.rs](../../src/routes/newsletters.rs) | 新增 | 初版 `POST /newsletters` 群发路由、`PublishError` 与已确认订阅者查询 |
| [src/startup.rs](../../src/startup.rs) & [src/routes/mod.rs](../../src/routes/mod.rs) | 修改 | 导出并注册 `POST /newsletters` 路由 |
| [tests/api/subscriptions.rs](../../tests/api/subscriptions.rs) | 修改 | 新增数据库故障注入测试 |
| [tests/api/newsletter.rs](../../tests/api/newsletter.rs) & [helpers.rs](../../tests/api/helpers.rs) | 新增/修改 | 覆盖未确认不发、已确认送达、缺参 `400` 测试，示范 `mount_as_scoped` 作用域 Mock |

---

## 2. 核心工程、测试与文档设计

### ① 错误面向的两个受众：用户 vs 运维/研发
- 写后端错误最容易犯两种极端错误：要么把数据库原生报错直接吐给前端（泄露表结构与 SQL，埋下安全隐患）；要么只回一个干巴巴的 `500` 却不记底层原因（线上炸了无从排查）。
- 本阶段把「展示给客户端的状态码与消息（`ResponseError` + `Display`）」和「写进服务端日志的完整根因链（`Debug` + `error_chain_fmt`）」彻底解耦。

### ② 何时用 `thiserror`，何时用 `anyhow`？（对照 Go 错误处理）
- **`thiserror`（定义枚举错误）**：当调用方（比如 HTTP 路由层）需要根据不同错误原因做**差异化决策**时（例如校验失败返 `400`，Token 不存在返 `401`，其余返 `500`）使用——对应 Go 里的哨兵错误 / `errors.Is` / `errors.As`，但 Rust 的 `match` 编译期保证绝不漏分支。
- **`anyhow`（不透明动态错误）**：当你不关心具体底层是 SQL 错还是网络错、只想附加上下文（`.context("...")`）并一路向上冒泡记录根因链时使用——对应 Go 的 `fmt.Errorf("failed to ...: %w", err)`。

### ③ 故障注入测试 & 作用域 Mock（`mount_as_scoped`）
- 正常路径测试永远发现不了「报错时日志没打出来」或「错误响应泄漏敏感信息」的问题。在隔离临时库里主动 `ALTER TABLE` 制造数据库故障，是成本极低、收益极高的异常回归手段。
- [tests/api/newsletter.rs](../../tests/api/newsletter.rs) 在辅助函数中使用 `mount_as_scoped`，确保创建订阅者时的 Mock 在辅助函数结束时自动卸载，绝不干扰后续正式断言「群发到底发了 0 封还是 1 封邮件」。

---

## 3. 阅读无障碍：本阶段关键 Rust 语言项

| 出现的写法 | 读代码时怎么理解（够用版） | 自行深入查阅 |
| :--- | :--- | :--- |
| `#[derive(thiserror::Error)]` + `#[error(...)]` / `#[from]` | 过程宏，自动帮你实现 `Display`、`std::error::Error` 以及从底层错误到本枚举的 `From` 转换（省掉 `StoreTokenError` 那样的手写样板） | 《Programming Rust》Ch.7, Ch.21<br>`thiserror` 文档 |
| `.context("...")?`（`anyhow::Context`） | 给 `Result` 的错误分支套上一层人类可读的中文/英文业务上下文说明，同时完整保留底层原始错误作为 `source` | 《Programming Rust》Ch.7<br>`anyhow` 文档 |
| `impl std::error::Error` 与 `fn source(&self)` | Rust 标准错误链表协议：`StoreTokenError` 手写这一实现，让你看清 `error_chain_fmt` 是如何顺着 `source()` 一层层打印根因的 | 《Programming Rust》Ch.7<br>`microsoft/RustTraining` (`c-cpp-book`) |
| `impl ResponseError for SubscribeError` | `actix-web` 的扩展点：只要错误类型实现该 Trait，路由函数直接返回 `Result<HttpResponse, MyError>`，框架自动把 `Err` 转成 HTTP 响应并写入追踪日志 | `actix-web` 错误处理文档 |

---

## 4. 本地验证与小练习

```bash
# 运行全部测试（含数据库故障注入与初版群发测试）
cargo test

# 亲眼观察故障注入测试打印的完整 Caused by 错误链 JSON 日志
TEST_LOG=true cargo test subscribe_fails_if_there_is_a_fatal_database_error -- --nocapture

# 离线检查格式、Clippy 与 Rustdoc
cargo fmt --all -- --check
SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open
```

### 思考题
1. **错误链追踪**：运行上面带 `TEST_LOG=true` 的故障注入测试，查看日志里的 `error.cause_chain` 字段，你能清晰分辨出「哪一层是我们用 `.context()` 写的业务上下文」「哪一层是 `sqlx` 返回的 PostgreSQL 原始报错」吗？如果此时客户端拿到的 HTTP 响应体里有没有泄露 `column "email" does not exist`？
2. **Stage 07 群发接口的明显缺陷**：现在 `POST /newsletters` 有两个上线前绝不能忽视的工程隐患（一个是安全，一个是可靠性/性能），你能一眼看出是哪两个吗？（提示：谁都能调用它吗？如果有 10 万订阅者，发到一半第 5000 封超时了怎么办？这正是 Stage 08 密码认证、Stage 09 Session 鉴权与 Stage 10 幂等异步投递将逐层解决的问题！）

---

### 动手练习（建议在本地练习分支 `practice/stage-07` 完成）

#### 练习 1：给 `ConfirmationError` 补充故障注入测试（验证 500 与错误链）

- **任务目标**：模仿 `subscribe_fails_if_there_is_a_fatal_database_error`，为 `GET /subscriptions/confirm` 补充一条数据库异常时的故障注入集成测试。
- **需修改文件**：[tests/api/subscriptions_confirm.rs](../../tests/api/subscriptions_confirm.rs)
- **修改要求**：
  1. 新增测试函数 `confirm_fails_if_there_is_a_fatal_database_error`。
  2. 先通过 `sqlx::query("ALTER TABLE subscription_tokens DROP COLUMN subscription_token;")`（注意：练习中不想改动 `.sqlx/` 时可先用非宏函数 `sqlx::query(...)`！）破坏表结构。
  3. 携带任意 `subscription_token` 请求 `GET /subscriptions/confirm?subscription_token=abc`，断言返回 `500`。
- **参考骨架代码**（追加到 `tests/api/subscriptions_confirm.rs`）：
  ```rust
  #[tokio::test]
  async fn confirm_fails_if_there_is_a_fatal_database_error() {
      let app = spawn_app().await;
      // 提示：使用非宏版 sqlx::query(...) 可避免修改仓库的 .sqlx/ 离线元数据
      sqlx::query("ALTER TABLE subscription_tokens DROP COLUMN subscription_token;")
          .execute(&app.db_pool)
          .await
          .unwrap();

      let response = reqwest::get(format!(
          "{}/subscriptions/confirm?subscription_token=any-token",
          app.address
      ))
      .await
      .unwrap();

      todo!("断言返回状态码为 500，并用 TEST_LOG=true 观察日志中的错误链")
  }
  ```

#### 练习 2：为 `POST /newsletters` 校验空标题返回 `400`（复习 `thiserror` + `ResponseError`）

- **任务目标**：当前 `POST /newsletters` 虽然拒绝缺少 `title` 字段的 JSON，但如果传入 `{"title": "   ", ...}` 仍会发出一封空标题邮件。请给 `PublishError` 新增 `ValidationError(String)` 变体，让空白标题返回 `400 Bad Request`。
- **需改动文件清单**：
  1. **修改** [src/routes/newsletters.rs](../../src/routes/newsletters.rs)：
     - 在 `PublishError` 新增 `#[error("{0}")] ValidationError(String)` 并在 `ResponseError::status_code` 中映射为 `StatusCode::BAD_REQUEST`；
     - 在 `publish_newsletter` 开头校验 `body.title.trim().is_empty()`。
  2. **修改** [tests/api/newsletter.rs](../../tests/api/newsletter.rs)：在 `newsletters_returns_400_for_invalid_data` 的 `test_cases` 中追加空标题用例。
- **参考骨架代码**（`src/routes/newsletters.rs`）：
  ```rust
  #[derive(thiserror::Error)]
  pub enum PublishError {
      #[error("{0}")]
      ValidationError(String),
      #[error(transparent)]
      UnexpectedError(#[from] anyhow::Error),
  }
  // 在 publish_newsletter 入口处：
  // if body.title.trim().is_empty() {
  //     return Err(PublishError::ValidationError("Title cannot be empty.".into()));
  // }
  ```

- **验收标准**：
  ```bash
  cargo fmt --all -- --check
  SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
  cargo test
  SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
  ```
