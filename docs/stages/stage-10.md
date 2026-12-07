# Stage 10：幂等性、事务型发件箱、后台 Worker 与完整 CI/CD 收口

> 分支：`stage-10-idempotency-worker-and-cicd`（与 `main` 一致，全项目最终完成态） ｜ 增量对比：`git diff stage-09-redis-session-and-middleware..stage-10-idempotency-worker-and-cicd`

---

## 同步群发接口的两个致命生产隐患

到 Stage 09 为止，管理后台已经有了完整的登录态与权限控制，但 `POST /admin/newsletters` 的核心投递逻辑依然非常脆弱：

1. **不幂等（重复发送）** ：如果作者手抖双击“发布”按钮，或者手机网络抖动导致浏览器重发请求，所有订阅者都会收到两封一模一样的邮件；
2. **同步阻塞 + 部分失败不可恢复** ：在一个 HTTP 请求里 `for` 循环同步发几千封邮件，不仅请求必然超时，一旦发到第 50 封时下游 Postmark 抖动报错，前面 49 人收到了、后面的人全丢，系统根本不知道该从哪里续传。

本阶段用后端分布式系统最经典的三板斧彻底解决这两个难题： **幂等性键与快照重放** 、 **事务型发件箱（Transactional Outbox）** 与 **并发安全的后台投递 Worker** ，并补齐完整 CI/CD 质量门禁收口。

---

## 幂等性键（Idempotency Key）与并发竞态防护

要让重复提交只生效一次，前端发布表单会在渲染时附带一个隐藏的随机 UUID 作为 **`idempotency_key`** （由 `src/idempotency/key.rs` 的强类型值对象校验非空且 `< 50` 字节）。

但真正棘手的是 **并发竞态** ：如果两个携带相同 `idempotency_key` 的请求在 **同一毫秒** 到达服务端，朴素的「先 `SELECT` 查有没有 → 没有再 `INSERT`」会被并发瞬间击穿，导致发两遍邮件！

打开 `src/idempotency/persistence.rs`，解法直接借助 PostgreSQL 的唯一主键约束与行锁：
1. 在事务内执行 **`INSERT INTO idempotency (user_id, idempotency_key, created_at) VALUES ($1, $2, now()) ON CONFLICT DO NOTHING`** ；
2. 如果影响行数为 `1`，说明当前请求抢占成功（`NextAction::StartProcessing(transaction)`），继续执行业务，并在事务提交前调用 `save_response` 把 HTTP 状态码、响应头和响应体完整存入 `idempotency` 表；
3. 如果影响行数为 `0`，说明已有相同请求正在处理或已完成——PostgreSQL 的行锁会自动挂起第二个请求，等胜出者提交快照后，直接走 `NextAction::ReturnSavedResponse` 把缓存好的响应原样重放回去！

`tests/api/newsletter.rs` 中特意用 **`tokio::join!`** 同时并发发出两个相同请求，把这种高并发竞态场景固化成了自动化回归测试。

---

## 事务型发件箱（Transactional Outbox）与后台 Worker

解决“发到一半挂掉”的关键，是把 **「接受发布请求」** 与 **「实际发邮件」** 异步解耦。

### 1. 为什么不直接写完 DB 再发 Kafka / RabbitMQ？
如果先提交 PostgreSQL 事务、再调用消息队列 `Produce()`，一旦发消息前进程 OOM 或网络断连，就会出现「数据库说期刊已发布，队列里却没有任务」的双写不一致。

**Transactional Outbox（事务型发件箱）** 的做法极其稳健：直接在同一个 PostgreSQL 数据库里建表 `newsletter_issues` 与 `issue_delivery_queue`，在 `POST /admin/newsletters` 的 **同一个数据库事务** 中原子写入「幂等占位 + 期刊正文 + 每个已确认订阅者的待投递任务」，然后毫秒级返回 `303` 响应——要么全部落库，要么全部回滚，天然做到 **At-least-once（至少一次）** 投递保障！

### 2. 多实例并发消费不重复：`FOR UPDATE SKIP LOCKED`
打开 `src/issue_delivery_worker.rs`，常驻后台 Worker 不断从 `issue_delivery_queue` 捞取待发任务。为了支持未来同时跑多个应用副本而不互相抢重同一封邮件，SQL 使用了 PostgreSQL 的并发队列利器：

```sql
SELECT newsletter_issue_id, subscriber_email
FROM issue_delivery_queue
FOR UPDATE SKIP LOCKED
LIMIT 1
```

`FOR UPDATE` 锁定当前事务领到的那一行，`SKIP LOCKED` 让其他并发 Worker 直接跳过已被锁定的行去领下一条——既绝不重复发给同一个人，也不会互相锁死等待。邮件发送成功后，在同一事务内删除该队列行并提交；当前初版在遇到发信报错时仅记录日志并删除任务，思考题与练习 2 会带你将其升级为有限次重试 + 退避策略。

最后打开 `src/main.rs`，应用入口通过 **`tokio::select!`** 同时编排 HTTP 服务与后台 Worker 两个长驻异步任务，任意一方异常退出都会立即记录日志并触发优雅感知。

