//! 认证与鉴权模块：密码安全哈希校验与匿名用户拦截中间件。

mod middleware;
mod password;

pub use middleware::{reject_anonymous_users, UserId};
pub use password::{change_password, validate_credentials, AuthError, Credentials};
