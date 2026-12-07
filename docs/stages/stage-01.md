# Stage 01：最小 Web 服务骨架与黑盒集成测试

> **所属分支**：`stage-01-web-skeleton`  
> **前置建议**：已完成基础 Go Web 服务实践，并通过 [docs/PREREQ_RUST.md](../PREREQ_RUST.md) 的 Rust 最小语法自检  
> **对应学习内容**：HTTP 基础与 Web 服务搭建、自动化测试与 CI 意识

---

## 1. 当前阶段现状与新增实现

本阶段是整个邮件订阅服务（Newsletter）的起点，目前还**不涉及数据库、Docker 与配置中心**，只跑通一个最小但规范的后端工程闭环：

- **可运行的 HTTP 服务**：启动后监听 `127.0.0.1:8000`，对外暴露 `GET /health_check` 存活探针接口，返回 `200 OK` 与空响应体。
- **自动化黑盒集成测试**：每次执行 `cargo test` 会在随机端口拉起真实 HTTP 服务并用 `reqwest` 发请求验证接口契约。
- **基础 CI 门禁**：每次 Push / PR 自动运行代码格式化、Clippy 静态检查、集成测试与 Rustdoc 文档检查。

### 本阶段新增文件一览

| 文件 | 职责 |
| :--- | :--- |
| [Cargo.toml](../../Cargo.toml) | 声明项目依赖（`actix-web`、`tokio`）与测试专用依赖（`reqwest`），显式拆分 `[lib]` 与 `[[bin]]` |
| [src/lib.rs](../../src/lib.rs) | 库入口，对外暴露 `routes` 与 `startup` 模块 |
| [src/main.rs](../../src/main.rs) | 极薄的二进制入口：绑定 `127.0.0.1:8000` 并启动服务 |
| [src/startup.rs](../../src/startup.rs) | 服务装配核心：`run(listener)` 注册路由并返回可运行的 `Server` 句柄 |
| [src/routes/mod.rs](../../src/routes/mod.rs) & [health_check.rs](../../src/routes/health_check.rs) | 路由模块目录与 `GET /health_check` 处理器 |
| [tests/api/main.rs](../../tests/api/main.rs) | 集成测试聚合入口（单二进制编译优化） |
| [tests/api/helpers.rs](../../tests/api/helpers.rs) | `spawn_app()`：绑定随机端口 `0` 并在后台拉起测试服务 |
| [tests/api/health_check.rs](../../tests/api/health_check.rs) | `GET /health_check` 的 AAA 三段式黑盒集成测试 |
| [.github/workflows/ci.yml](../../.github/workflows/ci.yml) | GitHub Actions 流水线：`rustfmt` + `clippy` + `test` + `rustdoc`（含依赖缓存） |
| [.cargo/config.toml.example](../../.cargo/config.toml.example) | 可选链接器加速模板（默认不启用，避免缺少 `lld` 导致编译失败） |
| [docs/PREREQ_RUST.md](../PREREQ_RUST.md) | 零 Rust 基础同学的最小语法热身自检清单 |

---

## 2. 核心工程、测试与文档设计

### ① 为什么拆成 `[lib]` + `[[bin]]`，且把 `TcpListener` 传进 `run()`？
- Cargo 的 `tests/` 集成测试只能调用库目标（`lib.rs`）中公开的代码，不能调用 `main.rs` 里的函数。把业务逻辑收敛在 `lib`，`main.rs` 保持极薄（对照 Go 的 `cmd/server/main.go` + `internal/`）。
- `startup::run(listener)` 接收外部绑定的 `TcpListener`，而非在函数里写死 `8000` 端口。这样生产入口绑定固定端口，测试代码绑定端口 `0`（由操作系统自动分配空闲端口），两者走完全相同的装配路径。

### ② 为什么第一天就写黑盒集成测试，而不是手点 Apifox？
- **黑盒测试**只通过真实 HTTP 请求校验接口契约（状态码、响应头/体），不耦合内部框架实现——将来即便把 `actix-web` 换成 `axum`，测试一行不用改。
- **随机端口 + 并行安全**：`cargo test` 默认并发跑多个用例，绑定端口 `0` 保证测试用例之间绝不抢端口；测试函数结束时后台服务随运行时自动回收。
- **单测试二进制聚合**：Cargo 会把 `tests/` 根目录每个 `.rs` 编译成独立二进制；全部收口在 `tests/api/main.rs` 下可显著减少后续链接耗时。

