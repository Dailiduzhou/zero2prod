//! 领域模型（Domain）模块。
//!
//! 采用「Parse, don't validate（解析而非校验）」思路，把合法性不变量编码到强类型值对象中，
//! 让非法订阅数据在进入核心业务与数据库层之前就被类型系统拦截。

mod new_subscriber;
mod subscriber_email;
mod subscriber_name;

pub use new_subscriber::NewSubscriber;
pub use subscriber_email::SubscriberEmail;
pub use subscriber_name::SubscriberName;
