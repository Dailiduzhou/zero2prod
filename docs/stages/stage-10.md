# Stage 10：幂等性设计、事务型发件箱、并发 Worker 与完整 CI/CD 收口

> **所属分支**：`stage-10-idempotency-worker-and-cicd`（亦为 `main` 最终完整版）  
> **对应学习内容**：并发控制与任务编排、数据库事务与接口幂等性、异步任务队列、CI/CD 覆盖率/安全审计与全路线工程复盘  
> **对比上一阶段变动**：`git diff stage-09-redis-session-and-middleware..stage-10-idempotency-worker-and-cicd`

---

## 1. 当前阶段现状与新增实现

Stage 09 解决了「谁能进入管理后台发期刊」，但仍遗留两个典型的线上高危缺陷：**用户连点两次提交（或网络超时重试）会给全体订阅者重复发两封邮件**；**同步循环发信在订阅者变多时会直接打爆 HTTP 超时**。本阶段在收口业务可靠性的同时，将整套工程质量体系固化为自动化 CI/CD 门禁：

- **接口幂等性（Idempotency Key + 响应快照重放）**：
  - `GET /admin/newsletters` 在表单隐藏域注入唯一 `idempotency_key`（UUID v4）；
  - `src/idempotency/` 利用 PostgreSQL `ON CONFLICT DO NOTHING` + 唯一键行锁协调重复与并发提交：首次请求处理完毕后将 HTTP 状态码、响应头（自定义 PG 复合类型 `header_pair`）与响应体存入 `idempotency` 表，重复提交直接重放同一份响应。
- **事务型发件箱（Transactional Outbox）+ 后台并发 Worker**：
  - `POST /admin/newsletters` 不再直接调用外部邮件 API，而是在**同一个数据库事务**内写入 `newsletter_issues`、批量插入 `issue_delivery_queue` 并提交幂等响应，瞬间返回；
  - 新增 `src/issue_delivery_worker.rs`，通过 `SELECT ... FROM issue_delivery_queue FOR UPDATE SKIP LOCKED LIMIT 1` 安全地并发抢占任务并异步投递。
- **双常驻任务编排**：`src/main.rs` 用 `tokio::select!` 同时监控 HTTP API 服务与后台 Worker，任一任务意外退出即记录根因并结束进程，交由容器编排器重启。
- **完整 CI/CD 质量门禁与供应链审计**：
  - [.github/workflows/ci.yml](../../.github/workflows/ci.yml) 在原有 `fmt`、`clippy`、`test`、`sqlx prepare --check` 与 `rustdoc` 产物基础上新增 **`cargo-llvm-cov` 测试覆盖率** HTML 产物；
  - [.github/workflows/audit.yml](../../.github/workflows/audit.yml) + [deny.toml](../../deny.toml) 每日定时与依赖变更时通过 `cargo-deny` 扫描已知安全漏洞（RustSec）；
  - [.github/workflows/cd.yml](../../.github/workflows/cd.yml) 在容器冒烟前通过 `sqlx-cli` 执行全部 13 个独立迁移，确保 API Server 与后台 Worker 均健康运行，并在打 `v*` Tag 时自动推送镜像到 `ghcr.io`；
  - 新增总路线图索引 [docs/ROADMAP.md](../ROADMAP.md)。

### 本阶段新增 / 核心修改文件

