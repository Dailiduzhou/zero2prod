# Stage 01：从一个健康检查接口出发，搭起后端工程与黑盒测试底座

> 分支：`stage-01-web-skeleton` ｜ 零 Rust 基础建议先过一遍 [PREREQ_RUST.md](../PREREQ_RUST.md) 与 [SETUP_CN.md](../SETUP_CN.md)

---

## 我们到底要造一个什么系统？

整个系列不会按「语法书目录」一章一章讲 Rust，而是采用 **问题驱动（Problem-based Learning）** 的方式：选定一个规模适中、却足以暴露真实后端绝大多数核心难题的项目，让需求倒逼新技术和工程实践出场。

我们的目标是构建一个面向个人博客的 **邮件订阅服务（Email Newsletter）** 。用产品工程里常用的 **用户故事（User Stories）** 把范围钉死在三条核心需求上：

1. 作为博客访客，我希望能够订阅邮件列表，以便在有新文章发布时收到邮件通知；
2. 作为博客作者，我希望能够给所有订阅者群发邮件，以便通知他们新内容已上线；
3. 作为已订阅用户，我希望能够退订，以便不再收到更新通知。

我们刻意 **不做** 多刊物管理、受众分组、打开率/点击率统计等功能，把精力集中在一条完整的后端工程闭环上。项目采用 **迭代式交付（Working in Iterations）** ：每一轮先交付能够跑通的最小功能，后续逐步叠加数据校验、确认邮件、错误处理、认证鉴权、幂等性与后台容错投递。 **我们迭代的是产品功能，绝不妥协工程质量** ——即便当前只有一个极简接口，也要有规范的文档、自动化测试与持续集成保障。

---

## 为什么第一行代码不是写业务，而是先写 `GET /health_check`？

从零起一个新后端项目，一上来就要同时面对选 Web 框架、定测试策略、选数据库驱动、搭迁移体系、写 SQL 等一堆重活。如果第一天就一头扎进「订阅入库」，很容易被陌生概念和报错同时淹没。

因此我们引入一块垫脚石：先实现一个没有任何业务逻辑的 **`GET /health_check`** 端点，收到请求后返回 `200 OK` 和空响应体。这并非玩具接口——在生产环境里，存活探针既用于外部监控告警（Uptime 监测），也交给容器编排器（如 Kubernetes Liveness Probe）在进程假死时自动重启。借着它，我们可以毫无干扰地摸清 Web 框架骨架、搭好目录，并把自动化测试和 CI 流水线跑起来。

---

## 拆解 `actix-web` 应用的四个组成部分

本仓库沿用原书选择了 `actix-web 4`（运行在 `tokio` 异步运行时之上，生产成熟度高、生态完善）。打开 `src/startup.rs` 与 `src/main.rs`，整个服务由四块拼图组成：

1. **传输层：`HttpServer`**
   负责所有网络传输细节（监听 TCP 套接字、最大并发连接数、TLS 等），收到请求后交给内部的 `App` 处理。
2. **应用层：`App`**
   承载路由表、中间件和请求处理器，采用 Builder 模式从 `App::new()` 链式装配。
   > 注意 `HttpServer::new(|| App::new()...)` 接收的是 **闭包** 而非现成的 `App` 对象：因为 `actix-web` 默认为每个 CPU 核心启动一个独立工作线程（worker），每个线程都会调用该闭包构造自己的 `App` 实例（下一阶段注入数据库连接池时，你会切身感受到这个设计的影响）。
3. **路由与处理器：`Route` 与 `Responder`**
   `.route("/health_check", web::get().to(health_check))` 将路径模板、请求守卫（`web::get()`）与处理函数绑定。查看 `src/routes/health_check.rs`，凡是实现了 `Responder` Trait 的类型，框架都知道如何将其转成 HTTP 响应。
4. **异步运行时：`#[tokio::main]`**
   `HttpServer::run()` 是异步的，但 Rust 的 `main` 不能直接写 `async`，需要通过 `#[tokio::main]` 过程宏启动 `tokio` 运行时来驱动整个服务。

<details>
<summary>补充：为什么 Rust 需要 <code>#[tokio::main]</code>，而 Go 不用？</summary>

在 Rust 里，异步任务（`Future`）是 **惰性（lazy）** 的——不像 Go 的 `goroutine` 那样启动即由语言内置调度器推着跑，Rust 标准库刻意 **不内置异步运行时** ，而是把调度权交给第三方库（如 `tokio`）。

`#[tokio::main]` 会在编译期把异步 `main` 展开成普通的同步 `main`，并在内部初始化 `tokio` 多线程运行时去驱动（`block_on`）服务运行。本阶段你只需要把 `async`/`.await` 和 `tokio::spawn` 直观类比成可等待 I/O 的异步函数和 Go 的 `go fn()`，不必急着深究 `Future`/`Poll` 底层机制。

</details>

---

## 为什么第一天就写「黑盒集成测试」，而不是手点 `curl` 或 Apifox？

