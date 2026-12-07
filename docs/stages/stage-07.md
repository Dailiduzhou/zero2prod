# Stage 07：生产级错误处理体系与初版群发接口

> 分支：`stage-07-error-handling` ｜ 增量对比：`git diff stage-06-http-client-mock-and-tx..stage-07-error-handling`

---

## 错误的两种受众：客户端 vs 运维与研发

回顾 Stage 06 的 `subscribe()` 和 `confirm()`，路由函数里充斥着大段重复的 `if ...is_err() { return HttpResponse::InternalServerError().finish(); }`——不仅可读性差，更致命的是 **底层报错根因被直接吞掉了** 。

后端错误处理最容易走向两个极端：
- **极端一（过度暴露）** ：把 PostgreSQL 原生报错直接塞进 HTTP 响应体吐给前端，直接泄露表名、列名甚至 SQL 片段，埋下安全隐患；
- **极端二（过度隐藏）** ：只给前端回一个干巴巴的 `500`，服务端日志里却没记下底层错误链，线上炸了只能对着屏幕干瞪眼。

原书第 8 章给出的核心原则非常清晰： **把「面向调用方的契约表示」与「面向运维/研发的排障表示」彻底解耦** 。
- **面向调用方** ：通过 `actix_web::ResponseError` + `Display`，只返回精确的 HTTP 状态码（`400` /`401` /`500`）与安全可控的错误文案；
- **面向运维/研发** ：通过 `Debug` + `error_chain_fmt` 顺着 `std::error::Error::source()` 递归打印完整的 `Caused by:` 根因链，让 `TracingLogger` 自动落进结构化 JSON 日志。

---

## 何时用 `thiserror`，何时用 `anyhow`？（对照 Go 错误处理）

Rust 后端最经典的双层错误组合就是 **`thiserror` + `anyhow`** ，两者的分工非常明确：

1. **`thiserror`（定义强类型错误枚举）** ：当调用方（如 HTTP 路由层）需要根据不同错误原因做 **差异化控制流决策** 时使用。例如 `src/routes/subscriptions.rs` 中的 `SubscribeError`，明确区分 `ValidationError`（映射 `400`）与 `UnexpectedError`（映射 `500`）。它对应 Go 的哨兵错误与 `errors.Is` / `errors.As`，但 Rust 的 `match` 在编译期保证绝不漏分支。
2. **`anyhow`（不透明动态错误）** ：当你不关心底层究竟是 SQL 错还是网络错、只想附加上下文并一路向上冒泡记录根因时使用。通过 `.context("Failed to acquire a Postgres connection from the pool")?` 给底层错误包上一层人类可读的业务语境，同时完整保留原始 `source`——直接类比 Go 的 `fmt.Errorf("failed to ...: %w", err)`。

一旦错误枚举实现了 `ResponseError`，路由函数签名就能从 `-> HttpResponse` 升级为 **`-> Result<HttpResponse, SubscribeError>`** ，通篇用 `?` 直线写到底，主干业务逻辑瞬间清爽。

<details>
<summary>补充：为什么 <code>src/routes/subscriptions.rs</code> 里特意手写了一个 <code>StoreTokenError</code>？</summary>

在 `src/routes/subscriptions.rs` 中，除了用 `#[derive(thiserror::Error)]` 自动生成代码外，还专门保留了一个手写 `impl std::error::Error` 与 `fn source(&self)` 的 `StoreTokenError` 包装类型。这样做的教学意义在于让你一眼看穿：`thiserror` 并没有施展什么黑魔法，它本质上只是替你生成了 `Display`、`Error::source()` 与 `From` 转换的样板代码；而 `error_chain_fmt` 正是靠循环调用 `current.source()` 一层层打印出完整 `Caused by:` 链路。

</details>

---

## 推进第二条用户故事：初版群发接口 `POST /newsletters`

有了成熟的错误处理体系后，本阶段顺势推进第二条用户故事——「博客作者给所有已确认订阅者群发期刊」。打开 `src/routes/newsletters.rs`，我们实现了初版 `POST /newsletters`：
- 接收 JSON 请求体（包含 `title`、`content.html` 与 `content.text`）；
- 只查询 `status = 'confirmed'` 的订阅者，逐条解析为 `SubscriberEmail` 后调用 `EmailClient::send_email`；
- **单条脏数据容错** ：如果数据库里存在历史遗留的非法邮箱格式，代码不会直接让整批群发崩溃，而是通过 `tracing::warn!` 记录错误链并跳过该条记录，继续投递其余订阅者。

