//! `zero2prod` 二进制启动入口，仅负责绑定监听地址并启动库中的 HTTP 服务。

use std::net::TcpListener;
use zero2prod::startup::run;

// `#[tokio::main]` 为异步 main 提供运行时支持；当前只需理解为“允许内部使用 .await 等待网络 I/O”
#[tokio::main]
async fn main() -> Result<(), std::io::Error> {
    let listener = TcpListener::bind("127.0.0.1:8000")?;
    run(listener)?.await
}
