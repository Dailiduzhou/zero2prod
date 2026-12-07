# Stage 06：外部 HTTP 客户端、Wiremock 模拟测试与数据库事务

> **所属分支**：`stage-06-http-client-mock-and-tx`  
> **对应学习内容**：HTTP 客户端与超时控制、Mock 模拟测试、零停机表结构变更与数据库事务（建议在学完 HTTP 客户端与 Mock 测试概念后阅读；如尚未系统学过数据库事务，直接先看第 2 节中的 ACID 速览即可）  
> **对比上一阶段变动**：`git diff stage-05-domain-and-property-testing..stage-06-http-client-mock-and-tx`

---

## 1. 当前阶段现状与新增实现

真实邮件订阅系统不会在用户一提交邮箱就直接群发，而是采用**双重确认（Double Opt-in）**流程：提交后先存为 `pending_confirmation` 并发送确认邮件，用户点击确认链接后才变为 `confirmed`。本阶段打通这一完整业务闭环：

- **生产级 HTTP 客户端 `EmailClient`**：基于 `reqwest::Client` 复用连接池、强制配置超时、隔离敏感 Token，并通过 `wiremock` 在无外网环境下覆盖正常、500 失败、超时与请求体契约 4 类测试。
- **渐进式数据库迁移（3 个新迁移）**：示范生产环境如何安全给存量表加非空列（新增可空列 → 事务回填 → 加 `NOT NULL`），并新建外键关联的 `subscription_tokens` 表。
- **数据库事务原子提交**：在 `POST /subscriptions` 中使用 `sqlx::Transaction` 将「写入待确认订阅者」和「写入随机确认 Token」绑在同一个原子事务内。
- **订阅确认接口 `GET /subscriptions/confirm`**：校验 URL 中的 `subscription_token`，把状态更新为 `confirmed`；并在 `src/startup.rs` 中重构出统一的 `Application` 启动封装。

### 本阶段新增 / 核心修改文件

| 文件 | 变更类型 | 职责 |
| :--- | :---: | :--- |
| [src/email_client.rs](../../src/email_client.rs) | 新增 | `EmailClient` 实现（连接池、超时、`SendEmailRequest<'a>`）+ 4 个 `wiremock` 单元测试 |
| [src/routes/subscriptions_confirm.rs](../../src/routes/subscriptions_confirm.rs) | 新增 | `GET /subscriptions/confirm` 端点：反查 Token 并确认订阅 |
| [src/routes/subscriptions.rs](../../src/routes/subscriptions.rs) | 修改 | 引入 `sqlx::Transaction` 事务、25 位随机 Token 生成与发信逻辑 |
| [src/startup.rs](../../src/startup.rs) & [src/main.rs](../../src/main.rs) | 修改 | 抽出 `Application` 结构体与 `ApplicationBaseUrl` Newtype，统一生产与测试装配 |
| [src/configuration.rs](../../src/configuration.rs) & `configuration/*.yaml` | 修改 | 新增 `EmailClientSettings` 与 `application.base_url` 配置 |
| `migrations/20210307*`（3 个迁移） | 新增 | `subscriptions.status` 两步零停机迁移 + `subscription_tokens` 表 |
| [tests/api/helpers.rs](../../tests/api/helpers.rs)、[subscriptions.rs](../../tests/api/subscriptions.rs)、[subscriptions_confirm.rs](../../tests/api/subscriptions_confirm.rs) | 修改/新增 | 挂载本地 `MockServer`、`linkify` 提取确认链接，完成订阅→收信→点击确认端到端测试 |

---

## 2. 核心工程、测试与文档设计

### ① HTTP 客户端的必坑细节（Go ↔ Rust 共通）
- 在 Go 里 `http.DefaultClient` 默认**没有超时**，下游服务一卡死就会耗尽 Goroutine；Rust 的 `reqwest::Client::new()` 同样默认无超时。因此 `EmailClient::new` 强制要求传入 `timeout: Duration`，且复用同一个 `Client` 享受连接池。
- 另一个常见盲区：`reqwest` 只把网络断连/超时视为 `Err`，收到 `500 Internal Server Error` 时仍返回 `Ok(Response)`，因此必须显式 `.error_for_status()?`。

