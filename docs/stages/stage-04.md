# Stage 04：结构化日志、请求追踪与测试日志控制

> 分支：`stage-04-telemetry-and-logging` ｜ 增量对比：`git diff stage-03-docker-and-offline-build..stage-04-telemetry-and-logging`

---

## 为什么 `println!` 在生产环境几乎不可用？

在 Stage 02 中，遇到数据库报错时我们随手写了一句 `println!("Failed to execute query: {e}")`。在本地跑单个请求时它看起来够用，但一旦服务上线、每秒并发处理几十个请求，纯文本 `println!` 会立刻暴露出三个致命问题：

1. **无法关联同一请求的上下文** ：多个并发请求的日志交错输出，你根本分不清某条 SQL 报错属于哪个用户、哪次请求；
2. **无法按级别动态开关** ：想在排障时临时打开调试日志，只能改代码、重新编译、重新发版；
3. **无法被日志平台检索聚合** ：现代云原生系统会把容器的 `stdout` 收集到日志系统（如 ELK / Loki / Datadog），纯文本字符串很难按 `request_id`、`http.status_code` 或耗时阈值做过滤与告警。

本阶段我们引入 Rust 生态的 **可观测性（Telemetry）** 基础设施 `tracing`，把零散的打印语句升级为带请求追踪的结构化 JSON 日志管道。

---

## 为什么选 `tracing` 而不只是传统 `log`？核心在于 `Span`（区间）

在 Go 项目中，我们常用 `zap` 或 `slog` 记录离散的 **日志事件（Event）** ——即「某个时间点发生了什么」。如果想把一次 HTTP 请求里的多条日志串起来，通常要在 Gin 中间件里手动生成 `request_id`，塞进 `context.Context`，再一层层透传到每个业务函数。

异步并发程序尤其需要回答一个问题：「某个请求从进入路由、写库到返回， **每一段分别耗时多久** ？」。Rust 的 `tracing` 原生引入了 **Span（跨度 / 时间区间）** 的概念：

- **Event（点）** ：发生在某一瞬间的事件（如 `tracing::error!`）；
- **Span（区间）** ：拥有明确的开始（`enter`）与结束（`exit`）时间，可以嵌套父子关系，并附带结构化键值对上下文。

打开 `src/startup.rs` 与 `src/routes/subscriptions.rs`，本阶段形成了三层自动嵌套的 Span 树：

```text
HTTP Request Span (由 TracingLogger 中间件自动创建，生成唯一 request_id)
  └── Adding a new subscriber (subscribe 函数，附加 subscriber_email / subscriber_name)
        └── Saving new subscriber details in the database (insert_subscriber 函数，独立观测 SQL 耗时与错误)
```

子 Span 会自动继承父 Span 的 `request_id` 与上下文，并且在退出时自动统计毫秒级耗时（`elapsed_milliseconds`），完全省去了手写 `ctx` 透传和手动计时的样板代码。

<details>
<summary>补充：结构化日志与可观测性三支柱（Logs / Traces / Metrics）的关系</summary>

现代后端可观测性通常分为三大支柱：
- **Logs（日志）** ：离散的结构化事件记录，适合排查具体报错详情（如 `zap` /`tracing` Event）；
- **Traces（链路追踪）** ：记录单次请求跨函数、跨服务的调用树与各段耗时（如 `tracing` Span + `request_id`，或 OpenTelemetry）；
- **Metrics（指标）** ：可聚合的时间序列统计数值，如 QPS、P99 延迟、错误率（如 Prometheus + Grafana）。

本阶段用 `tracing` 一套抽象同时覆盖了 **Logs** 与 **单机 Traces** ；未来需要对接 Prometheus 或 Jaeger 时，只需在订阅器管道里挂载对应的 Exporter 层，业务代码里的埋点一行不用改。

</details>

---

## 拆解 `src/telemetry.rs`：组合式日志管道与 `sink` 依赖注入

