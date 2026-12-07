# Stage 08：密码安全（Argon2id）、异步阻塞隔离与 HTTP Basic Auth

> **所属分支**：`stage-08-password-and-basic-auth`  
> **对应学习内容**：密码存储安全、异步并发调度、无状态 HTTP 请求头认证（建议在学完鉴权基础概念后阅读）  
> **对比上一阶段变动**：`git diff stage-07-error-handling..stage-08-password-and-basic-auth`

---

## 1. 当前阶段现状与新增实现

Stage 07 中谁都可以直接调用 `POST /newsletters` 群发邮件。为了循序渐进、避免一口气同时啃「密码学 + Redis + Session + 鉴权中间件 + HTML 后台」，本阶段先**保留 `POST /newsletters` 的 JSON API 契约**，专注把**身份认证的底座**打牢（暂不引入 Redis）：

- **`users` 表演进迁移（5 个迁移）**：完整呈现密码存储字段从明文/独立 salt 列演进到 **PHC 自描述字符串**的过程，并预置本地体验账号。
- **Argon2id 密码校验与时序攻击防护**：新增 `src/authentication/password.rs`，使用抗 GPU 暴力破解的 `Argon2id` 验证密码；即使用户名不存在，依然执行一次伪造哈希校验（Dummy Hash），杜绝攻击者通过响应耗时差异枚举有效用户名。
- **异步与阻塞线程池隔离**：在 `src/telemetry.rs` 新增 `spawn_blocking_with_tracing`，把耗时几十毫秒的 CPU 密集型密码运算投递到专用阻塞线程池，同时把当前 `tracing::Span` 透传进阻塞线程，防止链路日志断链。
- **HTTP Basic Auth 保护群发接口**：在 `POST /newsletters` 解析 `Authorization: Basic <base64(user:pass)>` 请求头；未认证或凭据非法时统一返回 `401 Unauthorized` 与 `WWW-Authenticate: Basic realm="publish"`。

### 本阶段新增 / 核心修改文件

| 文件 | 变更类型 | 职责 |
| :--- | :---: | :--- |
| [src/authentication/mod.rs](../../src/authentication/mod.rs) & [password.rs](../../src/authentication/password.rs) | 新增 | `Credentials`、`AuthError`、`validate_credentials`（Argon2id + Dummy Hash 防时序攻击） |
| [src/telemetry.rs](../../src/telemetry.rs) | 修改 | 新增 `spawn_blocking_with_tracing`，安全隔离 CPU 密集任务并透传 Span |
| [src/routes/newsletters.rs](../../src/routes/newsletters.rs) | 修改 | 新增 `PublishError::AuthError`（401 + `WWW-Authenticate`）与 `basic_authentication` 解析 |
| `migrations/202108*` & `20220312*`（5 个迁移） | 新增 | `users` 表演进历史与本地学习用默认管理员账号（`admin` / `everythinghastostartsomewhere`） |
| [tests/api/helpers.rs](../../tests/api/helpers.rs) & [tests/api/newsletter.rs](../../tests/api/newsletter.rs) | 修改 | 新增 `TestUser` 随机隔离测试账号，补充缺失头/用户不存在/错密码/非法头 4 类 401 测试 |

---

## 2. 核心工程、测试与文档设计

### ① 为什么密码不能用 SHA-256，而要用 Argon2id + PHC？
- **抗暴力破解**：SHA-256 追求算得越快越好，拖库后 GPU 每秒可碰撞数百亿次；密码存储必须选用故意「慢且吃内存」的算法（如 `Argon2id`、`scrypt`、`bcrypt`）并为每个用户生成随机盐（Salt）抵御彩虹表。
- **PHC 格式的长期可演进性**：形如 `$argon2id$v=19$m=15000,t=2,p=1$<salt>$<hash>` 的字符串把算法名、版本、内存/迭代参数、盐和密文全部自描述编码在一起——未来硬件变强需要调大 `m=65536` 时，旧用户依然能无感验证并在登录时平滑升级哈希，无需改表结构。
- **防时序攻击（Timing Attack）**：如果用户名不存在就 1ms 直接返回 `401`，而用户名存在但密码错了需要跑 50ms Argon2 才返回 `401`，攻击者光靠测响应时间就能撞出所有真实用户名。用 Dummy Hash 让两条路径耗时一致，是生产鉴权的重要细节。

