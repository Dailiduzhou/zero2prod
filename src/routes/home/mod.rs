//! 站点首页路由。

use actix_web::{http::header::ContentType, HttpResponse};

/// `GET /` 首页：返回编译期静态嵌入的 HTML 页面。
pub async fn home() -> HttpResponse {
    HttpResponse::Ok()
        .content_type(ContentType::html())
        .body(include_str!("home.html"))
}
