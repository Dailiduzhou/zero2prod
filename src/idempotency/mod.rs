//! 请求幂等性模块：通过幂等键校验与数据库响应快照表，确保重复/并发提交只生效一次。

mod key;
mod persistence;

pub use key::IdempotencyKey;
pub use persistence::{get_saved_response, save_response, try_processing, NextAction};
