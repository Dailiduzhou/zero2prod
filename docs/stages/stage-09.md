# Stage 09：Redis Session、Flash 消息与鉴权中间件

> **所属分支**：`stage-09-redis-session-and-middleware`  
> **对应学习内容**：Cookie/Session 鉴权机制、Redis 实战、责任链与鉴权中间件（建议在学完 Cookie/Session 与 Redis 基础使用后阅读）  
> **对比上一阶段变动**：`git diff stage-08-password-and-basic-auth..stage-09-redis-session-and-middleware`

---

## 1. 当前阶段现状与新增实现

Stage 08 为 `POST /newsletters` 打好了 Argon2id 密码安全底座与 HTTP Basic Auth，但让浏览器用户每次请求都重传账号密码既不安全也无法支撑「登录态保持、修改密码、主动退出」等管理后台流程。本阶段正式引入 **Redis 7**，完成从**无状态 Header 认证**到**有状态 Redis Session 鉴权体系**的演进：

- **接口演进说明（为何删除 `src/routes/newsletters.rs`）**：原 Stage 08 的 JSON Basic Auth 端点 `POST /newsletters` 被整体迁移并升级为受 Session 保护的管理后台路由 `GET/POST /admin/newsletters`（采用经典的 **PRG 模式**：Post → 303 Redirect → Get + 一次性 Flash 提示），与登录、仪表盘、修改密码、退出登录共同组成完整的 `/admin/*` 后台闭环。
- **Redis Session + 类型安全包装**：接入 `actix-session` (`RedisSessionStore`) 与 `actix-web-flash-messages`（HMAC 签名防篡改 Cookie），用 `TypedSession` 消除散落各处的魔法字符串 Key；登录成功后调用 `session.renew()` 防范会话固定攻击（Session Fixation）。
- **统一鉴权中间件与请求上下文注入**：通过 `from_fn(reject_anonymous_users)` 保护整个 `/admin` 作用域——未登录请求自动 `303 See Other` 重定向至 `/login`，已登录请求把强类型 `UserId` 写入 `req.extensions_mut()` 供下游路由无感提取。
- **密码修改能力闭环**：在 `src/authentication/password.rs` 补充 `change_password` 与 `compute_password_hash`，打通 `/admin/password` 校验旧密 → Argon2id 重算加盐哈希 → 更新入库的完整流程。

### 本阶段新增 / 核心修改文件

| 文件 | 变更类型 | 职责 |
| :--- | :---: | :--- |
| [src/session_state.rs](../../src/session_state.rs) | 新增 | `TypedSession` 强类型 Session 封装与 `FromRequest` 提取器实现 |
| [src/authentication/middleware.rs](../../src/authentication/middleware.rs) | 新增 | `UserId` Newtype（`Deref`）与 `reject_anonymous_users` 函数式鉴权中间件 |
| [src/authentication/password.rs](../../src/authentication/password.rs) | 修改 | 补充 `change_password` 与 `compute_password_hash`（Argon2id 加盐重算） |
| [src/utils.rs](../../src/utils.rs) | 新增 | 通用 `e500` / `e400` / `see_other` HTTP 响应助手 |
| `src/routes/{home/, login/, admin/}` | 新增 | 首页、登录表单与认证、后台仪表盘、改密、登出及受鉴权保护的 `/admin/newsletters` |
| `src/routes/newsletters.rs` | **删除** | 原 JSON Basic Auth 群发路由升级迁移至 `src/routes/admin/newsletter/` |
| [src/startup.rs](../../src/startup.rs) & [src/configuration.rs](../../src/configuration.rs) | 修改 | 装配 `RedisSessionStore`、`FlashMessagesFramework`、`/admin` 作用域中间件与 `hmac_secret` / `redis_uri` |
| [docker-compose.yml](../../docker-compose.yml) & [scripts/init_redis.sh](../../scripts/init_redis.sh) | 修改/新增 | 本地编排与 CI/CD 流水线同步接入 Redis 7 服务 |
| `tests/api/{login.rs, admin_dashboard.rs, change_password.rs, newsletter.rs}` | 新增/修改 | 全链路认证、改密、登出、Flash 一次性消费与未授权拦截测试 |