### ② 如何优雅地测「调用第三方外部 API」？
- 集成测试绝不能真的往公网 Postmark 发邮件（慢、贵、没网就挂、没法稳定复现 500 和超时）。
- `wiremock::MockServer` 在本地随机端口起一个轻量级假 HTTP 服务器：既能验证出站请求头/JSON 字段是否符合契约（自定义 `SendEmailBodyMatcher`），也能一行代码模拟 `500` 或 `180 秒延迟` 精准测试超时保护！

### ③ 零停机表变更 + 数据库事务（ACID 速览）与 RAII 兜底
- **零停机迁移**：生产环境滚动发布时，老版本二进制可能还在跑不带 `status` 列的 `INSERT`。先加可空列 → 升级代码 → 再在事务内回填并收紧 `NOT NULL`，是后端数据库演进的经典套路。
- **数据库事务与 ACID 速览**（尚未学过事务的同学先掌握这 4 点即可读懂代码）：
  - **A（原子性 Atomicity）**：一个事务里的多条 SQL 要么全部成功，要么全部撤销（回滚），绝不留下“订阅者写进去了、确认 Token 没写进去”的半成品脏状态；
  - **C（一致性 Consistency）**：事务前后都满足外键、唯一索引、`NOT NULL` 等约束；
  - **I（隔离性 Isolation）**：多个并发事务彼此隔离，防止互相读到未提交的半成品数据；
  - **D（持久性 Durability）**：一旦 `COMMIT` 成功，数据即持久落盘，进程崩溃也不丢失。
- **RAII 自动回滚**：在 Go 里常要小心写 `defer tx.Rollback()` 防止忘记回滚；在 Rust 中，`sqlx::Transaction` 实现 `Drop`——只要中途提前返回没走到 `transaction.commit().await`，离开作用域时会自动回滚，把资源安全交由编译器与析构语义兜底。

---

## 3. 阅读无障碍：本阶段关键 Rust 语言项

| 出现的写法 | 读代码时怎么理解（够用版） | 自行深入查阅 |
| :--- | :--- | :--- |
| `struct SendEmailRequest<'a> { from: &'a str, ... }` | 结构体里存放借用引用时需要标注生命周期 `'a`，向编译器声明「本结构体存活时间不会超过它借用的字符串」，零拷贝序列化 | 《Programming Rust》Ch.5<br>`microsoft/RustTraining` (`c-cpp-book`) |
| `impl wiremock::Match for SendEmailBodyMatcher` | 为自己的类型实现第三方库定义的 Trait（对应 Go 的隐式接口实现，但 Rust 要求显式 `impl Trait for Type`） | 《Programming Rust》Ch.11<br>`microsoft/RustTraining` (`c-cpp-book`) |
| `Transaction<'_, Postgres>` 与 `Drop`（RAII） | `'_` 是匿名生命周期占位符，省略具体命名；未显式 `commit()` 的事务在变量离开作用域时通过 `Drop` 自动回滚 | 《Programming Rust》Ch.13<br>`microsoft/RustTraining` (`c-cpp-book`) |
| `pub struct ApplicationBaseUrl(pub String);` | 用 Newtype 包装配置字符串再放进 `actix-web` 的 `app_data`，防止以后再注册别的 `String` 全局数据时相互覆盖 | 《Programming Rust》Ch.9<br>`microsoft/RustTraining` (`rust-patterns-book`) |

---

## 4. 本地验证与小练习

```bash
# 1. 执行新增的 3 个数据库迁移
SKIP_DOCKER=true ./scripts/init_db.sh

# 2. 运行全部单元测试（含 wiremock）与端到端集成测试
cargo test

# 3. 离线检查格式、Clippy 与 Rustdoc
cargo fmt --all -- --check
SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open
```

