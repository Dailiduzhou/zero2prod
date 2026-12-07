//! `zero2prod` 邮件订阅服务核心库（Stage 08：密码安全与 HTTP Basic Auth）。
//!
//! 本阶段引入 `users` 表、Argon2id（PHC 格式）防时序攻击校验、
//! `spawn_blocking_with_tracing` 异步阻塞隔离与基于请求头的 HTTP Basic Auth。
//! 详见 `docs/stages/stage-08.md`。

pub mod authentication;
pub mod configuration;
pub mod domain;
pub mod email_client;
pub mod routes;
pub mod startup;
pub mod telemetry;
