//! 类型安全的 Session 封装模块。
//!
//! 用 [`TypedSession`] 封装底层 `actix_session::Session`，消除散落在各路由中的魔法字符串 Key。

use actix_session::{Session, SessionExt, SessionGetError, SessionInsertError};
use actix_web::dev::Payload;
use actix_web::{FromRequest, HttpRequest};
use std::future::{ready, Ready};
use uuid::Uuid;

/// 围绕 `actix_session::Session` 的强类型包装，集中管理 Session 字段名与读写类型。
pub struct TypedSession(Session);

impl TypedSession {
    const USER_ID_KEY: &'static str = "user_id";

    /// 登录成功后轮换 Session ID，防范会话固定攻击（Session Fixation）。
    pub fn renew(&self) {
        self.0.renew();
    }

    /// 将已认证的 `user_id` 写入当前会话。
    pub fn insert_user_id(&self, user_id: Uuid) -> Result<(), SessionInsertError> {
        self.0.insert(Self::USER_ID_KEY, user_id)
    }

    /// 从当前会话读取已登录用户的 `user_id`。
    pub fn get_user_id(&self) -> Result<Option<Uuid>, SessionGetError> {
        self.0.get(Self::USER_ID_KEY)
    }

    /// 注销登录并清除服务端 Redis 中对应的会话状态。
    pub fn log_out(self) {
        self.0.purge()
    }
}

// 实现 actix-web 的 FromRequest，使路由函数可直接将 `session: TypedSession` 作为参数注入
impl FromRequest for TypedSession {
    type Error = <Session as FromRequest>::Error;
    type Future = Ready<Result<TypedSession, Self::Error>>;

    fn from_request(req: &HttpRequest, _payload: &mut Payload) -> Self::Future {
        ready(Ok(TypedSession(req.get_session())))
    }
}
