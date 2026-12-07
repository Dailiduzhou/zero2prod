//! `zero2prod` 邮件订阅服务核心库（Stage 09：Redis Session、Flash 消息与鉴权中间件）。
//!
//! 在 Stage 08 密码安全底座之上，本阶段接入 Redis 7 会话存储、`TypedSession` 强类型包装、
//! HMAC 签名一次性 Flash 消息与 `from_fn(reject_anonymous_users)` 鉴权中间件，
//! 将后台管理演进为基于 Session 的完整管理面板。详见 `docs/stages/stage-09.md`。

pub mod authentication;
pub mod configuration;
pub mod domain;
pub mod email_client;
pub mod routes;
pub mod session_state;
pub mod startup;
pub mod telemetry;
pub mod utils;
