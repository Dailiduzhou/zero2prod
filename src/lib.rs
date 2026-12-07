//! `zero2prod` 邮件订阅服务核心库（Stage 07：生产级错误处理体系与初版群发接口）。
//!
//! 详见 `docs/stages/stage-07.md`。

pub mod configuration;
pub mod domain;
pub mod email_client;
pub mod routes;
pub mod startup;
pub mod telemetry;
