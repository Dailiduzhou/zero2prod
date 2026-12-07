# Zero To Production In Rust（木犀后端组中文工程化学习路线）

> **当前所在分支**：`stage-10-idempotency-worker-and-cicd`（`main` 完整收口版）  
> **新手起步建议**：👉 先看 [总学习路线图 docs/ROADMAP.md](docs/ROADMAP.md) 与 [零 Rust 基础热身清单 docs/PREREQ_RUST.md](docs/PREREQ_RUST.md)，再切到 **`stage-01-web-skeleton`** 循序渐进！  
> **环境安装与国内加速排坑**：👉 请阅读 [docs/SETUP_CN.md](docs/SETUP_CN.md)

本项目 Fork 自经典 Rust 后端工程书籍配套仓库 [LukeMathWalker/zero-to-production](https://github.com/LukeMathWalker/zero-to-production)（保留原 MIT / Apache-2.0 双协议），结合**木犀团队后端组学习计划**进行了整体中文化改造与分支重组：

- **定位**：与社团 Go 主线**平行对照**（按后端知识前置切入），在真实的邮件订阅后端项目演进中学习 Rust，同时反向巩固 Go 后端工程基础。
- **不讲填鸭式语法**：源码保持真实项目的清爽注释密度，概念讲解与动手练习（含改动清单与骨架代码）收敛在每阶段独立的 `docs/stages/stage-XX.md` 中，引导查阅 **《Programming Rust》（第 2 版 / 中文版《Rust 程序设计》）** 与 **[microsoft/RustTraining](https://github.com/microsoft/RustTraining)** 自主消化。
- **三大核心培养目标**：**文档意识**（Rustdoc + 阶段文档）、**测试意识**（黑盒集成测试 / 单元测试 / 属性测试 / Mock / 故障注入 / 并发竞态测试）、**工程思维**（可测性拆分、配置分层、编译期 SQL 校验、容器多阶段构建、可观测性、错误处理、认证鉴权、幂等与无服务器 CI/CD）。

---

## 10 阶段分支学习路线图

所有阶段分支统一基于现代 Rust 依赖栈（Edition 2021、`actix-web 4`、`tokio 1`、`sqlx 0.8`）以**线性历史**串联，任意阶段均 `cargo test` 全绿，并可用 `git diff stage-0N..stage-0(N+1)` 无噪音对比增量改动：

| 序号 | 分支名 | 阶段文档 | 主题 | 对应后端学习内容 |
| :---: | :--- | :--- | :--- | :--- |
| 01 | `stage-01-web-skeleton` | [stage-01.md](docs/stages/stage-01.md) | 最小 Web 服务骨架与黑盒集成测试 | HTTP 基础与 Web 服务、自动化测试与 CI 前瞻 |
| 02 | `stage-02-db-and-config` | [stage-02.md](docs/stages/stage-02.md) | 配置分层、表单反序列化与编译期 SQL 校验 | 关系型数据库与 SQL、ORM / 分层架构、PostgreSQL（需先装 Docker） |
| 03 | `stage-03-docker-and-offline-build` | [stage-03.md](docs/stages/stage-03.md) | Docker 多阶段构建、离线编译与无服务器 CD | Linux 与 Docker 容器化、云原生 12 要素配置 |
| 04 | `stage-04-telemetry-and-logging` | [stage-04.md](docs/stages/stage-04.md) | 结构化日志、请求追踪与敏感信息脱敏 | 分级日志（Logger）、请求日志中间件与可观测性三支柱 |
| 05 | `stage-05-domain-and-property-testing` | [stage-05.md](docs/stages/stage-05.md) | 类型驱动设计（DDD 值对象）与单测/属性测试 | 封装解耦、单元测试与属性测试、DDD 值对象 |
| 06 | `stage-06-http-client-mock-and-tx` | [stage-06.md](docs/stages/stage-06.md) | 外部 HTTP 客户端、Wiremock 模拟测试与数据库事务 | HTTP 客户端与超时、Mock 测试、数据库事务（ACID） |
| 07 | `stage-07-error-handling` | [stage-07.md](docs/stages/stage-07.md) | 生产级错误处理体系与错误链 | 自定义错误、错误包装与错误链排查 |
| 08 | `stage-08-password-and-basic-auth` | [stage-08.md](docs/stages/stage-08.md) | 密码安全（Argon2id）、阻塞隔离与 HTTP Basic Auth | 密码哈希安全、异步并发调度、无状态 Header 认证 |
| 09 | `stage-09-redis-session-and-middleware` | [stage-09.md](docs/stages/stage-09.md) | Redis Session、Flash 消息与鉴权中间件 | Cookie/Session 鉴权、Redis 实战、责任链中间件 |
| **10** | **`stage-10-idempotency-worker-and-cicd`** *(当前)* | **[stage-10.md](docs/stages/stage-10.md)** | **幂等性、事务型发件箱、并发 Worker 与完整 CI/CD 收口** | **并发任务编排、事务与幂等性、覆盖率/安全审计与工程总复盘** |

---

## 快速体验完整项目（Stage 10）

```bash
# 0. 准备本地环境变量文件
cp .env.example .env

# 1. 一键启动 PostgreSQL 15 + Redis 7 并执行全量 13 个数据库迁移
docker compose up -d
SKIP_DOCKER=true ./scripts/init_db.sh

# 2. 运行全部 42 个测试（16 个单元/属性/Mock 测试 + 26 个端到端集成测试）
cargo test

# 3. 离线验证格式、静态检查与全项目 Rustdoc 文档
cargo fmt --all -- --check
SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open

# 4. 启动完整服务（API Server + 后台投递 Worker）
cargo run
```

启动后打开浏览器访问 `http://127.0.0.1:8000/login`：
- 本地默认体验管理员账号：`admin`
- 初始密码：`everythinghastostartsomewhere`

---

## 致谢与许可

- 原项目与书目：[Zero To Production In Rust](https://www.zero2prod.com/) by Luca Palmieri (`LukeMathWalker`)
- 许可协议：与上游一致，采用 [MIT](LICENSE-MIT) 与 [Apache-2.0](LICENSE-APACHE) 双许可协议。