### ② 协作式 Tokio 调度 vs 抢占式 Go Goroutine（为什么必须用 `spawn_blocking`？）
- 在 Go 1.14+ 中，运行时支持基于信号的抢占调度，在请求里跑几十毫秒 `bcrypt` 通常不会把同 OS 线程上的其他协程彻底饿死。
- Rust 的 Tokio 是**协作式多任务调度**：任务只有在 `.await` 点才会让出工作线程。如果直接在 `async fn` 里同步跑耗时 50ms 的 Argon2 校验，会直接锁死整个 Tokio 工作线程，导致同线程上的其他 HTTP 请求全部卡顿！因此 CPU 密集计算必须用 `spawn_blocking` 丢到独立阻塞线程池。

### ③ 无状态 Header 认证（Basic Auth / JWT）的定位与安全红线
- 本阶段保留了 JSON API，使用标准 HTTP 请求头携带认证信息（与大家在 Go 项目里熟悉的 `Authorization: Bearer <JWT>` 属于同一类无状态 Header 鉴权思路）。但 Basic Auth 每次请求都会在请求头里明文（Base64 仅编码不加密）传输密码，只适合服务端内部调用或配合 HTTPS 的短期过渡——下一阶段（Stage 09）我们会把它演进为更适合后台管理系统的 **Redis Session + Cookie** 鉴权。
- **生产安全红线警示**：本仓库的 `migrations/20220312175058_seed_user.sql` 写入了公开已知密码的 `admin` 账号，`configuration/base.yaml` 也含默认本地密钥——这些**仅限本地学习与测试体验**！真实生产环境严禁把默认弱口令或明文密钥提交进 Git 仓库或 SQL 迁移（应呼应 Stage 03 的 12-Factor 原则，通过安全初始化脚本或 KMS / 环境变量注入）。

---

## 3. 阅读无障碍：本阶段关键 Rust 语言项

| 出现的写法 | 读代码时怎么理解（够用版） | 自行深入查阅 |
| :--- | :--- | :--- |
| `spawn_blocking_with_tracing(move \|\| ...)` + `Send + 'static` | 把闭包送到另一个线程执行时，Rust 要求捕获的数据可安全跨线程发送（`Send`）且不借用即将销毁的局部栈变量（`'static`） | 《Programming Rust》Ch.19, Ch.20<br>`microsoft/RustTraining` (`async-book`) |
| `impl ResponseError` 自定义 `error_response(&self)` | Stage 07 只覆写了 `status_code()`；本阶段需要往 `401` 响应里附加 `WWW-Authenticate` 头，因此直接覆写更底层的 `error_response()` | `actix-web` 错误处理文档 |
| `splitn(2, ':')` 与 `.strip_prefix("Basic ")` | 字符串切片零拷贝拆分：`splitn(2, ':')` 最多切一刀，确保密码里包含 `:` 也不会被误切；`strip_prefix` 返回 `Option<&str>` | 《Programming Rust》Ch.17<br>Rust 标准库 `str` |
| `tracing::Span::current().record(...)` | 先在 `#[tracing::instrument(fields(user_id=Empty))]` 预留空字段，等认证完成后再把真实 `user_id` 填进当前请求的 Span | `tracing` 官方文档 |

---

## 4. 本地验证与小练习

```bash
# 1. 启动 PostgreSQL 并执行本阶段新增的 5 个 users 迁移
docker compose up -d
SKIP_DOCKER=true ./scripts/init_db.sh

# 2. 运行全部单元测试与集成测试（含 4 个 Basic Auth 401 测试）
cargo test

# 3. 离线检查格式、Clippy 与 Rustdoc
cargo fmt --all -- --check
SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open
```

### 思考题
1. **Span 透传实验**：在 [src/telemetry.rs](../../src/telemetry.rs) 中，如果把 `spawn_blocking_with_tracing` 改成直接调用 `actix_web::rt::task::spawn_blocking(f)`（不调用 `current_span.in_scope`），用 `TEST_LOG=true cargo test invalid_password_is_rejected -- --nocapture` 观察日志，`Verify password hash` 这个 Span 还会挂载在同一个 `request_id` 下吗？
2. **Basic Auth 的局限**：为什么生产环境的 Web 管理后台通常不会让浏览器长期保存账号密码、每次发 `Authorization: Basic ...` 请求，而是转向 Session Cookie 或短期 Access Token + Refresh Token？