对外暴露的 HTTP 接口本质上是服务端与调用方之间的 **契约（Contract）** ：路径、方法、请求格式、状态码与响应体。每次改完代码靠人肉点一遍既耗时又极易漏测，我们必须用自动化测试和 CI 守住契约，防止重构时 **无意中** 破坏调用方。

**黑盒测试（Black-box Testing）** 的核心思想是： **不窥探内部实现细节，只像真实用户一样，从系统外部构造输入、检验输出。** 本仓库在每个测试开头把 **真正的应用** 跑在后台，再用 `reqwest` 发起真实 HTTP 请求（见 `tests/api/health_check.rs`）。

<details>
<summary>补充：为什么不直接测 <code>health_check()</code> 函数，或使用 <code>actix-web</code> 内置测试工具？</summary>

如果图省事，直接写一个调用处理函数的单元测试：

```rust
// 反例：只测了函数本身，没有测 HTTP 契约
let response = health_check().await;
assert!(response.status().is_success());
```

这个测试有个致命盲区：它根本没有验证 `health_check` 是不是挂在 `/health_check` 路径上，也没有验证它是不是只接受 `GET` 请求。哪天不小心把路由改成了 `POST /health`，这条测试依然绿灯放行。

至于为什么不用 `actix-web` 自带的框架内测试工具，原书给出了两个现实理由：
1. **框架解耦** ：强绑定 `actix-web` 的测试 API 会导致将来重构迁移到 `axum` 时整套测试全部重写；用真实 HTTP 客户端写的黑盒测试，框架怎么换都一行不用改；
2. **避免装配漂移** ：`actix-web` 的 `App` 泛型类型包含私有参数，很难写一个函数同时返回给生产和测试复用，容易导致测试里拼出来的 `App` 和生产环境越走越偏。

</details>

### 为什么要拆成 `[lib]` + `[[bin]]`？

默认 `cargo new` 建出来的是纯二进制项目（只有 `src/main.rs`），根目录 `tests/` 下的集成测试无法 `use` 一个二进制里的函数。所以我们把项目拆成了 **薄入口 + 核心库** （见 `Cargo.toml` 的 `[lib]` 与 `[[bin]]`、`src/lib.rs` 与 `src/main.rs`，类比 Go 的 `cmd/server/main.go` + `internal/`）：所有可测的装配逻辑收敛进库里，`main.rs` 只负责绑定端口并启动。

<details>
<summary>补充：Rust 的三种测试位置与单测试二进制聚合优化</summary>

Rust 提供了三种放置测试的地方，核心区别在于 **可见性权限** ：
- **源码内的 `#[cfg(test)] mod tests`（嵌入式单元测试）** ：跟业务代码编译在一起，仅在 `cargo test` 时启用（生产二进制零开销），拥有访问同模块私有结构体和函数的特权，适合猛测内部边界（如 Stage 05 的领域校验）；
- **根目录 `tests/` 下的集成测试** 与 **文档注释里的 Doc tests** ：会被 Cargo 编译成独立的外部测试二进制，只能调用 crate 对外 `pub` 暴露的接口，权限与真实外部调用方完全一致。

此外，Cargo 默认会把 `tests/` 根目录下的每一个 `.rs` 文件都编译链接成单独的可执行文件，后期测试多了链接非常慢。所以我们从第一阶段就把集成测试收口到子目录入口 `tests/api/main.rs` 下，让 Cargo 只链接 **单个测试二进制** 。

</details>

### 后台服务怎么清理？并发测试怎么避免抢端口？

打开 `tests/api/helpers.rs` 里的 `spawn_app()`，有两个非常巧妙的设计细节：

1. **自动回收后台服务** ：`#[tokio::test]` 会为每个测试用例创建独立的临时 Tokio 运行时；测试函数结束时运行时销毁，通过 `tokio::spawn(server)` 挂在它上面的后台服务任务也会自动被 drop 并释放端口，无需手写清理逻辑。
2. **绑定随机端口 `0` + 外部注入 `TcpListener`** ：如果测试写死 `8000` 端口，本地正在 `cargo run` 或 `cargo test` 并行跑测试时立刻就会撞端口。操作系统约定绑定端口 **`0`** 时由内核自动分配空闲随机端口。为了让调用方（`reqwest`）知道内核到底分了哪个端口，我们把「绑定端口」抽到 `startup::run` 外部——先创建 `TcpListener::bind("127.0.0.1:0")`，取出实际端口号 `listener.local_addr().unwrap().port()`，再把 `listener` 移交（Move）给 `startup::run(listener)`。生产入口传固定端口 `8000`，测试传随机端口 `0`，两者走完全相同的服务装配代码。

> 顺手体会 Rust 的 **所有权转移（Move）** ：把 `listener` 传给 `run(listener)` 后所有权就交出去了，后面不能再读取它——所以 `helpers.rs` 必须 **先读出 `port`，再调用 `run(listener)`** 。

