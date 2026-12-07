//! 结构化日志与链路追踪（Telemetry）初始化模块。
//!
//! 基于 `tracing` 组合「日志级别过滤层 + JSON 上下文存储层 + Bunyan 格式化输出层」，
//! 并通过 `tracing-log` 接管第三方库发出的传统 `log` 日志。

use tracing::subscriber::set_global_default;
use tracing::Subscriber;
use tracing_bunyan_formatter::{BunyanFormattingLayer, JsonStorageLayer};
use tracing_log::LogTracer;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::{layer::SubscriberExt, EnvFilter, Registry};

/// 组合多个日志处理层，构建一个 `tracing` 订阅器（Subscriber）。
///
/// 返回 `impl Subscriber + Sync + Send` 隐藏底层极其复杂的泛型嵌套类型；
/// `sink` 参数化输出目标（生产环境传入 `std::io::stdout`，测试默认传入 `std::io::sink` 静默丢弃）。
pub fn get_subscriber<Sink>(
    name: String,
    env_filter: String,
    sink: Sink,
) -> impl Subscriber + Sync + Send
where
    // 允许日志框架在每次写入时按需借用 sink（例如 stdout 或 sink）且满足跨线程安全
    Sink: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    // 优先读取 RUST_LOG 环境变量，未设置时回退到传入的默认级别（如 "info"）
    let env_filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(env_filter));
    let formatting_layer = BunyanFormattingLayer::new(name, sink);

    Registry::default()
        .with(env_filter)
        .with(JsonStorageLayer)
        .with(formatting_layer)
}

/// 将订阅器注册为全局默认日志收集器（整个进程生命周期中只能调用一次）。
pub fn init_subscriber(subscriber: impl Subscriber + Sync + Send) {
    // 把 actix-web / sqlx 等依赖发出的传统 log 事件桥接到 tracing 管道中
    LogTracer::init().expect("Failed to set logger");
    set_global_default(subscriber).expect("Failed to set subscriber");
}