---

### 动手练习（建议在本地练习分支 `practice/stage-08` 完成）

#### 练习 1：增强 `basic_authentication` 校验并补齐单元测试（亲手改写认证解析逻辑）

- **任务目标**：观察 [src/routes/newsletters.rs](../../src/routes/newsletters.rs) 中的 `basic_authentication()`——如果客户端发送 `Basic Og==`（Base64 解码为 `":"`，即空用户名和空密码），当前函数会顺利返回 `Ok(Credentials { username: "", password: "" })`，白白浪费一次数据库查询和 50ms Argon2 哈希运算！请改进 `basic_authentication` 提前拦截空用户名或空密码，并编写毫秒级单元测试覆盖所有畸形请求头边界。
- **需修改文件**：[src/routes/newsletters.rs](../../src/routes/newsletters.rs)
- **修改要求**：
  1. 在 `basic_authentication` 中校验 `username.is_empty()` 或 `password.is_empty()`，任一为空直接返回 `Err`（`anyhow::bail!(...)`）。
  2. 在 `src/routes/newsletters.rs` 末尾新增 `#[cfg(test)] mod tests`，覆盖至少 4 类边界：缺失 `Authorization` 头、非 `Basic ` 前缀、缺少冒号分隔符、空用户名/空密码（`Basic Og==`），以及合法头解析成功。
- **参考骨架代码**（追加到 `src/routes/newsletters.rs` 末尾）：
  ```rust
  #[cfg(test)]
  mod tests {
      use super::basic_authentication;
      use actix_web::http::header::{HeaderMap, HeaderName, HeaderValue};
      use base64::Engine;
      use claims::{assert_err, assert_ok};

      #[test]
      fn empty_username_or_password_is_rejected() {
          let mut headers = HeaderMap::new();
          let encoded = base64::engine::general_purpose::STANDARD.encode(":");
          headers.insert(
              HeaderName::from_static("authorization"),
              HeaderValue::from_str(&format!("Basic {encoded}")).unwrap(),
          );
          // 提示：先确认未改实现前此测试为红灯，改造 basic_authentication 后变绿
          todo!("断言空用户名/空密码被 basic_authentication 拒绝")
      }
  }
  ```

#### 练习 2：为密码模块实现 `compute_password_hash` 并编写加盐单元测试（预热 Stage 09 改密功能）

- **任务目标**：本阶段 `src/authentication/password.rs` 只实现了“校验密码”，尚未实现“生成密码哈希”。请参照 `tests/api/helpers.rs` 中 `TestUser::store` 的写法，在 [src/authentication/password.rs](../../src/authentication/password.rs) 中亲手实现 `pub fn compute_password_hash(password: Secret<String>) -> Result<Secret<String>, anyhow::Error>`，并写单元测试验证随机盐与哈希校验闭环。
- **需修改文件**：[src/authentication/password.rs](../../src/authentication/password.rs)
- **修改要求**：
  1. 使用 `argon2::password_hash::SaltString::generate(&mut rand::thread_rng())` 与 `Argon2id` 参数（`m=15000, t=2, p=1`）计算 PHC 格式哈希串并返回 `Ok(Secret::new(...))`。
  2. 在 `#[cfg(test)] mod tests` 中编写单元测试：
     - 对同一明文密码调用两次 `compute_password_hash`，断言两次产出的哈希串**不相等**（因为随机盐不同）；
     - 断言两份哈希串都能通过 `verify_password_hash` 校验，而传入错误密码时校验返回 `Err`。
- **参考骨架代码**（追加到 `src/authentication/password.rs`）：
  ```rust
  /// 使用 Argon2id 与随机盐计算 PHC 格式密码哈希串。
  pub fn compute_password_hash(password: Secret<String>) -> Result<Secret<String>, anyhow::Error> {
      // 提示：引入 argon2::{Algorithm, Params, PasswordHasher, Version} 与 SaltString
      todo!("生成随机盐并返回 Argon2id PHC 字符串")
  }
  ```

- **验收标准**：
  ```bash
  cargo fmt --all -- --check
  SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
  cargo test
  SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
  ```
