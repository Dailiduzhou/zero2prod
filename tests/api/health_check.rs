//! `GET /health_check` 黑盒集成测试。

use crate::helpers::spawn_app;

#[tokio::test]
async fn health_check_works() {
    // Arrange：启动隔离的本地测试服务
    let app = spawn_app().await;
    let client = reqwest::Client::new();

    // Act：发起真实 HTTP 请求（黑盒测试不依赖内部路由实现）
    let response = client
        .get(format!("{}/health_check", app.address))
        .send()
        .await
        .expect("Failed to execute request.");

    // Assert：验证 2xx 状态码且响应体长度为 0（Some(0) 表示存在且为 0）
    assert!(response.status().is_success());
    assert_eq!(Some(0), response.content_length());
}
