# Zero To Production In Rust（木犀后端组中文工程化学习路线）

> **当前所在分支**：`stage-09-redis-session-and-middleware`（第 9 阶段 / 共 10 阶段）  
> **本阶段说明文档**：👉 请直接阅读 [docs/stages/stage-09.md](docs/stages/stage-09.md)  
> **零 Rust 基础热身清单**：👉 请先过一遍 [docs/PREREQ_RUST.md](docs/PREREQ_RUST.md)  
> **环境安装与国内加速排坑**：👉 请阅读 [docs/SETUP_CN.md](docs/SETUP_CN.md)

本项目 Fork 自经典 Rust 后端工程书籍配套仓库 [LukeMathWalker/zero-to-production](https://github.com/LukeMathWalker/zero-to-production)（保留原 MIT / Apache-2.0 双协议），结合**木犀团队后端组学习计划**进行了整体中文化改造与分支重组：

- **定位**：与社团 Go 主线**平行对照**（按后端知识前置切入），在真实的邮件订阅后端项目演进中学习 Rust，同时反向巩固 Go 后端工程基础。
- **不讲填鸭式语法**：源码保持真实项目的清爽注释密度，概念讲解与练习收敛在每阶段独立的 `docs/stages/stage-XX.md` 中，引导查阅 **《Programming Rust》（第 2 版 / 中文版《Rust 程序设计》）** 与 **[microsoft/RustTraining](https://github.com/microsoft/RustTraining)** 自主消化。
- **三大核心培养目标**：**文档意识**（Rustdoc + 阶段文档）、**测试意识**（黑盒集成测试 / 单元测试 / 属性测试 / Mock / 故障注入 / 并发竞态测试）、**工程思维**（可测性拆分、配置分层、编译期 SQL 校验、容器多阶段构建、可观测性、错误处理、认证鉴权、幂等与无服务器 CI/CD）。

---

## 10 阶段分支学习路线图

所有阶段分支统一基于现代 Rust 依赖栈（Edition 2021、`actix-web 4`、`tokio 1`、`sqlx 0.8`）以**线性历史**串联，切换任意阶段后均可直接 `cargo test` 全绿，并可用 `git diff stage-08-password-and-basic-auth..stage-09-redis-session-and-middleware` 无噪音对比每一阶段的新增架构与注释：

| 序号 | 分支名 | 主题 | 对应后端学习内容 |
| :---: | :--- | :--- | :--- |
| 01 | `stage-01-web-skeleton` | 最小 Web 服务骨架与黑盒集成测试 | HTTP 基础与 Web 服务、自动化测试与 CI 前瞻 |
| 02 | `stage-02-db-and-config` | 配置分层、表单反序列化与编译期 SQL 校验 | 关系型数据库与 SQL、ORM / 分层架构、PostgreSQL（需先装 Docker） |
| 03 | `stage-03-docker-and-offline-build` | Docker 多阶段构建、离线编译与无服务器 CD | Linux 与 Docker 容器化、云原生 12 要素配置 |
| 04 | `stage-04-telemetry-and-logging` | 结构化日志、请求追踪与敏感信息脱敏 | 分级日志（Logger）、请求日志中间件与可观测性三支柱 |
| 05 | `stage-05-domain-and-property-testing` | 类型驱动设计（DDD 值对象）与单测/属性测试 | 封装解耦、单元测试与属性测试、DDD 值对象 |
| 06 | `stage-06-http-client-mock-and-tx` | 外部 HTTP 客户端、Wiremock 模拟测试与数据库事务 | HTTP 客户端与超时、Mock 测试、数据库事务（ACID） |
| 07 | `stage-07-error-handling` | 生产级错误处理体系与错误链 | 自定义错误、错误包装与错误链排查 |
| 08 | `stage-08-password-and-basic-auth` | 密码安全（Argon2id）、阻塞隔离与 HTTP Basic Auth | 密码哈希安全、异步并发调度、无状态 Header 认证 |
| **09** | **`stage-09-redis-session-and-middleware`** *(当前)* | **Redis Session、Flash 消息与鉴权中间件** | **Cookie/Session 鉴权、Redis 实战、责任链中间件** |
| 10 | `stage-10-idempotency-worker-and-cicd` (`main`) | 幂等性、事务型发件箱、并发 Worker 与完整 CI/CD 收口 | 并发任务编排、事务与幂等性、覆盖率/安全审计与工程总复盘 |

---

## 本阶段快速体验（Stage 09）

本阶段开始引入 **Redis 7** 作为 Session 会话存储：

```bash
# 0. 准备本地环境变量文件
cp .env.example .env

# 1. 一键启动 PostgreSQL 15 + Redis 7 并执行迁移
docker compose up -d
SKIP_DOCKER=true ./scripts/init_db.sh

# 2. 运行全部单元测试与集成测试（含登录、改密、登出、Flash 消息与鉴权中间件测试）
cargo test

# 3. 离线检查格式、静态分析与 Rustdoc
cargo fmt --all -- --check
SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open

# 4. 启动服务并在浏览器体验登录与管理后台（默认账号 admin / everythinghastostartsomewhere）
cargo run
```

---

## 致谢与许可

- 原项目与书目：[Zero To Production In Rust](https://www.zero2prod.com/) by Luca Palmieri (`LukeMathWalker`)
- 许可协议：与上游一致，采用 [MIT](LICENSE-MIT) 与 [Apache-2.0](LICENSE-APACHE) 双许可协议。
