# Stage 06：外部 HTTP 客户端、Wiremock 模拟测试与数据库事务

> 分支：`stage-06-http-client-mock-and-tx` ｜ 增量对比：`git diff stage-05-domain-and-property-testing..stage-06-http-client-mock-and-tx`

---

## 为什么需要「双重确认（Double Opt-in）」？

到 Stage 05 为止，只要有人填了一个格式合法的邮箱，服务端就直接把它写进订阅表。真实生产环境绝对不能这么干：恶意脚本可以拿别人的邮箱批量提交，让你的发信服务沦为垃圾邮件帮凶，很快就会被邮件服务商拉黑域名。

行业标准解法是 **双重确认（Double Opt-in）** ：
1. 用户提交 `POST /subscriptions` 时，先以 `status = 'pending_confirmation'` 入库，并生成一个随机确认 Token 存入 `subscription_tokens` 表，同时发出一封带确认链接的邮件；
2. 只有当邮箱的真实主人点击邮件里的 `GET /subscriptions/confirm?subscription_token=...` 后，状态才正式变更为 `confirmed`。

为了打通这条完整闭环，本阶段一口气引入了后端开发的三项核心能力： **外部 HTTP 客户端封装** 、 **Wiremock 模拟测试** 与 **零停机迁移 / 数据库事务** 。

---

## 生产级 HTTP 客户端 `EmailClient` 的三个必坑细节

打开 `src/email_client.rs`，我们基于 `reqwest::Client` 封装了对接 Postmark 邮件网关的 `EmailClient`。无论是写 Go（`http.Client`）还是写 Rust（`reqwest::Client`），调外部 HTTP 接口都有三个高频生产坑：

1. **必须复用连接池** ：把 `reqwest::Client` 放在 `EmailClient` 结构体里长期持有，不要每次发请求都新建客户端，否则会丢失 TCP/TLS 连接复用，高并发下迅速耗尽本地端口。
2. **必须显式设置超时** ：Go 的 `http.DefaultClient` 和 Rust 的 `reqwest::Client::new()` 默认都 **没有超时** ！下游邮件服务一旦网络黑洞或卡死，请求就会无限挂起拖垮整个服务。因此 `EmailClient::new` 强制要求外部传入 `timeout: Duration`。
3. **必须显式检查 HTTP 状态码** ：`reqwest` 只把网络断连、DNS 失败或超时视为 `Err`；哪怕上游返回 `500 Internal Server Error` 或 `401 Unauthorized`，`.send().await` 依然返回 `Ok(Response)`！因此必须在末尾显式调用 **`.error_for_status()?`** 把 4xx/5xx 转为错误。

---

## 如何优雅地测「调用第三方外部 API」？引入 `wiremock`

写 `EmailClient` 和订阅流程测试时，绝不能真的往公网 Postmark 发邮件——不仅慢、花钱、断网就挂，而且你根本没法按需复现「上游返回 500」或「上游延迟 3 分钟超时」等故障场景。

本阶段引入 **`wiremock::MockServer`** ：它会在本地随机端口拉起一个轻量级假 HTTP 服务器。打开 `src/email_client.rs` 末尾的单元测试，它让我们在无外网环境下毫秒级覆盖了 4 类场景：
- **契约校验** ：通过自定义 `SendEmailBodyMatcher` 验证出站请求的 Header（`X-Postmark-Server-Token`）与 JSON 字段名（`From`/`To`/`Subject`/`HtmlBody`/`TextBody`）完全符合 Postmark 协议；
- **正常路径** ：模拟 `200 OK`；
- **服务端错误** ：模拟 `500`，验证 `.error_for_status()?` 生效；
- **超时保护** ：用 `.set_delay(Duration::from_secs(180))` 模拟慢响应，验证客户端在配置的 `200ms` 内果断超时返回 `Err`。