---

## 2. 核心工程、测试与文档设计

### ① 有状态 Redis Session + SSR vs 前后端分离 JWT + REST（社团 Go 项目对照）
社团常见的 Go 练习项目多为「前后端分离 JSON API + `Authorization: Bearer <JWT>`」，而本阶段采用了「服务端渲染 HTML + Redis Session Cookie + 303 重定向」。理解两者差异能帮你在真实项目里做对技术选型：

| 维度 | Header / JWT（无状态） | Redis Session + Cookie（有状态，本阶段） |
| :--- | :--- | :--- |
| **典型场景** | 前后端分离 SPA、移动端 App、跨服务 API | 服务端渲染 Web 后台、对「即时踢人/强制登出」有强需求的系统 |
| **主动注销 / 改密踢下线** | 难以立刻失效（通常需额外引入 Redis 黑名单） | 直接删除 Redis 对应 Session Key 立即失效（见 `session.log_out()`） |
| **安全防护重点** | 防范 XSS 窃取 `localStorage` 中的 Token | 设置 `HttpOnly` / `SameSite` Cookie，并防范 CSRF 与会话固定（`session.renew()`） |
| **与 Redis 实战的联系** | 常用于热点数据缓存、分布式锁与 Token 黑名单 | Redis 天然凭借内存低延迟与 TTL 过期机制承担集中式会话存储，支持多应用实例无状态水平扩展 |

> **安全提醒**：`configuration/base.yaml` 中的 `hmac_secret` 与 Stage 08 的 `seed_user.sql` 默认账号仅用于本地体验；生产部署必须通过环境变量 `APP_APPLICATION__HMAC_SECRET` 注入高熵随机密钥，绝不可复用仓库默认值。

### ② 为什么不用裸 `Session` 而要再包一层 `TypedSession`？
- 直接在 6 个路由里手写 `session.get::<Uuid>("user_id")` 极易拼错字符串 key（比如写成 `"userid"`）或搞混反序列化类型，且这类错只能到运行时才暴露。
- `TypedSession` 把 key 常量与读写类型集中封装在一个文件里，并实现 `FromRequest` 让路由直接按类型注入，再次践行「让编译器帮人记细节」。

### ③ 鉴权测试设计：关闭自动重定向 + 启用 CookieJar
- [tests/api/helpers.rs](../../tests/api/helpers.rs) 构造测试用 `reqwest::Client` 时显式开启 `.cookie_store(true)`（自动保存服务端下发的 Session/Flash Cookie）并设置 `.redirect(Policy::none())`——这样就能精准断言接口返回了 `303 See Other` 且 `Location` 指向 `/login` 或 `/admin/dashboard`，而不是被客户端悄悄跳过去。

---

## 3. 阅读无障碍：本阶段关键 Rust 语言项

| 出现的写法 | 读代码时怎么理解（够用版） | 自行深入查阅 |
| :--- | :--- | :--- |
| `impl Deref for UserId` | 允许把包装类型 `UserId(Uuid)` 用 `*user_id` 直接解引用为内部 `Uuid`，兼顾类型安全与调用简洁 | 《Programming Rust》Ch.13<br>`microsoft/RustTraining` (`rust-patterns-book`) |
| `impl FromRequest for TypedSession` | `actix-web` 的请求提取器协议（与 `web::Form`、`web::Json` 同原理）：实现后可直接写在路由函数参数列表里由框架自动注入 | `actix-web` Extractors 文档 |
| `from_fn(reject_anonymous_users)` 与 `Next<impl MessageBody>` | `actix-web 4` 的函数式中间件写法，结构上非常接近 Gin 的 `c.Next()` 责任链模式 | `actix-web` Middleware 文档 |
| `req.extensions_mut().insert(UserId(user_id))` | 往单次 HTTP 请求的上下文容器里按类型存放数据，下游路由通过 `web::ReqData<UserId>` 取出（对应 Go Gin 的 `c.Set` / `c.Get`，但编译期类型安全） | `actix-web` `ReqData` 文档 |