<details>
<summary>补充：完整 CI/CD 质量门禁与供应链安全审计收口</summary>

到 Stage 10，仓库的自动化工程防线已全部闭环：
- **CI（`.github/workflows/ci.yml`）** ：`rustfmt` 格式检查 →`clippy -D warnings` 静态分析 → PostgreSQL 15 + Redis 7 全量测试（单元 / 属性 / Mock / 故障注入 / 并发竞态）+ `sqlx` 离线快照校验 →`rustdoc -D warnings` 文档门禁 → **`cargo-llvm-cov`** 代码覆盖率报告 → **`cargo-deny`** （搭配 `.github/workflows/audit.yml` 与 `deny.toml`）开源许可证与 RustSec 安全漏洞审计；
- **CD（`.github/workflows/cd.yml`）** ：多阶段生产镜像构建 → 独立发布前数据库迁移 → 联动 Postgres + Redis 的容器化端到端冒烟测试 → 打 `v*` Tag 自动推送至 GHCR。

</details>

---

## 本地验证、动手实践与全路线收官

```bash
# 1. 启动 PostgreSQL 15 + Redis 7 并跑完所有最新迁移
docker compose up -d
SKIP_DOCKER=true ./scripts/init_db.sh

# 2. 运行全量测试（包含幂等重放、并发竞态与后台 Worker 投递测试）
cargo test

# 3. 运行完整工程门禁（含文档与可选的供应链审计）
cargo fmt --all -- --check
SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open
# （如本地已安装 cargo-deny）cargo deny check advisories bans sources
```

### 思考题
1. **并发竞态原理** ：追踪 `src/idempotency/persistence.rs` 的 `try_processing`，当 `tokio::join!` 同时发起两个相同 `idempotency_key` 的事务执行 `INSERT ... ON CONFLICT DO NOTHING` 时，PostgreSQL 内部发生了什么？为什么第二个请求不会立刻报错？
2. **后台 Worker 退避重试设计** ：当前 `src/issue_delivery_worker.rs` 在发信失败时只记录错误日志便直接删除任务；如果改为保留任务并无限立即重试，如果某个邮箱服务器宕机 1 小时，无限立即重试会引发什么问题？你会如何通过 `n_retries` 与 `execute_after` 字段实现指数退避与死信告警？

### 动手练习（建议在本地练习分支 `practice/stage-10` 完成）

#### 练习 1：为 `IdempotencyKey` 补充边界单元测试
阅读 `src/idempotency/key.rs`，在文件末尾新增 `#[cfg(test)] mod tests`，覆盖空串被拒、50 字节超长被拒、49 字节合法通过、合法 UUID 通过 4 个毫秒级用例，并运行 `cargo test --lib idempotency` 验证。

#### 练习 2：验证后台 Worker 在偶发 `500` 故障后的重试投递
在 `tests/api/newsletter.rs` 中新增 `transient_errors_do_not_cause_duplicate_deliveries_on_retries`，用 `wiremock` 模拟第 1 次发信返回 `500`、第 2 次恢复 `200`，调用 `dispatch_all_pending_emails` 验证后台 Worker 不会丢掉任务且最终成功送达（进阶挑战：新增 Migration 为 `issue_delivery_queue` 加入 `n_retries` 与 `execute_after` 列并改造 `dequeue_task`），最后跑通四件套验收。

<details>
<summary>练习 2 参考骨架代码</summary>

```rust
#[tokio::test]
async fn transient_errors_do_not_cause_duplicate_deliveries_on_retries() {
    let app = spawn_app().await;
    create_confirmed_subscriber(&app).await;
    app.test_user.login(&app).await;

    // 第 1 次发信模拟 Postmark 500 故障，第 2 次恢复 200
    Mock::given(path("/email"))
        .and(method("POST"))
        .respond_with(ResponseTemplate::new(500))
        .up_to_n_times(1)
        .expect(1)
        .mount(&app.email_server)
        .await;
    Mock::given(path("/email"))
        .and(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&app.email_server)
        .await;

    // 提交群发表单，再执行 dispatch_all_pending_emails()，验证最终成功送达且队列清空
    todo!("提交群发请求并验证后台 Worker 在偶发 500 后重试成功")
}
```

</details>

<details>
<summary>延伸查阅：本阶段涉及的 Rust 语言项</summary>

涉及 `tokio::select!` 与 `tokio::join!` 并发编排、`tokio::spawn` 后台任务以及 `#[derive(sqlx::Type)]` 映射 PostgreSQL 自定义复合类型时，可查阅《Programming Rust》（第 2 版）Ch.20、Tokio 官方教程与 `sqlx` PostgreSQL 类型文档。

</details>

---

> **全路线完结复盘** ：恭喜走完全部 10 个阶段！建议对照 [ROADMAP.md](../ROADMAP.md) 做一次 15 分钟复盘，把沉淀下来的 **类型驱动建模、分层测试体系、零停机迁移、错误链、密码安全、Session 中间件、幂等性与 Outbox Worker、CI/CD 门禁** 迁移回你正在开发的 Go / Rust 项目中。
