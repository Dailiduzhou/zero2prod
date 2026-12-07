# Stage 08：密码安全、阻塞隔离与 HTTP Basic Auth

> 分支：`stage-08-password-and-basic-auth` ｜ 增量对比：`git diff stage-07-error-handling..stage-08-password-and-basic-auth`

---

## 先给群发接口上锁：为什么这一阶段暂不引入 Redis？

在 Stage 07 中，`POST /newsletters` 还是一个完全“裸奔”的接口——互联网上任何人都能向全体订阅者群发邮件。要保护它，必须先建立管理员账号体系与密码校验。

原书第 10 章一次性塞进了密码学、异步线程隔离、HTTP Basic Auth、Redis Session 与鉴权中间件，体量非常庞大。本仓库将其拆分为两步： **Stage 08 专注密码学安全、阻塞隔离与无状态 HTTP Basic Auth** （暂不依赖 Redis），Stage 09 再引入 Redis 与浏览器会话体系。

---

## 密码存储的正确姿势：Argon2id + PHC 格式

新增 5 个迁移（`migrations/202108*` 与 `20220312*`）完整呈现了 `users` 表从独立 salt 列演进到 PHC 字段的过程，其中 `password_hash` 列绝不存明文，也 **绝不能用 MD5 或 SHA-256** 。

- **为什么快速哈希是密码存储的大敌？** SHA-256 的设计初衷是算得越快越好，现代 GPU 每秒可以暴力尝试数十亿次；如果还不加随机盐（Salt），攻击者直接查彩虹表就能瞬间撞库。
- **为什么选 Argon2id + PHC？** Argon2id 是密码哈希竞赛冠军算法，刻意消耗大量 CPU 与内存（Memory-hard），极大提高离线暴力破解成本。同时我们以自描述的 **PHC 字符串格式** 存库（形如 `$argon2id$v=19$m=15000,t=2,p=1$<salt>$<hash>`），把算法版本、算力参数、随机盐和摘要全部打包在一条字符串里——未来硬件变强需要调高算力参数时，老密码依然能无缝校验兼容。

---

## 生产级密码校验里的两个隐蔽深坑

打开 `src/authentication/password.rs` 中的 `validate_credentials`，里面藏着两个教科书级的工程防御设计：

### 1. 防时序攻击（Timing Attack）：用户不存在也要算一遍 Dummy Hash
如果代码写成「先查用户 → 查不到直接返回 `401` → 查到了再跑 Argon2 校验」，那么「用户不存在」的响应耗时只有 2ms，而「用户存在但密码错」的响应耗时高达 80ms。攻击者只要统计响应时间差，就能轻松枚举出系统里所有合法管理员用户名！

解法非常优雅：在 `validate_credentials` 中，提前准备一条合法的 **固定 Dummy Hash** 。即便 `get_stored_credentials` 返回 `None`，代码依然用这条 Dummy Hash 完整跑完一次 Argon2 校验，最后再检查 `user_id.ok_or_else(...)`——让「用户不存在」与「密码错误」的耗时完全拉平。

### 2. 异步阻塞隔离：为什么不能直接在 `async fn` 里跑 Argon2？
Tokio 的异步工作线程数量通常等于 CPU 核数，它的设计前提是每个异步任务在两次 `.await` 之间只做极短的 CPU 计算（微秒级）。Argon2 刻意耗时几十到上百毫秒，直接跑在 Tokio 工作线程上会把整个线程彻底卡死，导致其他并发 HTTP 请求全部排队等待、吞吐瞬间雪崩！

因此必须用 `tokio::task::spawn_blocking` 把 Argon2 计算卸荷到 Tokio 专用的阻塞线程池。但直接调用 `spawn_blocking` 会丢失当前请求的 `tracing::Span` 上下文（日志里的 `request_id` 断掉了）。于是我们在 `src/telemetry.rs` 封装了 **`spawn_blocking_with_tracing`** ：在切线程之前先捕获 `tracing::Span::current()`，移交进闭包后再通过 `current_span.in_scope(f)` 恢复上下文，两全其美！

<details>
<summary>补充：如何读懂 <code>spawn_blocking_with_tracing</code> 的泛型签名？</summary>

```rust
pub fn spawn_blocking_with_tracing<F, R>(f: F) -> JoinHandle<R>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
```

- **`FnOnce() -> R`** ：表示传入的闭包 `f` 只会被调用一次，返回类型为 `R`；
- **`Send + 'static`** ：因为闭包会被移交到另一个操作系统线程上异步执行，它必须满足跨线程安全（`Send`），且不能借用可能提前销毁的当前函数栈帧上的局部引用（`'static`）。

</details>

---

## 用 HTTP Basic Auth 保护 `POST /newsletters`

