//! 订阅确认端点实现（`GET /subscriptions/confirm?subscription_token=...`）。

use actix_web::{web, HttpResponse};
use sqlx::PgPool;
use uuid::Uuid;

/// 订阅确认 URL 查询参数。
#[derive(serde::Deserialize)]
pub struct Parameters {
    subscription_token: String,
}

/// `GET /subscriptions/confirm`：根据 URL 中的确认 Token 将订阅状态更新为 `confirmed`。
#[tracing::instrument(name = "Confirm a pending subscriber", skip(parameters, pool))]
pub async fn confirm(parameters: web::Query<Parameters>, pool: web::Data<PgPool>) -> HttpResponse {
    let Ok(id) = get_subscriber_id_from_token(&pool, &parameters.subscription_token).await else {
        return HttpResponse::InternalServerError().finish();
    };
    match id {
        None => HttpResponse::Unauthorized().finish(),
        Some(subscriber_id) => {
            if confirm_subscriber(&pool, subscriber_id).await.is_err() {
                return HttpResponse::InternalServerError().finish();
            }
            HttpResponse::Ok().finish()
        }
    }
}

/// 将指定订阅者状态更新为已确认（`confirmed`）。
#[tracing::instrument(name = "Mark subscriber as confirmed", skip(subscriber_id, pool))]
pub async fn confirm_subscriber(pool: &PgPool, subscriber_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"UPDATE subscriptions SET status = 'confirmed' WHERE id = $1"#,
        subscriber_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// 根据确认 Token 反查对应的 `subscriber_id`。
#[tracing::instrument(name = "Get subscriber_id from token", skip(subscription_token, pool))]
pub async fn get_subscriber_id_from_token(
    pool: &PgPool,
    subscription_token: &str,
) -> Result<Option<Uuid>, sqlx::Error> {
    let result = sqlx::query!(
        r#"SELECT subscriber_id FROM subscription_tokens WHERE subscription_token = $1"#,
        subscription_token,
    )
    .fetch_optional(pool)
    .await?;
    Ok(result.map(|r| r.subscriber_id))
}