---

## 内开发循环、CI 流水线与文档意识

原书第一章强调： **工程工具链不是附属品，而是开发体验的一等公民。** 日常编码一直在重复「改代码 → 编译 → 跑测试 → 运行」这个 **内开发循环（Inner Development Loop）** ，循环越短，反馈越快；而在团队协作中， **持续集成（CI）** 把反馈闭环收紧到每一次提交，避免埋头写了一周才发现设计偏离或破坏已有接口。

本阶段在 `.github/workflows/ci.yml` 中将 **测试（`cargo test`）、静态分析（`clippy`）、格式化（`rustfmt`）与文档构建（`rustdoc`）** 固化为四道自动门禁。

<details>
<summary>展开查看：本地提速技巧与 CI 四道门禁说明</summary>

- **本地内开发循环提速** ：Rust 编译相对较慢，日常可用 `cargo check`（只做类型和借用检查、不生成机器码）快速试错，也可按 [SETUP_CN.md](../SETUP_CN.md) 选配更快的链接器 `lld` 或安装 `cargo-watch`。
- **CI 四道门禁（`.github/workflows/ci.yml`）** ：
  1.`cargo test`：如果一条 CI 流水线只能保留一步，那就必须是自动化测试；
  2.`cargo clippy --all-targets -- -D warnings`：像随身代码评审员一样标出不地道写法和常见低效模式（`-D warnings` 将警告视为失败）；
  3.`cargo fmt --all -- --check`：把格式争论彻底交给机器，让 Code Review 聚焦在架构、可靠性与测试充分度上；
  4.`RUSTDOCFLAGS="-D warnings" cargo doc --no-deps`：源码里的 `//!`（模块说明）和 `///`（公开 API 契约）可直接生成交互式 HTML 手册，从第一阶段起杜绝断链和告警。

</details>

---

## 本地验证与动手实践

```bash
# 运行黑盒集成测试
cargo test

# 提交前四件套检查（与 CI 门禁一致）
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open

# 启动本地服务，另开终端执行 curl -v http://127.0.0.1:8000/health_check 验证
cargo run
```

### 两个小实验（加深直觉）
1. **感受编译期所有权检查** ：把 `tests/api/helpers.rs` 里「取 `port`」和「调 `run(listener)`」两行对调，跑一次 `cargo test`，细读 `rustc` 报错信息（看完记得恢复）。
2. **思考 `actix-web` 的多 Worker 模型** ：对照 Go 的 `r := gin.Default()`，为什么 `HttpServer::new` 要收一个闭包 `|| App::new()...` 而不是直接收一个 `App` 实例？

### 动手练习（建议切出本地练习分支 `practice/stage-01`）

#### 练习 1：用黑盒测试验证 HTTP 方法守卫
在 `tests/api/health_check.rs` 末尾新增 `health_check_rejects_post_requests`，用 `client.post(...)` 请求 `/health_check`，先实测观察 `actix-web` 对未注册 HTTP 方法究竟返回 `404` 还是 `405`（对比你写过的 Gin），再补全精确的状态码断言。

<details>
<summary>参考骨架代码</summary>

```rust
#[tokio::test]
async fn health_check_rejects_post_requests() {
    let app = spawn_app().await;
    let client = reqwest::Client::new();

    let response = client
        .post(format!("{}/health_check", app.address))
        .send()
        .await
        .expect("Failed to execute request.");

    todo!("断言非 2xx，并明确断言实际状态码")
}
```

</details>

#### 练习 2：新增 `GET /ping` 端点并走完「实现 + Rustdoc + 黑盒测试 + 四件套」闭环
仿照 `health_check` 实现一个返回 `200 OK` 与纯文本 `"pong"` 的 `GET /ping` 接口：
1. 新增 `src/routes/ping.rs`，编写 `pub async fn ping() -> HttpResponse` 与 `///` 文档注释；
2. 在 `src/routes/mod.rs` 中声明并 `pub use ping::*;`，在 `src/startup.rs` 中注册 `.route("/ping", web::get().to(ping))`；
3. 新增 `tests/api/ping.rs` 并在 `tests/api/main.rs` 中加入 `mod ping;`，用 `reqwest` 断言状态码为 `200` 且 `response.text().await` 等于 `"pong"`；
4. 跑通 `cargo fmt`、`cargo clippy`、`cargo test` 与 `cargo doc`，确认文档页面能搜到 `ping`。

<details>
<summary>延伸查阅：本阶段涉及的 Rust 语言项</summary>

涉及 Rust 模块可见性（`mod`/`pub`/`pub use`）、`Result`/`?`、所有权与 Move、闭包与 `Option<T>`、基础异步概念时，可查阅《Programming Rust》（第 2 版）Ch.4 / Ch.7 / Ch.8 / Ch.10 / Ch.14 / Ch.20，或 [microsoft/RustTraining](https://github.com/microsoft/RustTraining) 的 `c-cpp-book` 与 `async-book`。

</details>
