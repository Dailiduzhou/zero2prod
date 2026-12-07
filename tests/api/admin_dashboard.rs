//! 管理员后台访问控制与退出登录集成测试。

use crate::helpers::{assert_is_redirect_to, spawn_app};

#[tokio::test]
async fn you_must_be_logged_in_to_access_the_admin_dashboard() {
    let app = spawn_app().await;

    let response = app.get_admin_dashboard().await;

    assert_is_redirect_to(&response, "/login");
}

#[tokio::test]
async fn logout_clears_session_state() {
    let app = spawn_app().await;

    // 1. 登录成功并进入后台
    app.test_user.login(&app).await;
    let html_page = app.get_admin_dashboard_html().await;
    assert!(html_page.contains(&format!("Welcome {}", app.test_user.username)));

    // 2. 退出登录并展示退出提示
    let response = app.post_logout().await;
    assert_is_redirect_to(&response, "/login");

    let html_page = app.get_login_html().await;
    assert!(html_page.contains(r#"<p><i>You have successfully logged out.</i></p>"#));

    // 3. 再次访问后台必须被鉴权中间件拦截回 `/login`
    let response = app.get_admin_dashboard().await;
    assert_is_redirect_to(&response, "/login");
}
