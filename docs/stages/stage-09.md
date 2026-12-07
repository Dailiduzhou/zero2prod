# Stage 09：Redis Session、HMAC Flash 与鉴权中间件

> 分支：`stage-09-redis-session-and-middleware` ｜ 增量对比：`git diff stage-08-password-and-basic-auth..stage-09-redis-session-and-middleware`

---

## 从无状态 Header 到浏览器登录会话

Stage 08 用 Basic Auth 保护了接口，但浏览器管理后台需要更自然的交互体验：在 `/login` 输入一次账号密码登录，之后访问 `/admin/dashboard`、`/admin/password`、`/admin/newsletters` 自动保持登录态，点击登出后立即失效。

本阶段正式接入 **Redis 7** （同步更新了 `docker-compose.yml`、`scripts/init_redis.sh` 与 CI/CD 流水线），搭起完整的 **服务端 Session + 一次性提示消息 + 统一鉴权中间件** 体系。

---

## 为什么登录态放 Redis，并且还要包一层 `TypedSession`？

如果把登录 Session 存在应用进程的内存 `HashMap` 里，服务一重启所有管理员全部掉线，多副本部署更无法共享会话。使用 `actix-session` + `RedisSessionStore` 把会话状态外置到 Redis 7 后，浏览器只持有 `HttpOnly` 签名 Cookie，应用本身依然保持无状态、可水平扩展。

但原生 `actix_session::Session` 的 API 是基于裸字符串 Key 存取任意 JSON（比如 `session.get("user_id")`），很容易在两个文件里不小心把 Key 拼成 `"userId"` 埋下静默 Bug。因此打开 `src/session_state.rs`，我们用 **Newtype 封装了 `TypedSession`** ：
- 把 `USER_ID_KEY` 常量设为私有，对外只暴露强类型方法 `insert_user_id`、`get_user_id`、`renew` 与 `log_out`；
- 实现 `FromRequest` Trait，让它像 `web::Form` 一样直接写在路由函数参数列表里。

另外，在 `src/routes/login/post.rs` 登录校验成功后，代码显式调用了 **`session.renew()`** 换发全新的 Session ID——这是防御 **会话固定攻击（Session Fixation）** 的标准动作，防止攻击者预先把自己的 Session Cookie 植入受害者浏览器、等受害者登录后顺势劫持账号。

<details>
<summary>补充：Header / JWT 鉴权（Stage 08 / Go 常见方案）vs Cookie / Session 鉴权（Stage 09）</summary>

- **无状态 Header / JWT** ：前后端分离 SPA、移动端 App 或对外 OpenAPI 最常用——前端在 `Authorization` Header 中携带 Token，服务端免查 Redis 即可验签，但 **主动吊销（强制踢人 / 立即登出失效）成本高** ，且把 Token 存进 `localStorage` 易受 XSS 窃取；
- **Cookie + Redis Session（本阶段）** ：浏览器自动附带 `HttpOnly` + `SameSite` Cookie（前端 JS 读不到），服务端只需删掉 Redis 里的 Session 就能 **毫秒级实现登出失效与踢人下线** ，非常适合 Web 管理后台与高安全敏感操作。

</details>

---

## 用 HMAC 签名 Cookie 实现一次性 Flash 消息

当登录失败或修改密码成功时，后端通常会返回 `303 See Other` 重定向到新页面，同时希望在新页面顶部弹出一条提示（如 `"Authentication failed"`），并且 **刷新页面后提示就消失** 。

如果直接把错误文案拼在重定向 URL Query 里（如 `/login?error=Authentication%20failed`），任何人都可以构造恶意链接诱导用户点击显示任意假文案（甚至引发 XSS）。本阶段引入 `actix-web-flash-messages`：提示内容存放在经过 **HMAC-SHA256 签名** 的 Cookie 中，页面渲染读取后框架自动将其清除——既防篡改，又天然满足一次性消费。

---

## 用 `from_fn` 中间件把鉴权与业务逻辑彻底解耦

如果每个 `/admin/*` 路由开头都复制一遍 `match session.get_user_id()`，迟早会在新增接口时漏写校验，酿成越权漏洞。

打开 `src/startup.rs` 与 `src/authentication/middleware.rs`，我们把所有后台路由收口到一个作用域中，并挂载异步鉴权中间件：