而在集成测试（`tests/api/helpers.rs`、`tests/api/subscriptions.rs` 与 `tests/api/subscriptions_confirm.rs`）中，`TestApp` 会自动挂载一个本地 `MockServer`，并用 `linkify` 从模拟收到的邮件正文中提取确认链接，真实点击完成「订阅 → 收信 → 点击确认 → 查库状态变为 `confirmed`」的全链路闭环！

<details>
<summary>补充：为什么 <code>SendEmailRequest&lt;'a&gt;</code> 要写生命周期 <code>'a</code>？</summary>

在 `src/email_client.rs` 中，序列化请求体定义如下：

```rust
#[derive(serde::Serialize)]
#[serde(rename_all = "PascalCase")]
struct SendEmailRequest<'a> {
    from: &'a str,
    to: &'a str,
    subject: &'a str,
    html_body: &'a str,
    text_body: &'a str,
}
```

如果字段写成 `String`，每次发邮件前都要把传入的 `&str` 全部 `.to_owned()` 拷贝一遍再序列化；而结构体里存放借用引用 `&str` 时，Rust 要求标注生命周期 `'a`，向编译器声明「`SendEmailRequest` 的存活时间不会超过它借用的原始字符串」，从而实现零拷贝序列化。

</details>

---

## 零停机表结构变更与数据库事务（ACID）

### 1. 给存量表加非空列：为什么拆成 3 个迁移文件？
直接对已有数据的 `subscriptions` 表执行 `ALTER TABLE subscriptions ADD COLUMN status TEXT NOT NULL` 会立刻报错，而且在滚动发布期间，老版本应用容器还在执行不带 `status` 列的旧 `INSERT` 语句。

查看 `migrations/20210307*` 的三个迁移文件，它示范了生产环境经典的 **渐进式零停机迁移** 套路：
1. 先新增 **可空** 的 `status` 列（兼容正在运行的老版本二进制）；
2. 在一个 SQL 事务中为存量历史数据回填 `status = 'confirmed'`，再收紧为 `NOT NULL`；
3. 新建外键关联 `subscriptions(id)` 的 `subscription_tokens` 表。

### 2. 用 `sqlx::Transaction` 保证「写订阅者 + 写 Token」原子成功
打开 `src/routes/subscriptions.rs`，现在一次订阅要写两张表：先插入 `subscriptions`，再插入 `subscription_tokens`。如果第一条成功、第二条因网络抖动失败，数据库里就会留下一个永远没有确认 Token 的半成品僵尸记录。

因此我们通过 `pool.begin().await` 开启 **数据库事务（Transaction）** ，把两条写入绑在一起，两步都成功后再调用 `transaction.commit().await`。

Rust 在这里有一个比 Go 更省心的 **RAII 自动回滚** 优势：在 Go 中常要小心写 `defer tx.Rollback()` 防止提前 return 忘记回滚；在 Rust 中，`sqlx::Transaction` 实现了 `Drop`——只要中途出错提前返回、没走到 `commit()`，变量离开作用域时就会自动回滚，绝不会泄露未提交事务。

<details>
<summary>补充：数据库事务 ACID 四大特性速览</summary>

如果尚未系统学过数据库事务，先抓住这 4 个核心保证即可顺畅读懂代码：
- **A（原子性 Atomicity）** ：事务内的多条 SQL 要么全部生效，要么全部回滚，不留半成品脏状态；
- **C（一致性 Consistency）** ：事务前后都满足外键、唯一索引、`NOT NULL` 等全部约束；
- **I（隔离性 Isolation）** ：并发事务彼此隔离，防止互相读到未提交的中间状态；
- **D（持久性 Durability）** ：一旦 `COMMIT` 成功，数据即持久落盘，进程崩溃也不会丢失。

</details>

<details>
<summary>补充：本阶段为什么在 <code>src/startup.rs</code> 抽出了 <code>Application</code> 与 <code>ApplicationBaseUrl</code>？</summary>

