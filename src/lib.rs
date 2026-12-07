//! `zero2prod` 邮件订阅服务核心库（Stage 10 完整版）。
//!
//! 完整的 10 阶段木犀后端组 Rust 工程化学习路线收口形态，涵盖：
//! - [`configuration`]：云原生 12-Factor 分层配置与环境变量注入
//! - [`telemetry`]：基于 `tracing` 的结构化 JSON 日志、请求追踪与阻塞任务 Span 透传
//! - [`domain`]：基于 Newtype 的强类型领域值对象（Parse, don't validate）
//! - [`email_client`]：带连接池、超时控制与 Wiremock 测试覆盖的外部 HTTP 客户端
//! - [`authentication`]：Argon2id 密码安全（PHC + 防时序攻击）与 `/admin` 鉴权中间件
//! - [`session_state`]：基于 Redis 7 的类型安全会话包装（`TypedSession`）
//! - [`idempotency`]：基于数据库唯一键与响应快照的接口幂等状态机
//! - [`issue_delivery_worker`]：基于事务型发件箱与 `FOR UPDATE SKIP LOCKED` 的后台并发投递 Worker
//! - [`routes`] & [`startup`]：路由装配、双层错误处理体系与统一应用启动入口
//!
//! 全路线导航与自查索引详见 `docs/ROADMAP.md` 与 `docs/stages/stage-10.md`。

pub mod authentication;
pub mod configuration;
pub mod domain;
pub mod email_client;
pub mod idempotency;
pub mod issue_delivery_worker;
pub mod routes;
pub mod session_state;
pub mod startup;
pub mod telemetry;
pub mod utils;
