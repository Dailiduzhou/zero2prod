//! 邮件订阅端点实现。

use actix_web::{web, HttpResponse};
use sqlx::PgPool;
use uuid::Uuid;

/// `POST /subscriptions` 表单请求体（`application/x-www-form-urlencoded`）。
#[derive(serde::Deserialize)]
pub struct FormData {
    email: String,
    name: String,
}

/// `POST /subscriptions` 订阅端点：解析表单并将新订阅者写入 PostgreSQL。
///
/// 通过 `#[tracing::instrument]` 为每次调用创建独立 Span，并自动关联外层 `TracingLogger` 的 `request_id`。
// skip(form, pool) 避免把整个参数对象直接打印进日志，改为显式挑选需要记录的业务字段
#[tracing::instrument(
    name = "Adding a new subscriber",
    skip(form, pool),
    fields(
        subscriber_email = %form.email,
        subscriber_name = %form.name
    )
)]
pub async fn subscribe(form: web::Form<FormData>, pool: web::Data<PgPool>) -> HttpResponse {
    match insert_subscriber(&pool, &form).await {
        Ok(_) => HttpResponse::Ok().finish(),
        Err(_) => HttpResponse::InternalServerError().finish(),
    }
}

/// 执行插入订阅者 SQL，单独包裹为一个数据库子 Span 以精确观测 SQL 耗时与错误。
#[tracing::instrument(
    name = "Saving new subscriber details in the database",
    skip(form, pool)
)]
pub async fn insert_subscriber(pool: &PgPool, form: &FormData) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO subscriptions (id, email, name, subscribed_at)
        VALUES ($1, $2, $3, $4)
        "#,
        Uuid::new_v4(),
        form.email,
        form.name,
        time::OffsetDateTime::now_utc()
    )
    .execute(pool)
    .await
    .map_err(|e| {
        tracing::error!("Failed to execute query: {:?}", e);
        e
    })?;
    Ok(())
}
