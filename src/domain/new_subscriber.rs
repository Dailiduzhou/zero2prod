//! 新订阅者聚合输入模型。

use crate::domain::{SubscriberEmail, SubscriberName};

/// 已经通过全部领域规则校验的新订阅者数据。
///
/// 字段不再是裸 `String`，因此任何接收 `NewSubscriber` 的函数都无需重复校验合法性。
pub struct NewSubscriber {
    pub email: SubscriberEmail,
    pub name: SubscriberName,
}
