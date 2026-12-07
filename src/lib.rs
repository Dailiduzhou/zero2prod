//! `zero2prod` 邮件订阅服务核心库（Stage 06：HTTP 客户端、Wiremock 模拟测试与数据库事务）。
//!
//! 详见 `docs/stages/stage-06.md`。

pub mod configuration;
pub mod domain;
pub mod email_client;
pub mod routes;
pub mod startup;
pub mod telemetry;
