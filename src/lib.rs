//! `zero2prod` 邮件订阅服务核心库（Stage 01：最小 Web 骨架）。
//!
//! 将核心装配逻辑作为库暴露，供 `src/main.rs` 启动和 `tests/` 黑盒集成测试复用。
//! 详见 `docs/stages/stage-01.md`。

pub mod routes;
pub mod startup;