| 文件 | 变更类型 | 职责 |
| :--- | :---: | :--- |
| [src/idempotency/key.rs](../../src/idempotency/key.rs) & [persistence.rs](../../src/idempotency/persistence.rs) | 新增 | `IdempotencyKey` Newtype、`try_processing` 幂等状态机与 `save_response` 响应持久化 |
| [src/issue_delivery_worker.rs](../../src/issue_delivery_worker.rs) | 新增 | 基于 `FOR UPDATE SKIP LOCKED` 的后台队列消费 Worker |
| [src/routes/admin/newsletter/get.rs](../../src/routes/admin/newsletter/get.rs) & [post.rs](../../src/routes/admin/newsletter/post.rs) | 修改 | 表单注入幂等键，改为事务型发件箱原子入队 |
| [src/main.rs](../../src/main.rs) | 修改 | `tokio::spawn` + `tokio::select!` 并行编排 API Server 与 Worker |
| `migrations/20220313*`（4 个迁移） | 新增 | `header_pair`、`idempotency`、`newsletter_issues`、`issue_delivery_queue` |
| [tests/api/helpers.rs](../../tests/api/helpers.rs) & [newsletter.rs](../../tests/api/newsletter.rs) | 修改 | `dispatch_all_pending_emails` 确定性排空队列、幂等重复提交测试与 `tokio::join!` 并发竞态测试 |
| [.github/workflows/ci.yml](../../.github/workflows/ci.yml)、[cd.yml](../../.github/workflows/cd.yml)、[audit.yml](../../.github/workflows/audit.yml)、[deny.toml](../../deny.toml) | 修改/新增 | 覆盖率报告、供应链安全审计与带独立迁移的无服务器 CD |
| [docs/ROADMAP.md](../ROADMAP.md) | 新增 | 10 阶段全景导航、能力里程碑与 Rust 语言项自查总索引 |

---

## 2. 核心工程、测试与架构总复盘

### ① Transactional Outbox vs Kafka / RabbitMQ（破解“双写一致性”难题）
- 很多同学在学完消息队列（如 Kafka / Sarama）后，遇到异步任务的第一反应是「写完业务表立刻发一条消息到 Kafka」。但这里暗藏经典的**双写一致性坑**：如果数据库提交成功了、发 Kafka 却因网络抖动失败（或反之），就会丢消息或发幽灵消息！
- **事务型发件箱（Transactional Outbox）**正是解决这一难题的工业级标准解法：
  - **中小规模场景（本仓库做法）**：直接把待投递任务表（`issue_delivery_queue`）与业务表（`newsletter_issues`）放在**同一个 PostgreSQL 事务**里原子提交，后台多个 Worker 用 `FOR UPDATE SKIP LOCKED` 并发抢占消费，零额外中间件运维成本；
  - **超大规模 / 微服务解耦场景**：同样先在本地数据库事务写业务表 + Outbox 表，再由独立 Relay / CDC（如 Debezium）把 Outbox 表增量可靠投递到 Kafka——这样既享受了 Kafka 的高吞吐削峰与多消费组解耦，又彻底消灭了双写不一致（与分布式事务中的最终一致性/本地消息表思想完全相通）。

### ② `tokio::select!` 并发编排与 Go `context` / 优雅停机对照
- `src/main.rs` 里的 `tokio::spawn` + `tokio::select!` 对应你在 Go 中熟悉的 `goroutine` + `select {}` / `errgroup`：同时监管多个常驻子服务，任一退出立即感知。
- **进阶思考（对照 Go `context.Context`）**：目前 `select!` 在任一分支退出后直接结束进程；在真实云原生（K8s）部署中，收到 `SIGTERM` 信号时通常会配合 `tokio_util::sync::CancellationToken`（类比 Go 的 `ctx, cancel := signal.NotifyContext(...)`）通知 HTTP 服务停止接收新连接、等待当前 Worker 手头这封邮件发完提交事务后再退出，实现零丢任务的**优雅停机（Graceful Shutdown）**。

### ③ 并发竞态与确定性异步测试
- **并发幂等测试**：[tests/api/newsletter.rs](../../tests/api/newsletter.rs) 用 `tokio::join!(response1, response2)` 在同一毫秒并发发送两个完全相同的提交，验证数据库唯一键行锁确实挡住了竞态重复投递。
- **把“异步”变成“确定性可测”**：测试里不拉起无限 `sleep(10s)` 的 `worker_loop` 去碰运气等邮件发完，而是直接复用 `try_execute_task()` 在 `dispatch_all_pending_emails()` 里同步排空队列——测试毫秒级结束、绝不偶发抖动（Flaky）。

### ④ 全项目 10 阶段架构总览

