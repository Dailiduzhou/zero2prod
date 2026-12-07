//! HTTP 路由模块，按业务拆分并统一对外重导出。

mod health_check;

pub use health_check::*;
