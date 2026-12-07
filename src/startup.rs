//! HTTP 服务装配与启动模块。

use crate::routes::{health_check, subscribe};
use actix_web::dev::Server;
use actix_web::{web, App, HttpServer};
use sqlx::PgPool;
use std::net::TcpListener;

/// 使用外部传入的 [`TcpListener`] 与数据库连接池 [`PgPool`] 构建 HTTP [`Server`] 句柄。
pub fn run(listener: TcpListener, db_pool: PgPool) -> Result<Server, std::io::Error> {
    // 使用 `web::Data`（内部封装 Arc）把连接池变为可廉价克隆的共享句柄，供多个工作线程安全共用
    let db_pool = web::Data::new(db_pool);

    // `move` 让闭包获取外部 `db_pool` 的所有权，随后每个工作线程各自克隆一份句柄注入 App
    let server = HttpServer::new(move || {
        App::new()
            .route("/health_check", web::get().to(health_check))
            .route("/subscriptions", web::post().to(subscribe))
            .app_data(db_pool.clone())
    })
    .listen(listener)?
    .run();

    Ok(server)
}