> 此时你可以留意一下初版 `POST /newsletters` 留下的两个明显生产隐患：一是 **没有任何身份认证** （互联网上任何人都能调用），二是 **同步循环发信且不幂等** （发到一半超时或重复提交都会出事故）。它们正是 Stage 08、09、10 要逐层攻克的硬骨头。

---

## 故障注入测试与作用域 Mock（`mount_as_scoped`）

只测正常路径（Happy Path），永远发现不了「数据库挂了日志却没打出来」或「500 响应意外泄露了 SQL 报错」的问题。本阶段在测试工程上新增了两个极实用的技巧：

1. **数据库故障注入测试** ：打开 `tests/api/subscriptions.rs` 中的 `subscribe_fails_if_there_is_a_fatal_database_error`，它在当前测试专属的隔离数据库里主动执行 `ALTER TABLE subscription_tokens DROP COLUMN subscription_token;` 人为破坏表结构，再发起请求断言返回 `500`——成本极低，却能真实演练异常路径与错误链日志。
2. **作用域 Mock（`mount_as_scoped`）** ：在 `tests/api/newsletter.rs` 中，准备测试前置条件（「创建一个已确认订阅者」）本身也会触发一次发确认邮件的 HTTP 请求。如果在辅助函数里用普通的 `.mount()`，这个 Mock 会在整个测试期间一直生效，干扰后面正式断言「群发接口到底发了 0 封还是 1 封邮件」。使用 **`mount_as_scoped`** 返回一个守卫变量 `let _mock_guard = ...`，辅助函数一结束守卫就被 `drop`，前置 Mock 自动卸载，彻底隔离前置准备与正式断言！

---

## 本地验证与动手实践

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
1. **错误链追踪** ：运行上面带 `TEST_LOG=true` 的故障注入测试，查看 JSON 日志里的 `error.cause_chain` 字段，分辨哪一层是 `.context()` 写的业务语境、哪一层是 PostgreSQL 原始报错；同时确认客户端拿到的 HTTP 响应体是否泄露了内部表结构。
2. **群发接口的生产隐患** ：假设有 10 万个已确认订阅者，当前 `POST /newsletters` 同步 `for` 循环发信到第 5000 封时网络超时，客户端重试后会出现什么后果？

### 动手练习（建议在本地练习分支 `practice/stage-07` 完成）

#### 练习 1：给 `ConfirmationError` 补充故障注入测试
模仿 `subscribe_fails_if_there_is_a_fatal_database_error`，在 `tests/api/subscriptions_confirm.rs` 新增 `confirm_fails_if_there_is_a_fatal_database_error`，用非宏版 `sqlx::query("ALTER TABLE subscription_tokens DROP COLUMN subscription_token;")` 破坏表结构，请求 `GET /subscriptions/confirm?subscription_token=any-token` 并断言返回 `500`。

<details>
<summary>练习 1 参考骨架代码</summary>

```rust
#[tokio::test]
async fn confirm_fails_if_there_is_a_fatal_database_error() {
    let app = spawn_app().await;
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

</details>

#### 练习 2：为 `POST /newsletters` 校验空标题返回 `400`
当前 `POST /newsletters` 会放行 `{"title": " ", ...}` 这样的空白标题。
1. 修改 `src/routes/newsletters.rs`：给 `PublishError` 新增 `#[error("{0}")] ValidationError(String)` 变体，在 `ResponseError::status_code` 中映射为 `StatusCode::BAD_REQUEST`，并在 `publish_newsletter` 入口校验 `body.title.trim().is_empty()`；
2. 修改 `tests/api/newsletter.rs`：在 `newsletters_returns_400_for_invalid_data` 的表格驱动用例中追加空标题测试，并跑通四件套验收。

<details>
<summary>练习 2 参考骨架代码</summary>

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

</details>

<details>
<summary>延伸查阅：本阶段涉及的 Rust 语言项</summary>

涉及 `std::error::Error` Trait 与 `source()` 错误链、`thiserror` 派生宏、`anyhow::Context` 与 `actix_web::ResponseError` 时，可查阅《Programming Rust》（第 2 版）Ch.7 / Ch.21，以及 `thiserror` /`anyhow` /`actix-web` 官方文档。

</details>
