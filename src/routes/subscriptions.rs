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
/// 当表单缺少必填字段时，actix-web 的 `web::Form` 提取器会在进入本函数前自动返回 `400 Bad Request`。
pub async fn subscribe(form: web::Form<FormData>, pool: web::Data<PgPool>) -> HttpResponse {
    // `sqlx::query!` 会在编译期校验 SQL 语法、表名与参数类型（类似把 SQL 错提前到编译期）
    match sqlx::query!(
        r#"
        INSERT INTO subscriptions (id, email, name, subscribed_at)
        VALUES ($1, $2, $3, $4)
        "#,
        Uuid::new_v4(),
        form.email,
        form.name,
        time::OffsetDateTime::now_utc()
    )
    // `web::Data` 内部通过 Arc 共享连接池，`get_ref()` 取出 `&PgPool` 供本次查询借用
    .execute(pool.get_ref())
    .await
    {
        Ok(_) => HttpResponse::Ok().finish(),
        Err(e) => {
            println!("Failed to execute query: {e}");
            HttpResponse::InternalServerError().finish()
        }
    }
}
