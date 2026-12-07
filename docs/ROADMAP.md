# Rust 后端工程化学习总路线图（10 阶段索引）

本路线图配合社团常规 Go 后端学习主线**平行对照**使用：**不绑定具体时间节点**，按后端知识前置与能力里程碑切入。每当你在主线掌握对应前置模块后，即可切到对应 Rust 分支对照阅读、跑通测试并完成文末练习。

---

## 如何使用本仓库

1. **零 Rust 基础先过热身清单**：切入 `stage-01` 前，建议先花 2–3 天完成 [docs/PREREQ_RUST.md](PREREQ_RUST.md) 中的最小语法自检，避免直接被所有权与基础语法卡住。
2. **按顺序切换分支学习**（强烈建议从 `stage-01` 起步，不要一上来直接啃最终态）：
   ```bash
   git checkout stage-01-web-skeleton
   ```
3. **对比相邻阶段的增量变化**：10 个分支基于同一套现代依赖栈线性串联，随时可用 `git diff` 精准查看每一步新增了什么代码：
   ```bash
   git diff stage-01-web-skeleton..stage-02-db-and-config
   ```
4. **做动手练习时另开本地分支**：例如 `git checkout -b practice/stage-01`，保持学习阶段分支本身干净。
5. **带着问题自查两份权威资料**：
   - **《Programming Rust》（第 2 版 / 中文版《Rust 程序设计》）**
   - **[microsoft/RustTraining](https://github.com/microsoft/RustTraining)**（包含 `c-cpp-book`、`async-book`、`rust-patterns-book`、`type-driven-correctness-book`、`engineering-book`）

---

## 按能力里程碑切入建议

| 能力里程碑 | 建议具备的前置知识 | 对应推进阶段 |
| :--- | :--- | :--- |
| **热身准备** | 已具备 Go/C 等基础编程经验，完成最小 Rust 语法自检 | [PREREQ_RUST.md](PREREQ_RUST.md) + [SETUP_CN.md](SETUP_CN.md) |
| **里程碑 1：工程底座与容器交付** | 学完基础 Web 服务、SQL 基础并**完成本地 Docker 安装** | **Stage 01 → Stage 02 → Stage 03** |
| **里程碑 2：可观测性、健壮性与安全鉴权** | 陆续接触分层解耦、分级日志、错误处理、Mock 测试与 Redis | **Stage 04 → Stage 05 → Stage 06 → Stage 07 → Stage 08 → Stage 09** |
| **里程碑 3：高可靠异步架构与工程收口** | 了解并发编排、消息队列、事务与接口幂等性及 CI/CD 交付 | **Stage 10**（含完整 CI/CD 门禁、安全审计与架构总复盘） |

---

## 10 阶段分支与学习内容对照总表

| 阶段 | 分支名 | 阶段文档 | 对应后端学习内容 | 核心工程 / 测试亮点 |
| :---: | :--- | :--- | :--- | :--- |
| 01 | `stage-01-web-skeleton` | [stage-01.md](stages/stage-01.md) | HTTP 基础与 Web 服务、测试与 CI 前瞻 | `[lib]`/`[[bin]]` 拆分、随机端口黑盒集成测试、`cargo doc` |
| 02 | `stage-02-db-and-config` | [stage-02.md](stages/stage-02.md) | 关系型数据库与 SQL、ORM / 分层、PostgreSQL（需先装 Docker） | 分层配置、SQL Migration、`sqlx::query!` 编译期校验、测试独立建库 |
| 03 | `stage-03-docker-and-offline-build` | [stage-03.md](stages/stage-03.md) | Linux 与 Docker 容器化、云原生 12 要素配置 | `cargo-chef` 多阶段构建、`SQLX_OFFLINE=true`、`Secret<T>`、带独立迁移的无服务器 CD |
| 04 | `stage-04-telemetry-and-logging` | [stage-04.md](stages/stage-04.md) | 分级日志（Logger）、日志中间件与可观测性三支柱 | `tracing` Span/Event、`TracingLogger`、`LazyLock` + `TEST_LOG` |
| 05 | `stage-05-domain-and-property-testing` | [stage-05.md](stages/stage-05.md) | 封装解耦、单元测试与属性测试、DDD 值对象 | Newtype 值对象（Parse don't validate）、单测 + `quickcheck` 属性测试 |
| 06 | `stage-06-http-client-mock-and-tx` | [stage-06.md](stages/stage-06.md) | HTTP 客户端与超时、Mock 测试、数据库事务（ACID） | `reqwest` 超时、`wiremock` 模拟外部 API、零停机迁移、RAII 事务 |
| 07 | `stage-07-error-handling` | [stage-07.md](stages/stage-07.md) | 自定义错误封装、错误链排查与故障注入 | `thiserror` + `anyhow`、`error_chain_fmt`、数据库故障注入测试 |
| 08 | `stage-08-password-and-basic-auth` | [stage-08.md](stages/stage-08.md) | 密码哈希安全、异步阻塞隔离、无状态 Header 认证 | Argon2id/PHC、Dummy Hash 防时序攻击、`spawn_blocking`、HTTP Basic Auth |
| 09 | `stage-09-redis-session-and-middleware` | [stage-09.md](stages/stage-09.md) | Cookie/Session 鉴权、Redis 实战、责任链中间件 | Redis 7 Session、`TypedSession`、HMAC Flash Cookie、`from_fn` 中间件 |
| 10 | `stage-10-idempotency-worker-and-cicd` | [stage-10.md](stages/stage-10.md) | 并发任务编排、事务与幂等性、CI/CD 覆盖率与安全审计总复盘 | 幂等快照重放、Transactional Outbox、`FOR UPDATE SKIP LOCKED`、`tokio::select!`、覆盖率 + `cargo-deny` |

---

## Rust 语言项自查速查表（按阶段汇总）

| 首次出现阶段 | 语言项 | 《Programming Rust》（第 2 版） | `microsoft/RustTraining` |
| :---: | :--- | :--- | :--- |
| Stage 01 | 模块可见性 (`mod`/`pub`/`pub use`)、`Result`/`?`、Move 所有权、基础 `async`/`.await`、闭包、`Option` | Ch.4, Ch.7, Ch.8, Ch.10, Ch.14, Ch.20 | `c-cpp-book`, `async-book` |
| Stage 02 | 派生宏 `#[derive]`、`web::Data` (`Arc`)、`move` 闭包、结构体 `impl`、`match` | Ch.9, Ch.10, Ch.13, Ch.19, Ch.21 | `c-cpp-book` |
| Stage 03 | `enum` 穷尽匹配、`TryFrom`/`try_into()`、`#[cfg(test)]` 单元测试、`Secret<T>` | Ch.8, Ch.10, Ch.13 | `c-cpp-book`, `engineering-book` |
| Stage 04 | `impl Trait`、`where` + `Send + Sync`、`#[tracing::instrument]`、`std::sync::LazyLock` | Ch.11, Ch.19, Ch.21 | `rust-patterns-book` |
| Stage 05 | Newtype 模式与私有字段、`AsRef<str>`、`let ... else`、`quickcheck` + `Arbitrary` | Ch.9, Ch.10, Ch.13 | `rust-patterns-book`, `type-driven-correctness-book` |
| Stage 06 | 结构体生命周期 `'a`、实现第三方 Trait、`Drop` (RAII) 事务回滚 | Ch.5, Ch.11, Ch.13 | `c-cpp-book` |
| Stage 07 | `thiserror::Error`、`anyhow::Context`、`std::error::Error::source()`、`ResponseError` | Ch.7, Ch.21 | `c-cpp-book` |
| Stage 08 | `spawn_blocking` + `Send + 'static`、覆写 `ResponseError::error_response`、`splitn` / `strip_prefix` | Ch.17, Ch.19, Ch.20 | `async-book`, `c-cpp-book` |
| Stage 09 | `Deref`、`FromRequest`、函数式中间件 `from_fn`、`Next<impl MessageBody>`、`ReqData` | Ch.11, Ch.13 | `rust-patterns-book` |
| Stage 10 | `tokio::select!`、`tokio::join!`、`#[derive(sqlx::Type)]`、`impl Debug + Display` | Ch.11, Ch.20 | `async-book` |