```text
HTTP Request
  └── TracingLogger (request_id + 耗时)
        └── SessionMiddleware (Redis Session) + FlashMessages (HMAC Cookie)
              ├── 公开路由: /  /health_check  /subscriptions  /subscriptions/confirm  /login
              │     └── Domain 值对象 (Parse, don't validate) + sqlx 事务 + EmailClient
              └── /admin/* (reject_anonymous_users 鉴权中间件注入 UserId)
                    └── /admin/newsletters (Idempotency 幂等状态机 + Transactional Outbox)
                                                      │
                                                      ▼
                                   PostgreSQL (issue_delivery_queue)
                                                      │  FOR UPDATE SKIP LOCKED
                                                      ▼
                              Background Worker (tokio::select! 与 API 并行编排)
```

把这 10 个阶段放回你的 Go 后端开发中复盘，真正带得走的不是某个框架的 API，而是跨语言的**三大底层素养**：
1. **文档意识**：代码即文档（`cargo doc --no-deps`），把模块职责、契约边界和环境排坑写清楚，新接手的人 10 分钟就能跑通项目。
2. **测试意识**：测试金字塔分层协作——毫秒级单元测试 + `quickcheck` 属性测试 + `wiremock` 模拟外部依赖 + 随机端口隔离库黑盒集成测试 + 故障注入测试 + `tokio::join!` 并发竞态测试。
3. **工程思维**：用类型系统提前拦截非法状态、用编译期校验代替人肉检查、用事务与幂等兜底网络不可靠、用 CI/CD 把规范固化成不可绕过的流水线。

---

## 3. 阅读无障碍：本阶段关键 Rust 语言项

| 出现的写法 | 读代码时怎么理解（够用版） | 自行深入查阅 |
| :--- | :--- | :--- |
| `tokio::select! { o = task1 => ..., o = task2 => ... }` | 同时等待多个异步任务，**谁先结束就先处理谁**，并自动取消其余未完成分支（类似 Go 的 `select` 多路复用） | 《Programming Rust》Ch.20<br>`microsoft/RustTraining` (`async-book`) |
| `tokio::join!(fut1, fut2)` | 并发执行两个异步任务并等待**两者全部完成**（本阶段用于并发双提交竞态测试） | 《Programming Rust》Ch.20<br>`microsoft/RustTraining` (`async-book`) |
| `#[derive(sqlx::Type)] #[sqlx(type_name = "header_pair")]` | 告诉 `sqlx` 把 Rust 结构体直接映射到 PostgreSQL 自定义复合类型 `header_pair` | `sqlx` `Type` 派生宏文档 |
| `impl Debug + Display`（函数参数位置） | 简写泛型约束：`report_exit` 可以接受任意同时实现 `Debug` 和 `Display` 的错误类型（兼容 `std::io::Error` 与 `anyhow::Error`） | 《Programming Rust》Ch.11<br>`microsoft/RustTraining` (`c-cpp-book`) |

---

## 4. 本地全量验证与动手实战

```bash
# 1. 一键启动 PostgreSQL 15 + Redis 7 并执行全量 13 个数据库迁移
docker compose up -d
SKIP_DOCKER=true ./scripts/init_db.sh

# 2. 运行全部 42 个测试（16 个单元/属性/Mock 测试 + 26 个端到端集成测试）
cargo test

# 3. 离线验证格式、静态检查与全项目 Rustdoc 文档
cargo fmt --all -- --check
SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open

# 4. 启动完整双任务服务（API Server + Background Worker）
cargo run
# 浏览器访问 http://127.0.0.1:8000/login（账号 admin，密码 everythinghastostartsomewhere）
```

### 思考题
1. **竞态链路推演**：在 `concurrent_form_submission_is_handled_gracefully` 测试中，两个带相同 `idempotency_key` 的请求几乎同时到达 `try_processing()`。请结合 PostgreSQL 唯一索引行锁说明：为什么第二个请求的 `INSERT ... ON CONFLICT DO NOTHING` 不会立即报错返回，而是会等第一个事务 `commit()` 后安全读出已保存的响应？
2. **跨语言与演进反思**：
   - 对比你在社团用 Go 写过的后端项目——哪 2 个工程设计（如 Newtype 值对象、测试隔离库、错误链、事务型发件箱、无服务器容器冒烟测试）可以**直接搬回 Go 项目**里立刻提质？
   - 如果将来业务量涨到 10 倍，要把后台 Worker 从 `src/main.rs` 拆成独立水平扩展的多个 K8s Pod，现有的数据库表结构和 `FOR UPDATE SKIP LOCKED` 需要大改吗？