打开 `src/telemetry.rs`，`get_subscriber` 没有把日志逻辑写死在一团，而是利用 `tracing-subscriber` 的 **分层（Layer）** 架构，像搭积木一样把三个独立职责拼在 `Registry` 上：

1. **`EnvFilter`（过滤层）** ：优先读取 `RUST_LOG` 环境变量（例如 `RUST_LOG=sqlx=debug,zero2prod=info`），未设置时回退到代码传入的默认级别（`info`）——实现不改代码、不重编二进制即可动态调整日志粒度；
2. **`JsonStorageLayer`（上下文存储层）** ：负责把父子 Span 上挂载的键值对字段存下来，供下游格式化层统一输出；
3. **`BunyanFormattingLayer`（格式化输出层）** ：将每条日志按 Bunyan 规范序列化为单行 JSON，输出到指定的 `sink`。

另外，像 `actix-web` 或部分老依赖内部依然使用传统的 `log` crate 打日志。`init_subscriber` 中调用的 **`LogTracer::init()`** 充当了桥梁，把传统 `log` 事件统一转发进 `tracing` 管道，避免日志割裂。

### 为什么要把 `sink` 参数化？

注意 `get_subscriber` 没有在内部写死 `std::io::stdout`，而是把输出目标 `sink` 做成了泛型参数：
- **生产环境（`src/main.rs`）** ：传入 `std::io::stdout`，符合 12-Factor 与 Docker 容器日志采集规范；
- **集成测试（`tests/api/helpers.rs`）** ：默认传入 `std::io::sink`（直接丢弃输出，保持 `cargo test` 终端干净）；需要排查单条失败用例时，只要在命令前加上 `TEST_LOG=true`，就会临时切换到 `std::io::stdout` 打印完整 JSON 日志。

<details>
<summary>补充：如何读懂 <code>get_subscriber</code> 函数签名里的复杂 Trait 约束？</summary>

在 `src/telemetry.rs` 中，你可能会被 `get_subscriber` 的签名吓一跳：

```rust
pub fn get_subscriber<Sink>(
    name: String,
    env_filter: String,
    sink: Sink,
) -> impl Subscriber + Sync + Send
where
    Sink: for<'a> MakeWriter<'a> + Send + Sync + 'static,
```

读代码时抓住两个核心意图即可，不必深究形式推导：
- **返回值 `impl Subscriber + Sync + Send`** ：层层 `.with(...)` 嵌套后的真实类型极其冗长，用 `impl Trait` 隐藏具体类型，只对外承诺「它是一个可跨线程安全共享的 `tracing` 订阅器」；
- **约束 `where Sink: for<'a> MakeWriter<'a> + Send + Sync + 'static`** ：`for<'a>` 叫高阶 Trait 约束（HRTB），在这里只需理解为「`sink` 可以在任意生命周期内按需提供写入句柄（比如 `std::io::stdout` 或 `std::io::sink`），且能安全跨线程使用」。

</details>

---

##`#[tracing::instrument]` 的防呆习惯与测试单次初始化

### 1. 默认 `skip(...)`，显式挑选 `fields(...)`
打开 `src/routes/subscriptions.rs`，`subscribe` 上方的宏显式写了 `skip(form, pool)`，再通过 `fields(...)` 单独挑选要记录的字段：

```rust
#[tracing::instrument(
    name = "Adding a new subscriber",
    skip(form, pool),
    fields(
        subscriber_email = %form.email,
        subscriber_name = %form.name
    )
)]
```

**这是一个非常关键的安全习惯** ：`#[tracing::instrument]` 默认会把函数的所有参数都格式化写进日志。如果养成「先全部 `skip`，再白名单挑字段」的习惯，就能与 Stage 03 的 `Secret<T>` 形成双重防线，防止密码、Token 或数据库连接串被无意落盘（其中 `%` 表示用 `Display` 格式化，`?` 表示用 `Debug` 格式化）。

