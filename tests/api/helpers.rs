//! 集成测试辅助模块。

use std::net::TcpListener;

/// 已启动的测试应用句柄。
pub struct TestApp {
    /// 测试服务的本地根地址，形如 `http://127.0.0.1:54321`。
    pub address: String,
}

/// 在操作系统分配的随机空闲端口上启动后台服务，供单个测试用例隔离调用。
pub async fn spawn_app() -> TestApp {
    // 绑定端口 0 让操作系统自动分配空闲端口，避免并行测试时端口冲突
    let listener = TcpListener::bind("127.0.0.1:0").expect("Failed to bind random port");
    // 必须在 listener 的所有权移交给 run 之前先读出实际分配的端口号
    let port = listener.local_addr().unwrap().port();
    let server = zero2prod::startup::run(listener).expect("Failed to bind address");

    // 在后台启动服务（测试结束时随运行时自动回收，类似 Go 测试中的 `go srv.Serve(ln)`）
    drop(tokio::spawn(server));

    TestApp {
        address: format!("http://127.0.0.1:{port}"),
    }
}