```rust
web::scope("/admin")
    .wrap(from_fn(reject_anonymous_users))
    .route("/dashboard", web::get().to(admin_dashboard))
    // ...
```

整个责任链的工作流程非常清晰（直接对照 Go Gin 的 `r.Group("/admin", AuthMiddleware())`）：
1. 请求进入 `/admin/*` 前先经过 `reject_anonymous_users`；
2. 若 Redis Session 中没有 `user_id`，中间件直接拦截并返回 `303` 重定向到 `/login`，下游路由完全不会被执行；
3. 若已登录，中间件把强类型 `UserId(Uuid)` 写入 `req.extensions_mut()`，下游路由只需在参数中声明 **`user_id: web::ReqData<UserId>`** 即可安全提取——类型写错编译期就会拦住，比 Go 的 `c.Get("key").(string)` 运行时类型断言更安全。

<details>
<summary>补充：集成测试如何模拟真实浏览器的 Cookie 与重定向？</summary>

在 `tests/api/helpers.rs` 中，测试客户端使用 `reqwest::Client::builder().cookie_store(true)` 开启了自动 Cookie 管理，并关闭了自动跟随重定向（`redirect::Policy::none()`）——这样测试既能像真实浏览器一样在连续请求间自动携带 Session / Flash Cookie，又能精准断言每一步的 `303 See Other` 状态码与 `Location` 响应头。

</details>

---

## 本地验证与动手实践

```bash
# 1. 一键同时启动本地 PostgreSQL 15 与 Redis 7
docker compose up -d
SKIP_DOCKER=true ./scripts/init_db.sh

# 2. 运行全部测试（含 Cookie/Session 登录、改密、登出与鉴权拦截全链路）
cargo test

# 3. 离线检查格式、Clippy 与 Rustdoc
cargo fmt --all -- --check
SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open
```

### 思考题
1. **防会话固定攻击** ：在 `src/routes/login/post.rs` 登录成功后为什么要调用 `session.renew()`？如果不换发新 Session ID，攻击者会如何利用预置 Cookie 劫持账号？
2. **Flash 消息的一次性特性** ：查看 `tests/api/login.rs` 的 `an_error_flash_message_is_set_on_failure`，为什么第一次 `GET /login` 能看到 `"Authentication failed"`，紧接着第二次刷新就消失了？背后 Cookie 发生了什么变化？

### 动手练习（建议在本地练习分支 `practice/stage-09` 完成）

#### 练习 1：为修改密码增加「最小 / 最大长度策略校验」
当前 `src/routes/admin/password/post.rs` 只检查了两次新密码是否一致，却允许设置极短的弱口令（如 `"123"`）。
1. 修改 `src/routes/admin/password/post.rs`：校验 `new_password` 字符数在 `12..=128` 之间，不满足时发送错误 Flash 提示并 `303` 重定向回 `/admin/password`；
2. 修改 `tests/api/change_password.rs`：新增 `new_password_too_short_is_rejected` 验证短密码被拦截且页面显示提示，跑通四件套验收。

<details>
<summary>练习 1 参考骨架代码</summary>

```rust
let new_password_len = form.new_password.expose_secret().chars().count();
if !(12..=128).contains(&new_password_len) {
    FlashMessage::error("Your new password must be between 12 and 128 characters long.").send();
    return Ok(see_other("/admin/password"));
}
```

</details>

#### 练习 2：改造 `reject_anonymous_users` 中间件区分页面请求与 API 请求
修改 `src/authentication/middleware.rs`：当未登录请求携带 `X-Request-Source: api` 自定义头时，直接返回 `401 Unauthorized` 而不是 `303` 跳转 HTML 登录页；并在 `tests/api/admin_dashboard.rs` 新增集成测试验证该行为，体会同一个中间件如何兼顾页面与 API 调用。

<details>
<summary>延伸查阅：本阶段涉及的 Rust 语言项</summary>

涉及 `web::scope` 与 `from_fn` 异步中间件、`HttpMessage::extensions` 与 `web::ReqData<T>`、`FromRequest` 自定义提取器以及 `Copy` Trait 时，可查阅《Programming Rust》（第 2 版）Ch.4 / Ch.13 与 `actix-web` Middleware / Extractor 官方文档。

</details>