### 思考题
1. **事务边界思考**：观察 [src/routes/subscriptions.rs](../../src/routes/subscriptions.rs) 中的 `subscribe()`，为什么是先 `transaction.commit().await` 提交数据库事务，**然后再**调用 `send_confirmation_email()`，而不是把网络发信也包进数据库事务里？如果把外部 HTTP 请求放进数据库事务会带来什么线上隐患？
2. **自定义 Mock 匹配器**：在 [src/email_client.rs](../../src/email_client.rs) 中，`SendEmailBodyMatcher` 为什么只检查了 `From`/`To`/`Subject`/`HtmlBody`/`TextBody` 五个键存在，而没有写死具体文案字符串？

---

### 动手练习（建议在本地练习分支 `practice/stage-06` 完成）

#### 练习 1：为 `EmailClient` 补全「上游返回 401 鉴权失败」的 Mock 单元测试（训练外部依赖 Mock）

- **任务目标**：验证当上游邮件服务的 API Token 错误返回 `401 Unauthorized` 时，`EmailClient::send_email` 会正确返回 `Err` 而不是误判成功。
- **需修改文件**：[src/email_client.rs](../../src/email_client.rs)
- **修改要求**：
  1. 在 `mod tests` 中新增异步单元测试 `send_email_fails_if_the_server_returns_401`。
  2. 挂载一个返回 `401` 的 `Mock`，调用 `email_client.send_email(...)` 并用 `claims::assert_err!` 断言失败。
- **参考骨架代码**（追加到 `src/email_client.rs` 的 `mod tests` 中）：
  ```rust
  #[tokio::test]
  async fn send_email_fails_if_the_server_returns_401() {
      let mock_server = MockServer::start().await;
      let email_client = email_client(mock_server.uri());

      // 提示：挂载 ResponseTemplate::new(401)
      todo!("挂载 401 Mock，调用 send_email 并断言返回 Err")
  }
  ```

#### 练习 2：将 `GET /subscriptions/confirm` 升级为「一次性 Token + 事务原子消费」（亲手写数据库事务）

- **任务目标**：当前 [src/routes/subscriptions_confirm.rs](../../src/routes/subscriptions_confirm.rs) 只把订阅者状态更新为 `confirmed`，却没有清理已消费的 `subscription_token`，导致同一个确认链接可以被无限次重复点击。请亲手为确认端点引入 `sqlx::Transaction`，在同一个原子事务内完成「更新状态 + 消费删除 Token」。
- **需改动文件清单**：
  1. **修改** [src/routes/subscriptions_confirm.rs](../../src/routes/subscriptions_confirm.rs)：
     - 在 `confirm()` 中使用 `pool.begin().await` 开启事务；
     - 在同一事务内执行更新 `subscriptions.status = 'confirmed'` 与删除 `subscription_tokens` 对应记录（提示：练习中新增删除 SQL 可用非宏函数 `sqlx::query("DELETE FROM subscription_tokens WHERE subscription_token = $1").bind(...).execute(&mut *transaction).await`，这样无需重新生成 `.sqlx/` 离线元数据！）；
     - 两步都成功后调用 `transaction.commit().await`。
  2. **修改** [tests/api/subscriptions_confirm.rs](../../tests/api/subscriptions_confirm.rs)：
     - 新增集成测试 `confirmation_token_cannot_be_reused_and_unknown_token_returns_401`：验证未知 Token 返回 `401`；且真实订阅后的确认链接第一次访问返回 `200`，第二次重复访问返回 `401`。
- **参考骨架代码**（`src/routes/subscriptions_confirm.rs` 新增删除助手函数）：
  ```rust
  use sqlx::{Postgres, Transaction};

  async fn delete_subscription_token(
      transaction: &mut Transaction<'_, Postgres>,
      subscription_token: &str,
  ) -> Result<(), sqlx::Error> {
      // 提示：使用非宏版 sqlx::query("DELETE FROM subscription_tokens WHERE subscription_token = $1")
      // 绑定 subscription_token 并在 &mut **transaction 上执行
      todo!("在事务内删除已使用的确认 Token")
  }
  ```

- **验收标准**：
  ```bash
  cargo fmt --all -- --check
  SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
  cargo test
  SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
  ```