---

## 4. 本地验证与小练习

```bash
# 1. 启动 PostgreSQL 15 + Redis 7 并确认迁移就绪
docker compose up -d
SKIP_DOCKER=true ./scripts/init_db.sh

# 2. 运行全部单元测试与集成测试（含登录/改密/登出/Redis Session 测试）
cargo test

# 3. 离线检查格式、Clippy 与 Rustdoc
cargo fmt --all -- --check
SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open

# 4. 亲自在浏览器体验登录与后台（默认账号 admin / everythinghastostartsomewhere）
cargo run
# 浏览器打开 http://127.0.0.1:8000/login
```

### 思考题
1. **安全细节**：观察 [src/routes/login/post.rs](../../src/routes/login/post.rs) 中的 `session.renew()`，说明如果登录成功后不刷新 Session ID，会面临哪类 Web 安全攻击？
2. **中间件顺序**：在 [src/startup.rs](../../src/startup.rs) 中，`.wrap(TracingLogger::default())` 和 `.wrap(SessionMiddleware::new(...))` 的注册顺序有什么讲究？在 `actix-web` 中，先 `.wrap` 的中间件在请求进入时是先执行还是后执行？

---

### 动手练习（建议在本地练习分支 `practice/stage-09` 完成）

#### 练习 1：为修改密码增加「新密码最小长度」校验（练核心业务校验 + Flash 消息 + 集成测试）

- **任务目标**：目前 [src/routes/admin/password/post.rs](../../src/routes/admin/password/post.rs) 允许把密码改成 1 个字符甚至空字符串。请限制新密码长度至少为 **12 个字符**（且不超过 128 个字符），不满足时通过 Flash 消息提示并重定向回 `/admin/password`。
- **需改动文件清单**：
  1. **修改** [src/routes/admin/password/post.rs](../../src/routes/admin/password/post.rs)：在校验两次输入一致之后，检查 `form.new_password.expose_secret().chars().count() < 12`（或 `> 128`），发送提示 `"The new password must be at least 12 characters long."` 并返回 `Ok(see_other("/admin/password"))`。
  2. **修改** [tests/api/change_password.rs](../../tests/api/change_password.rs)：新增集成测试 `new_password_must_be_at_least_12_characters_long` 验证拦截与 Flash 提示。
- **参考骨架代码**（追加到 `tests/api/change_password.rs`）：
  ```rust
  #[tokio::test]
  async fn new_password_must_be_at_least_12_characters_long() {
      let app = spawn_app().await;
      let short_password = "short-pwd";
      app.test_user.login(&app).await;

      let response = app
          .post_change_password(&serde_json::json!({
              "current_password": &app.test_user.password,
              "new_password": short_password,
              "new_password_check": short_password,
          }))
          .await;
      assert_is_redirect_to(&response, "/admin/password");

      let html_page = app.get_change_password_html().await;
      todo!("断言 html_page 包含长度不足的 Flash 提示消息")
  }
  ```

#### 练习 2：审视并重构 `admin/logout.rs` 中的冗余登录判断（理解中间件契约与防御性编程）

- **任务目标**：观察 [src/routes/admin/logout.rs](../../src/routes/admin/logout.rs)——它已经挂在 `.service(web::scope("/admin").wrap(from_fn(reject_anonymous_users)))` 下面，理论上匿名用户根本进不到 `log_out`。请检查 `log_out` 的参数与逻辑，尝试将其改写为直接依赖中间件契约（可考虑提取 `web::ReqData<UserId>` 或直接清除 `session`），运行测试验证全绿，并思考：**保留防御性检查 vs 依赖中间件契约**各有什么利弊？

- **验收标准**：
  ```bash
  cargo fmt --all -- --check
  SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
  cargo test
  SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
  ```