### ③ 文档意识与 CI 门禁
- 源码中的 `//!`（模块文档）和 `///`（公共 API 文档）不是普通注释，运行 `cargo doc --no-deps --open` 即可生成可交互的 HTML API 文档。
- `.github/workflows/ci.yml` 从第一阶段就把 `fmt`、`clippy -D warnings`、`test` 和 `RUSTDOCFLAGS="-D warnings" cargo doc` 设为门禁，对应你在 Go 中了解的 `gofmt` / `golangci-lint` / `go test`。

---

## 3. 阅读无障碍：本阶段关键 Rust 语言项

> **阅读原则**：本节只列出可能卡住 Go 同学阅读代码的 5 个核心概念，做到**不阻碍读懂代码即可**。`assert!`、`format!` 等细碎宏和基础语法可直接按直觉理解；异步底层原理留到中后期再接触，**本阶段不必深究**。

| 出现的写法 | 读代码时怎么理解（够用版） | 自行深入查阅 |
| :--- | :--- | :--- |
| `mod` / `pub` / `pub use` | Rust 默认一切私有，加 `pub` 才对外可见（对应 Go 首字母大写）；`pub use` 把子模块内容提一级导出，简化调用路径 | 《Programming Rust》Ch.8<br>`microsoft/RustTraining` (`c-cpp-book`) |
| `Result<T, E>` 与 `?` | `Result` 表示操作可能成功（`Ok`）或失败（`Err`）；行尾 `?` 遇到 `Err` 立即返回错误，类似 Go 的 `if err != nil { return err }` | 《Programming Rust》Ch.7<br>`microsoft/RustTraining` (`c-cpp-book`) |
| `async` / `.await` / `#[tokio::main]` / `tokio::spawn` | 先理解为「可等待网络 I/O 的异步函数」与「在后台启动并发任务（类比 Go `go fn()`）」。**Stage 01 无需了解 Future/Poll 底层原理** | 《Programming Rust》Ch.20<br>`microsoft/RustTraining` (`async-book`) |
| `listener` 传入 `run(listener)` | Rust 默认**按值转移所有权（Move）**：一旦传给 `run`，原变量就不能再用，所以 `helpers.rs` 必须先取出 `port` 再调用 `run` | 《Programming Rust》Ch.4<br>`microsoft/RustTraining` (`c-cpp-book`) |
| 闭包 `\|\| ...` 与 `Option<T>` | `\|\| { ... }` 是匿名函数（`HttpServer::new` 为每个工作线程调用一次）；`Option` 用 `Some(v)` / `None` 显式表示值是否存在，替代 Go 中的 `nil` 或 `-1` | 《Programming Rust》Ch.10, Ch.14<br>`microsoft/RustTraining` (`c-cpp-book`) |

---

## 4. 本地验证与小练习

```bash
# 运行全部黑盒集成测试
cargo test

# 提交前四件套检查
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open

# 启动服务并手工验证（另开终端执行 curl -i http://127.0.0.1:8000/health_check）
cargo run
```

### 思考题
1. **所有权直观实验**：在 [tests/api/helpers.rs](../../tests/api/helpers.rs) 中，试着把读取端口号与启动服务的两行对调：
   ```rust
   // 实验：先调用 run(listener)，再读取 port（观察完编译器报错后请恢复原顺序）
   let server = zero2prod::startup::run(listener).expect("Failed to bind address");
   let port = listener.local_addr().unwrap().port();
   ```
   运行 `cargo test`，仔细阅读 `rustc` 给出的报错信息，思考为什么编译器要在运行前就拦截这种写法。
2. **框架并发模型对比**：在 [src/startup.rs](../../src/startup.rs) 中，`HttpServer::new` 为什么要接收一个闭包 `|| App::new()...`，而不是像 Go 的 Gin 那样直接传入一个全局 `r := gin.Default()` 对象？

---

### 动手练习（建议新开本地练习分支 `practice/stage-01` 完成）

#### 练习 1：补充异常方法黑盒测试（训练测试意识）

