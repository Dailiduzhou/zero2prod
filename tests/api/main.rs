//! 黑盒集成测试入口。
//!
//! 将集成测试聚合到 `tests/api/` 子目录中，让 Cargo 只编译链接单个测试二进制，加快测试编译速度。

mod health_check;
mod helpers;
mod subscriptions;