### 2. 为什么集成测试里要用 `LazyLock` 初始化日志？
`set_global_default` 在整个进程生命周期内 **只能调用一次** ——如果直接放在 `spawn_app()` 里，第二个集成测试用例一启动就会立刻 `panic`。因此 `tests/api/helpers.rs` 使用标准库的 **`static TRACING: LazyLock<()>`** （直接类比 Go 的 `sync.Once`），在 `spawn_app()` 开头调用 `LazyLock::force(&TRACING)`，保证无论并发跑多少个测试，全局日志订阅器都只初始化一次。

---

## 本地验证与动手实践

```bash
# 1. 默认静默日志运行全部测试（输出清爽）
cargo test

# 2. 按需开启结构化 JSON 日志，观察单个请求的 Span 与 request_id
TEST_LOG=true cargo test subscribe_returns_a_200_for_valid_form_data -- --nocapture

# 3. 离线检查格式、Clippy 与 Rustdoc
cargo fmt --all -- --check
SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --open
```

### 思考题
1. **日志排查实战** ：运行上面的 `TEST_LOG=true` 测试命令，在输出的 JSON 行中找出 `request_id`、`elapsed_milliseconds` 以及两层嵌套 Span（`Adding a new subscriber` 与 `Saving new subscriber details in the database`），观察它们是如何通过同一个 `request_id` 串联起来的。
2. **全局唯一初始化** ：如果把 `tests/api/helpers.rs` 里的 `LazyLock` 去掉、改为每次 `spawn_app()` 直接调用 `init_subscriber`，同时跑 3 个集成测试会发生什么？

### 动手练习（建议在本地练习分支 `practice/stage-04` 完成）

#### 练习 1：用 `RUST_LOG` 与 `TEST_LOG` 精准过滤日志级别
1. 分别运行以下两条命令，体会不改代码、不重编二进制动态调高/调低日志粒度的效果：
   ```bash
   TEST_LOG=true RUST_LOG="error" cargo test subscribe_returns_a_200 -- --nocapture
   TEST_LOG=true RUST_LOG="sqlx=debug,zero2prod=info" cargo test subscribe_returns_a_200 -- --nocapture
   ```
2. 为 `src/routes/health_check.rs` 的 `health_check()` 加上 `#[tracing::instrument(name = "Health check")]`，再执行 `TEST_LOG=true cargo test health_check_works -- --nocapture`，确认 JSON 日志中出现了自定义 Span 名称。

#### 练习 2：验证敏感配置不会在日志中泄露
1. 在 `src/configuration.rs` 中为 `DatabaseSettings` 派生 `Debug`（`#[derive(serde::Deserialize, Clone, Debug)]`），观察编译是否直接通过（因为 `Secret<String>` 专门实现了脱敏版 `Debug`）；
2. 在 `src/configuration.rs` 的 `mod tests` 中新增单元测试 `database_settings_debug_redacts_password`，断言 `format!("{settings:?}")` 不包含原始密码明文，并跑通四件套验收。

<details>
<summary>参考骨架代码</summary>

```rust
#[test]
fn database_settings_debug_redacts_password() {
    use secrecy::Secret;

    let raw_secret = "super-secret-password-123";
    let settings = super::DatabaseSettings {
        username: "postgres".to_string(),
        password: Secret::new(raw_secret.to_string()),
        port: 5432,
        host: "127.0.0.1".to_string(),
        database_name: "newsletter".to_string(),
        require_ssl: false,
    };

    let debug_output = format!("{settings:?}");
    // 提示：断言 debug_output 不包含 raw_secret，且包含 "Secret"
    todo!("验证调试输出已自动脱敏密码明文")
}
```

</details>

<details>
<summary>延伸查阅：本阶段涉及的 Rust 语言项</summary>

涉及 `impl Trait` 返回类型、`where` 泛型约束、`Send`/`Sync` 线程安全标记、`std::sync::LazyLock` 以及过程宏属性时，可查阅《Programming Rust》（第 2 版）Ch.11 / Ch.19 / Ch.21，或 [microsoft/RustTraining](https://github.com/microsoft/RustTraining) 的 `rust-patterns-book` 与 `tracing` 官方文档。

</details>
