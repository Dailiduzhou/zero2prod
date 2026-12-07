//! 健康检查端点。

use actix_web::HttpResponse;

/// `GET /health_check` 存活探针：始终返回 `200 OK` 与空响应体。
pub async fn health_check() -> HttpResponse {
    HttpResponse::Ok().finish()
}
