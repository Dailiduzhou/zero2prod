//! HTTP 服务装配与启动模块。

use crate::routes::health_check;
use actix_web::dev::Server;
use actix_web::{web, App, HttpServer};
use std::net::TcpListener;

/// 使用外部传入的 [`TcpListener`] 构建并返回 HTTP [`Server`] 句柄（不阻塞当前调用方）。
///
/// 通过注入监听器，使生产入口（固定端口）与集成测试（随机端口）共用同一套服务装配逻辑。
pub fn run(listener: TcpListener) -> Result<Server, std::io::Error> {
    // actix-web 会为每个工作线程调用一次该闭包，构建各自独立的 App 实例
    let server = HttpServer::new(|| App::new().route("/health_check", web::get().to(health_check)))
        // `?` 用于错误传播：失败时直接提前返回 Err（类似 Go 的 `if err != nil`）
        .listen(listener)?
        .run();

    Ok(server)
}
