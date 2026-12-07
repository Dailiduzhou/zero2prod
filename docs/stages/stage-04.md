# Stage 04：结构化日志、请求追踪与测试日志控制

> **所属分支**：`stage-04-telemetry-and-logging`  
> **对应学习内容**：分级日志（Logger）、日志中间件与可观测性三支柱（建议在学完 Go `zap` 日志分级、日志 Middleware 与 Prometheus 埋点概念后阅读）  
> **对比上一阶段变动**：`git diff stage-03-docker-and-offline-build..stage-04-telemetry-and-logging`

---

## 1. 当前阶段现状与新增实现

在 Stage 02 中我们曾用 `println!` 临时打印数据库报错，但在真实并发服务里，纯文本 `println!` 根本分不清哪条日志属于哪个用户请求，也无法被日志平台检索聚合。本阶段全面升级为基于 **`tracing`** 的结构化可观测体系：

- **结构化 JSON 日志管道**：新增 `src/telemetry.rs`，组合环境级别过滤（`RUST_LOG`）与 Bunyan JSON 格式化输出，并桥接第三方库发出的传统 `log` 日志。
- **全链路请求追踪中间件**：接入 `TracingLogger` 中间件，自动为每个 HTTP 请求生成唯一 `request_id`，并记录请求方法、路由、响应码与耗时。
- **函数级耗时观测与字段筛选**：在 `subscribe` 与 `insert_subscriber` 上使用 `#[tracing::instrument]` 划分嵌套 Span，并用 `skip(...)` 精准控制输出字段，避免无意泄露敏感数据。
- **按需开关的测试日志**：集成测试通过标准库 `LazyLock` 只初始化一次日志；默认输出到 `std::io::sink` 保持终端清爽，排错时加上 `TEST_LOG=true` 即可实时查看完整 JSON 日志。

### 本阶段新增 / 核心修改文件

| 文件 | 变更类型 | 职责 |
| :--- | :---: | :--- |
| [src/telemetry.rs](../../src/telemetry.rs) | 新增 | `get_subscriber`（支持注入输出目标 `sink`）与 `init_subscriber` |
| [src/main.rs](../../src/main.rs) | 修改 | 启动时初始化全局结构化日志，输出到 `stdout` |
| [src/startup.rs](../../src/startup.rs) | 修改 | 注册 `TracingLogger::default()` 请求追踪中间件 |
| [src/routes/subscriptions.rs](../../src/routes/subscriptions.rs) | 修改 | 拆分 `insert_subscriber`，接入 `#[tracing::instrument]` 与 `tracing::error!` |
| [tests/api/helpers.rs](../../tests/api/helpers.rs) | 修改 | 使用 `std::sync::LazyLock` + `TEST_LOG` 环境变量控制测试日志 |

---

## 2. 核心工程、测试与文档设计

### ① 为什么后端服务需要 `Span`（区间）而不只是 `Log`（点）？
- Go 的 `zap` 日志通常记录某个时间点发生了什么（Event），若想串联同一次请求里的多条日志，需要自己在 Gin Middleware 里生成 `request_id` 塞进 `context.Context` 再一路透传。
- Rust 的 `tracing` 原生引入 **Span（有开始和结束的时间区间）**：`TracingLogger` 负责最外层请求 Span，`subscribe` 与 `insert_subscriber` 自动挂成它的子 Span——不仅自动继承 `request_id`，还天然统计每一层的执行耗时（毫秒级）。

### ② 可测的依赖抽象：`sink` 参数化
- 注意 `get_subscriber` 没有把 `std::io::stdout` 写死在里面，而是作为参数 `sink` 注入：
  - 生产入口传 `std::io::stdout`（符合容器日志采集规范）；
  - 集成测试默认传 `std::io::sink`（黑洞，不刷屏），需要调试单条失败用例时再通过 `TEST_LOG=true` 切到 `stdout`。

### ③ 敏感信息防泄露 & 与可观测性三支柱（Logs / Metrics / Traces）的关系
- `#[tracing::instrument]` 默认会把函数的所有参数都打印出来。养成一上来就写 `skip(...)`、只显式挑出允许落日志字段（`fields(...)`）的习惯，能有效避免密码、Token、连接串意外落盘（与 Stage 03 的 `Secret<T>` 形成双重防线）。
- **与社团 Prometheus 学习的衔接**：现代后端可观测性包含三大支柱——**Logs**（离散结构化日志，如 `zap` / `tracing` Event）、**Traces**（跨函数/跨服务的调用耗时链路，如 `tracing` Span + `request_id`）和 **Metrics**（聚合统计指标，如 Prometheus 统计 QPS、P99 延迟、错误率）。本阶段通过 `tracing` 一套抽象同时覆盖了 Logs 与单机 Traces，将来只需再挂接一个 `tracing` / `metrics` Exporter 即可对接 Prometheus 与 Grafana。