---

### 动手练习（建议在本地练习分支 `practice/stage-10` 完成）

#### 练习 1：补齐 `IdempotencyKey` 边界单元测试与空幂等键 400 集成测试

- **任务目标**：[src/idempotency/key.rs](../../src/idempotency/key.rs) 约束了幂等键非空且长度严格小于 50 字符，但尚无对应单测与空键集成测试。
- **需修改文件**：[src/idempotency/key.rs](../../src/idempotency/key.rs) 与 [tests/api/newsletter.rs](../../tests/api/newsletter.rs)
- **修改要求**：
  1. 在 `src/idempotency/key.rs` 末尾添加 `#[cfg(test)] mod tests`，验证空字符串被拒、49 字符通过、50 字符被拒。
  2. 在 `tests/api/newsletter.rs` 新增集成测试 `newsletter_rejects_empty_idempotency_key`，登录后提交 `"idempotency_key": ""` 断言返回 `400 Bad Request`。
- **参考骨架代码**（追加到 `src/idempotency/key.rs`）：
  ```rust
  #[cfg(test)]
  mod tests {
      use super::IdempotencyKey;
      use claims::{assert_err, assert_ok};

      #[test]
      fn empty_and_boundary_keys_are_validated() {
          assert_err!(IdempotencyKey::try_from(String::new()));
          todo!("补充 49 字符 Ok 与 50 字符 Err 的边界断言")
      }
  }
  ```

#### 练习 2（核心架构编码）：为后台投递 Worker 增加「瞬时故障有限次重试」机制

- **任务目标**：观察 [src/issue_delivery_worker.rs](../../src/issue_delivery_worker.rs) 的 `try_execute_task()`——目前只要 `email_client.send_email(...)` 返回瞬时网络错误（例如上游 500 或限流），代码就只记一条 `error` 日志然后直接 `delete_task()` 丢弃了任务！请亲手改造发件箱与 Worker，实现**最多重试 3 次**的真实投递容错：
- **需改动文件清单**：
  1. **新增迁移**（练习分支内）：给 `issue_delivery_queue` 新增 `n_retries SMALLINT NOT NULL DEFAULT 0`（可选再加 `execute_after TIMESTAMPTZ NOT NULL DEFAULT now()` 实现退避）。
  2. **修改** [src/issue_delivery_worker.rs](../../src/issue_delivery_worker.rs)：
     - 当 `email_client.send_email(...)` 返回 `Err` 时，若当前 `n_retries + 1 < 3`，不删除任务，而是执行 `UPDATE issue_delivery_queue SET n_retries = n_retries + 1 WHERE ...`（练习中可直接用非宏 `sqlx::query(...)` 避免重生成 `.sqlx/`）；
     - 若重试次数已达上限或邮箱格式本身非法（永久错误），才记录错误并 `delete_task()`。
  3. **修改** [tests/api/newsletter.rs](../../tests/api/newsletter.rs)：用 `wiremock` 模拟「第 1 次 500 失败（`.up_to_n_times(1)`）、第 2 次 200 成功」，调用 `dispatch_all_pending_emails()` 验证重试后最终成功送达！

#### 进阶工程闭环挑战（选做，适合组会分享）

1. **测试覆盖率实战**：安装 `cargo-llvm-cov`（配合 `rustup component add llvm-tools-preview`），运行 `cargo llvm-cov --all-features --workspace --html --open`，挑出一个覆盖率偏低的模块补充测试并观察覆盖率真实提升。
2. **完整 Tag 发布流水线演练**：在自己的 GitHub Fork 仓库推送 `git tag v0.1.0 && git push origin v0.1.0`，在 Actions 与 Packages 页面亲眼验证 5 个 CI Job（`fmt`/`clippy`/`test`/`doc`/`coverage`）、`Security Audit` 与 CD 自动推镜像到 `ghcr.io` 全绿跑通。
