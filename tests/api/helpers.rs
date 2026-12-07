//! 集成测试辅助模块。

use sqlx::{Connection, Executor, PgConnection, PgPool};
use std::net::TcpListener;
use std::sync::LazyLock;
use uuid::Uuid;
use zero2prod::configuration::{get_configuration, DatabaseSettings};
use zero2prod::telemetry::{get_subscriber, init_subscriber};

// 使用标准库 LazyLock 保证全局日志只初始化一次（类似 Go 的 sync.Once）。
// 默认输出到 std::io::sink 保持测试输出干净；排查问题时设置 TEST_LOG=true 即可打印到终端。
static TRACING: LazyLock<()> = LazyLock::new(|| {
    let default_filter_level = "info".to_string();
    let subscriber_name = "test".to_string();
    if std::env::var("TEST_LOG").is_ok() {
        let subscriber = get_subscriber(subscriber_name, default_filter_level, std::io::stdout);
        init_subscriber(subscriber);
    } else {
        let subscriber = get_subscriber(subscriber_name, default_filter_level, std::io::sink);
        init_subscriber(subscriber);
    }
});

/// 已启动的测试应用句柄，同时持有独立隔离的数据库连接池以便测试直接校验落库结果。
pub struct TestApp {
    /// 测试服务的本地根地址，形如 `http://127.0.0.1:54321`。
    pub address: String,
    /// 指向本次测试专属临时数据库的连接池。
    pub db_pool: PgPool,
}

/// 在随机空闲端口与独立临时数据库上拉起后台服务，保证并发测试用例彼此零污染。
pub async fn spawn_app() -> TestApp {
    // 首次调用时触发 TRACING 初始化，后续测试直接跳过
    LazyLock::force(&TRACING);

    let listener = TcpListener::bind("127.0.0.1:0").expect("Failed to bind random port");
    let port = listener.local_addr().unwrap().port();
    let address = format!("http://127.0.0.1:{port}");

    let mut configuration = get_configuration().expect("Failed to read configuration.");
    configuration.database.database_name = Uuid::new_v4().to_string();
    let connection_pool = configure_database(&configuration.database).await;

    let server =
        zero2prod::startup::run(listener, connection_pool.clone()).expect("Failed to bind address");
    drop(tokio::spawn(server));

    TestApp {
        address,
        db_pool: connection_pool,
    }
}

/// 创建本次测试专属数据库，并自动执行 `migrations/` 下的全部 SQL 迁移脚本。
async fn configure_database(config: &DatabaseSettings) -> PgPool {
    let mut connection = PgConnection::connect_with(&config.without_db())
        .await
        .expect("Failed to connect to Postgres.");
    connection
        .execute(format!(r#"CREATE DATABASE "{}";"#, config.database_name).as_str())
        .await
        .expect("Failed to create database.");

    let connection_pool = PgPool::connect_with(config.with_db())
        .await
        .expect("Failed to connect to Postgres.");
    sqlx::migrate!("./migrations")
        .run(&connection_pool)
        .await
        .expect("Failed to migrate the database.");

    connection_pool
}