---

## 3. 阅读无障碍：本阶段关键 Rust 语言项

| 出现的写法 | 读代码时怎么理解（够用版） | 自行深入查阅 |
| :--- | :--- | :--- |
| `-> impl Subscriber + Sync + Send` | `impl Trait` 返回类型：只对外承诺「返回值实现了 `Subscriber` 且可跨线程安全共享（`Send + Sync`）」，隐藏底层冗长的泛型组合类型 | 《Programming Rust》Ch.11, Ch.19<br>`microsoft/RustTraining` (`rust-patterns-book`) |
| `where Sink: for<'a> MakeWriter<'a> + ...` | `where` 用来把较长的泛型约束挪到签名下方提高可读性；此处只需理解为「`sink` 是每次写日志都能借用且线程安全的输出目标」（无需深究 `for<'a>` 形式推导） | 《Programming Rust》Ch.11<br>`microsoft/RustTraining` (`rust-patterns-book`) |
| `#[tracing::instrument(name = "...", skip(...), fields(...))]` | 过程宏：编译期自动在函数入口/出口包裹一个 `tracing` Span，`%` 表示用 `Display` 格式化、`?` 表示用 `Debug` 格式化 | 《Programming Rust》Ch.21<br>`tracing` 官方文档 |
| `static TRACING: LazyLock<()>` | 标准库懒加载全局变量，首次访问时只初始化一次且线程安全（直接类比 Go 的 `sync.Once`） | 《Programming Rust》Ch.19<br>Rust 标准库 `std::sync::LazyLock` |

---

## 4. 本地验证与小练习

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
1. **日志排查实战**：运行上面的 `TEST_LOG=true cargo test subscribe_returns_a_200_for_valid_form_data -- --nocapture`，在输出的 JSON 行中找出 `request_id`、`elapsed_milliseconds` 以及两层嵌套 Span（`Adding a new subscriber` 与 `Saving new subscriber details in the database`），看看它们是怎么通过同一个 `request_id` 关联起来的。
2. **为什么测试里需要 `LazyLock`？**：如果把 `init_subscriber` 直接放在 `spawn_app()` 里、不加 `LazyLock` 保护，同时运行 3 个集成测试会发生什么？（提示：阅读 `init_subscriber` 的文档注释与 `set_global_default` 行为。）

---

### 动手练习（建议在本地练习分支 `practice/stage-04` 完成）

#### 练习 1：用 `RUST_LOG` 与 `TEST_LOG` 精准过滤日志级别（可观测性实战）

- **任务目标**：体会生产排障时如何在**不改一行代码、不重新编译**的前提下，按模块动态调高/调低日志级别。
- **操作要求**：
  1. 分别运行以下两条命令，对比输出行数的变化：
     ```bash
     TEST_LOG=true RUST_LOG="error" cargo test subscribe_returns_a_200 -- --nocapture
     TEST_LOG=true RUST_LOG="sqlx=debug,zero2prod=info" cargo test subscribe_returns_a_200 -- --nocapture
     ```
  2. 为 `src/routes/health_check.rs` 的 `health_check()` 加上 `#[tracing::instrument(name = "Health check")]`，再执行 `TEST_LOG=true cargo test health_check_works -- --nocapture`，确认 JSON 日志中出现了自定义 Span 名称。

#### 练习 2：验证敏感配置不会在日志中泄露（安全与单元测试意识）

- **任务目标**：验证我们在 Stage 03 用 `secrecy::Secret<String>` 包装的数据库密码，即使被误用 `format!("{:?}", ...)` 或 `tracing::info!("{:?}", ...)` 打印，也不会输出明文密码。
- **需改动文件清单**：
  1. **修改** [src/configuration.rs](../../src/configuration.rs)：先给 `DatabaseSettings` 派生 `Debug`（`#[derive(serde::Deserialize, Clone, Debug)]`），观察编译是否直接通过（因为 `Secret<String>` 专门实现了脱敏版 `Debug`！）。
  2. **修改** [src/configuration.rs](../../src/configuration.rs) 中的 `mod tests`：新增单元测试 `database_settings_debug_redacts_password`，断言 `format!("{:?}", settings)` **不包含**原始密码明文。
- **参考骨架代码**（追加到 `src/configuration.rs` 的 `mod tests` 中）：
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

- **验收标准**：
  ```bash
  cargo fmt --all -- --check
  SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings
  cargo test
  SQLX_OFFLINE=true RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
  ```
