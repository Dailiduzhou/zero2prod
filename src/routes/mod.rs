//! HTTP 路由模块，按业务拆分并统一对外重导出。

mod health_check;
mod newsletters;
mod subscriptions;
mod subscriptions_confirm;

pub use health_check::*;
pub use newsletters::*;
pub use subscriptions::*;
pub use subscriptions_confirm::*;