随着依赖变多（`PgPool`、`EmailClient`、`base_url`），生产入口 `src/main.rs` 和测试助手 `tests/api/helpers.rs` 装配服务的重复代码越来越多。本阶段把整套装配逻辑统一收口到 `Application::build(configuration)` 中，让生产与测试共用同一份构造代码。

同时，`application.base_url` 被包装成 Newtype `pub struct ApplicationBaseUrl(pub String);` 再放进 `actix-web` 的 `app_data`——因为 `actix-web` 内部是按 **类型（`TypeId`）** 索引全局数据的，如果直接塞裸 `String`，以后再注册第二个 `String` 配置就会把前一个静默覆盖掉。

</details>

---

## 本地验证与动手实践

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
1. **事务边界思考** ：观察 `src/routes/subscriptions.rs` 中的 `subscribe()`，为什么是先 `transaction.commit().await` 提交数据库事务， **然后再** 调用 `send_confirmation_email()`，而不是把发邮件也包进数据库事务里？如果把外部 HTTP 请求放进数据库事务会带来什么线上隐患？
2. **自定义 Mock 匹配器** ：在 `src/email_client.rs` 中，`SendEmailBodyMatcher` 为什么只检查了 `From`/`To`/`Subject`/`HtmlBody`/`TextBody` 五个键存在，而没有写死具体文案字符串？

### 动手练习（建议在本地练习分支 `practice/stage-06` 完成）

#### 练习 1：为 `EmailClient` 补充「上游返回 401 鉴权失败」的 Mock 单元测试
在 `src/email_client.rs` 的 `mod tests` 中新增 `send_email_fails_if_the_server_returns_401`，挂载一个返回 `401` 的 `Mock`，验证 `email_client.send_email(...)` 返回 `Err`。

<details>
<summary>练习 1 参考骨架代码</summary>

```rust
#[tokio::test]
async fn send_email_fails_if_the_server_returns_401() {
    let mock_server = MockServer::start().await;
    let email_client = email_client(mock_server.uri());

    // 提示：挂载 ResponseTemplate::new(401)
    todo!("挂载 401 Mock，调用 send_email 并断言返回 Err")
}
```

</details>

#### 练习 2：将 `GET /subscriptions/confirm` 升级为「一次性 Token + 事务原子消费」
当前 `src/routes/subscriptions_confirm.rs` 只把订阅者状态更新为 `confirmed`，没有删除已消费的 `subscription_token`，导致确认链接可以被无限次重复点击。
1. 修改 `src/routes/subscriptions_confirm.rs`：在 `confirm()` 中通过 `pool.begin().await` 开启事务，在同一事务内完成「更新状态为 `confirmed`」与「删除 `subscription_tokens` 对应记录」（练习中删除 SQL 可使用非宏版 `sqlx::query("DELETE FROM subscription_tokens WHERE subscription_token = $1")`，无需重新生成 `.sqlx/` 离线元数据），两步都成功后提交事务；
2. 修改 `tests/api/subscriptions_confirm.rs`：新增 `confirmation_token_cannot_be_reused_and_unknown_token_returns_401`，验证未知 Token 返回 `401`，且真实确认链接首次访问返回 `200`、第二次重复访问返回 `401`，最后跑通四件套验收。

<details>
<summary>练习 2 参考骨架代码</summary>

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

</details>

<details>
<summary>延伸查阅：本阶段涉及的 Rust 语言项</summary>

涉及结构体生命周期 `'a`、匿名生命周期 `'_`、为自定义类型实现第三方 Trait（`wiremock::Match`）、`Drop`（RAII）与 Newtype 包装时，可查阅《Programming Rust》（第 2 版）Ch.5 / Ch.9 / Ch.11 / Ch.13，或 [microsoft/RustTraining](https://github.com/microsoft/RustTraining) 的 `c-cpp-book` 与 `rust-patterns-book`。

</details>
