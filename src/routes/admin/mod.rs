//! 管理员受保护路由组（`/admin/*`，由鉴权中间件统一拦截未登录请求）。

mod dashboard;
mod logout;
mod newsletter;
mod password;

pub use dashboard::admin_dashboard;
pub use logout::log_out;
pub use newsletter::*;
pub use password::*;
