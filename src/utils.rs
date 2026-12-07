//! 路由层通用 HTTP 响应与错误映射工具函数。

use actix_web::http::header::LOCATION;
use actix_web::HttpResponse;

/// 将内部错误包装为不透明的 `500 Internal Server Error`，同时保留底层根因供日志记录。
pub fn e500<T>(e: T) -> actix_web::Error
where
    T: std::fmt::Debug + std::fmt::Display + 'static,
{
    actix_web::error::ErrorInternalServerError(e)
}

/// 将请求参数校验错误映射为 `400 Bad Request`，向调用方返回可读错误原因。
pub fn e400<T>(e: T) -> actix_web::Error
where
    T: std::fmt::Debug + std::fmt::Display + 'static,
{
    actix_web::error::ErrorBadRequest(e)
}

/// 构造 `303 See Other` 重定向响应（常用于 POST 表单提交后的 PRG 跳转）。
pub fn see_other(location: &str) -> HttpResponse {
    HttpResponse::SeeOther()
        .insert_header((LOCATION, location))
        .finish()
}