打开 `src/routes/newsletters.rs`，本阶段通过解析 `Authorization: Basic <base64(user:pass)>` 请求头完成鉴权：
- 解析并解码 Header 后，用 `credentials.splitn(2, ':')` 切出用户名与密码（注意用 `splitn(2, ':')` 而不是 `split(':')`，防止密码本身包含冒号导致误切），全程用 `Secret<String>` 包装防泄密；
- 未提供凭证或校验失败时，返回 `401 Unauthorized`，并附带标准响应头 `WWW-Authenticate: Basic realm="publish"`。

<details>
<summary>补充：HTTP Basic Auth 的定位与局限（为何下一阶段要引入 Session？）</summary>

HTTP Basic Auth 是无状态的——每次请求都在 Header 里重传凭证，非常适合内部脚本、CLI 工具或作为学习 Header 鉴权的清晰起点。

但它并不适合面向人类的 Web 管理后台：你不可能让作者每点一个页面都把明文账号密码塞进 Header，也无法方便地做“主动登出”。因此下一阶段（Stage 09）我们将引入 **登录表单 + Redis Session + 鉴权中间件** 。

</details>

---

## 本地验证与动手实践

```bash
# 1. 执行新增的 users 表迁移
SKIP_DOCKER=true ./scripts/init_db.sh

# 2. 运行全部测试（含 Basic Auth 401/200 与 Argon2 校验测试）
cargo test

# 3. 离线检查格式、Clippy 与 Rustdoc
cargo fmt --all -- --check
SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open
```

### 思考题
1. **防时序攻击实战思考** ：阅读 `src/authentication/password.rs` 中的 `validate_credentials`，如果把 Dummy Hash 去掉、在 `get_stored_credentials` 返回 `None` 时直接提前返回 `Err`，攻击者会如何利用响应时间差？
2. **Header 解析边界** ：在 `src/routes/newsletters.rs` 的 `basic_authentication` 中，如果用户的密码本身是 `my:pass:word`，`splitn(2, ':')` 与 `split(':')` 的行为有什么区别？

### 动手练习（建议在本地练习分支 `practice/stage-08` 完成）

#### 练习 1：补充畸形 `Authorization` Header 的边界集成测试
在 `tests/api/newsletter.rs` 新增 `requests_with_malformed_authorization_header_are_rejected`，用表格驱动测试覆盖非 `Basic ` 前缀、非法 Base64 与解码后缺冒号 3 种畸形 Header，断言均干净返回 `401` 且包含 `WWW-Authenticate: Basic realm="publish"`。

<details>
<summary>练习 1 参考骨架代码</summary>

```rust
#[tokio::test]
async fn requests_with_malformed_authorization_header_are_rejected() {
    let app = spawn_app().await;
    let cases = [
        ("Bearer some-jwt", "non-basic scheme"),
        ("Basic not-valid-base64!!!", "invalid base64"),
        ("Basic dXNlcm5hbWUtb25seQ==", "missing colon separator"),
    ];

    for (header_value, description) in cases {
        let response = reqwest::Client::new()
            .post(format!("{}/newsletters", &app.address))
            .header("Authorization", header_value)
            .json(&serde_json::json!({
                "title": "Newsletter title",
                "content": { "text": "body", "html": "<p>body</p>" }
            }))
            .send()
            .await
            .expect("Failed to execute request.");

        todo!("断言状态码为 401 且 WWW-Authenticate 头正确（附带 description 提示）")
    }
}
```

</details>

#### 练习 2：封装生产级 `compute_password_hash` 函数并编写单元测试
当前阶段只有测试助手 `tests/api/helpers.rs` 里生成过密码哈希。请在 `src/authentication/password.rs` 中：
1. 新增 `pub fn compute_password_hash(password: Secret<String>) -> Result<Secret<String>, anyhow::Error>`（补上 `///` 文档注释），使用随机 `SaltString` + `Argon2id` 生成 PHC 格式哈希；
2. 在末尾 `#[cfg(test)] mod tests` 编写单元测试，验证同一明文两次哈希结果不同（Salt 随机），且能被 `verify_password_hash` 校验通过、错误密码被拒；
3. （可选）把 `tests/api/helpers.rs` 中 `TestUser::store` 的重复哈希逻辑改为直接调用该函数，最后跑通四件套验收。

<details>
<summary>延伸查阅：本阶段涉及的 Rust 语言项</summary>

涉及 `tokio::task::spawn_blocking`、`FnOnce`/`Send`/`'static` 闭包约束与 `Secret<T>` 防泄密时，可查阅《Programming Rust》（第 2 版）Ch.14 / Ch.19 / Ch.20，或 [microsoft/RustTraining](https://github.com/microsoft/RustTraining) 的 `c-cpp-book` 与 `async-book`。

</details>