- **任务目标**：验证 `GET /health_check` 不会错误接受 `POST` 请求，并顺手确认 `actix-web` 对未注册 HTTP 方法的默认行为（对比 Go `Gin` 默认返回 `404` 还是 `405`）。
- **需修改文件**：[tests/api/health_check.rs](../../tests/api/health_check.rs)
- **修改要求**：
  1. 在文件末尾新增异步测试函数 `health_check_rejects_post_requests`。
  2. 使用 `client.post(...)` 向 `/health_check` 发起真实 `POST` 请求。
  3. 断言请求**未成功**（非 2xx），并进一步断言具体的 HTTP 状态码（先用 `dbg!(response.status());` 或跑一遍测试确认实际状态码，不要凭感觉猜）。
- **参考骨架代码**（追加到 `tests/api/health_check.rs`）：
  ```rust
  #[tokio::test]
  async fn health_check_rejects_post_requests() {
      // Arrange
      let app = spawn_app().await;
      let client = reqwest::Client::new();

      // Act：向只支持 GET 的端点发送 POST 请求
      let response = client
          .post(format!("{}/health_check", app.address))
          .send()
          .await
          .expect("Failed to execute request.");

      // Assert：补全状态码断言（提示：先验证非 2xx，再明确断言具体状态码）
      todo!("断言 response.status() 不为 2xx，并检查实际返回的状态码（如 404/405）")
  }
  ```

#### 练习 2：新增 `GET /ping` 端点并完成「文档 + 测试」闭环（训练工程与文档意识）

- **任务目标**：仿照 `health_check`，完整走通「新建路由模块 → 导出 → 注册 → 写 Rustdoc → 写黑盒集成测试 → 跑通四件套门禁」的开发流程。
- **接口契约**：
  - 请求：`GET /ping`
  - 响应：状态码 `200 OK`，响应正文纯文本 `"pong"`
- **需改动文件清单**：
  1. **新增** `src/routes/ping.rs`：实现 `ping()` 处理函数，并编写至少 1 行 `///` Rustdoc 契约注释。
  2. **修改** `src/routes/mod.rs`：声明 `mod ping;` 并 `pub use ping::*;`。
  3. **修改** `src/startup.rs`：导入 `ping` 并在 `App::new()` 上链式注册 `.route("/ping", web::get().to(ping))`。
  4. **新增** `tests/api/ping.rs` 并在 `tests/api/main.rs` 中添加 `mod ping;`：编写黑盒集成测试，验证状态码为 `200` 且响应体文本等于 `"pong"`。
- **参考骨架代码**：

  `src/routes/ping.rs`：
  ```rust
  //! Ping 连通性测试端点。

  use actix_web::HttpResponse;

  /// `GET /ping` 连通性端点：返回 `200 OK` 与纯文本 `"pong"`。
  pub async fn ping() -> HttpResponse {
      // 提示：查看 HttpResponse::Ok().body(...) 的用法
      todo!("返回 200 OK 且响应体为 \"pong\"")
  }
  ```

  `src/startup.rs`（仅展示需改动片段）：
  ```rust
  use crate::routes::{health_check, ping};
  // ...
  let server = HttpServer::new(|| {
      App::new()
          .route("/health_check", web::get().to(health_check))
          .route("/ping", web::get().to(ping))
  })
  ```

  `tests/api/ping.rs`：
  ```rust
  //! `GET /ping` 黑盒集成测试。

  use crate::helpers::spawn_app;

  #[tokio::test]
  async fn ping_returns_pong() {
      // Arrange
      let app = spawn_app().await;
      let client = reqwest::Client::new();

      // Act
      let response = client
          .get(format!("{}/ping", app.address))
          .send()
          .await
          .expect("Failed to execute request.");

      // Assert
      // 提示：用 response.status().as_u16() 校验 200；
      // 用 response.text().await.expect("...") 读取纯文本响应体并断言等于 "pong"
      todo!("补全状态码与响应体断言")
  }
  ```

- **验收标准**（以下 4 条命令全部零警告通过，且在打开的 Rustdoc 页面中能搜索到 `ping` 文档）：
  ```bash
  cargo fmt --all -- --check
  cargo clippy --all-targets -- -D warnings
  cargo test
  RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open
  ```
