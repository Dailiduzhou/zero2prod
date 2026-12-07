//! 应用分层配置读取模块。
//!
//! 从 `configuration/` 目录加载 YAML 配置文件，统一反序列化为强类型结构体。

use sqlx::postgres::PgConnectOptions;

/// 应用顶层配置。
#[derive(serde::Deserialize, Clone)]
pub struct Settings {
    pub database: DatabaseSettings,
    pub application: ApplicationSettings,
}

/// HTTP 服务监听配置。
#[derive(serde::Deserialize, Clone)]
pub struct ApplicationSettings {
    pub port: u16,
    pub host: String,
}

/// PostgreSQL 数据库连接配置。
#[derive(serde::Deserialize, Clone)]
pub struct DatabaseSettings {
    pub username: String,
    pub password: String,
    pub port: u16,
    pub host: String,
    pub database_name: String,
}

impl DatabaseSettings {
    /// 构造不指定具体库名的连接参数（用于集成测试中连接实例并动态创建隔离库）。
    pub fn without_db(&self) -> PgConnectOptions {
        PgConnectOptions::new()
            .host(&self.host)
            .username(&self.username)
            .password(&self.password)
            .port(self.port)
    }

    /// 构造指向目标业务数据库的连接参数。
    pub fn with_db(&self) -> PgConnectOptions {
        self.without_db().database(&self.database_name)
    }
}

/// 读取 `configuration/base.yaml` 与 `configuration/local.yaml` 并反序列化为 [`Settings`]。
pub fn get_configuration() -> Result<Settings, config::ConfigError> {
    let base_path = std::env::current_dir().expect("Failed to determine the current directory");
    let configuration_directory = base_path.join("configuration");

    let settings = config::Config::builder()
        .add_source(config::File::from(
            configuration_directory.join("base.yaml"),
        ))
        .add_source(config::File::from(
            configuration_directory.join("local.yaml"),
        ))
        .build()?;

    settings.try_deserialize::<Settings>()
}
