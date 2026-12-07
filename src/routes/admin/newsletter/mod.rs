//! 管理员期刊发布表单与提交路由。

mod get;
mod post;

pub use get::publish_newsletter_form;
pub use post::publish_newsletter;
