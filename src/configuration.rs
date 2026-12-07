//! 应用分层配置读取模块。
//!
//! 按「`base.yaml` -> `{environment}.yaml` -> `APP_*` 环境变量」的优先级合并配置，
//! 遵循云原生 12-Factor 原则：容器镜像本身不含环境敏感信息，运行时通过环境变量注入覆盖。

use secrecy::{ExposeSecret, Secret};
use serde_aux::field_attributes::deserialize_number_from_string;
use sqlx::postgres::{PgConnectOptions, PgSslMode};

/// 应用顶层配置。
#[derive(serde::Deserialize, Clone)]
pub struct Settings {
    pub database: DatabaseSettings,
    pub application: ApplicationSettings,
}

/// HTTP 服务监听配置。
#[derive(serde::Deserialize, Clone)]
pub struct ApplicationSettings {
    // 环境变量读出来都是字符串，通过 serde-aux 兼容数字与字符串两种形式
    #[serde(deserialize_with = "deserialize_number_from_string")]
    pub port: u16,
    pub host: String,
}

/// PostgreSQL 数据库连接配置。
#[derive(serde::Deserialize, Clone)]
pub struct DatabaseSettings {
    pub username: String,
    // 使用 Secret 包装密码，避免 Debug 打印时意外把明文密码打到日志里
    pub password: Secret<String>,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    pub port: u16,
    pub host: String,
    pub database_name: String,
    pub require_ssl: bool,
}

impl DatabaseSettings {
    /// 构造不指定具体库名的连接参数（用于集成测试中连接实例并动态创建隔离库）。
    pub fn without_db(&self) -> PgConnectOptions {
        let ssl_mode = if self.require_ssl {
            PgSslMode::Require
        } else {
            PgSslMode::Prefer
        };
        PgConnectOptions::new()
            .host(&self.host)
            .username(&self.username)
            .password(self.password.expose_secret())
            .port(self.port)
            .ssl_mode(ssl_mode)
    }

    /// 构造指向目标业务数据库的连接参数。
    pub fn with_db(&self) -> PgConnectOptions {
        self.without_db().database(&self.database_name)
    }
}

/// 读取分层配置文件与 `APP_*` 环境变量，并反序列化为 [`Settings`]。
///
/// 环境变量使用 `APP_` 前缀和 `__` 层级分隔符，例如 `APP_APPLICATION__PORT=5001`
/// 会覆盖 `application.port`。
pub fn get_configuration() -> Result<Settings, config::ConfigError> {
    let base_path = std::env::current_dir().expect("Failed to determine the current directory");
    let configuration_directory = base_path.join("configuration");

    // 默认按 local 环境启动；容器生产环境通过 APP_ENVIRONMENT=production 切换
    let environment: Environment = std::env::var("APP_ENVIRONMENT")
        .unwrap_or_else(|_| "local".into())
        .try_into()
        .expect("Failed to parse APP_ENVIRONMENT.");
    let environment_filename = format!("{}.yaml", environment.as_str());

    let settings = config::Config::builder()
        .add_source(config::File::from(
            configuration_directory.join("base.yaml"),
        ))
        .add_source(config::File::from(
            configuration_directory.join(environment_filename),
        ))
        .add_source(
            config::Environment::with_prefix("APP")
                .prefix_separator("_")
                .separator("__"),
        )
        .build()?;

    settings.try_deserialize::<Settings>()
}

/// 应用支持的运行环境枚举。
#[derive(Debug, PartialEq, Eq)]
pub enum Environment {
    Local,
    Production,
}

impl Environment {
    /// 返回与 `configuration/{env}.yaml` 对应的环境名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            Environment::Local => "local",
            Environment::Production => "production",
        }
    }
}

impl TryFrom<String> for Environment {
    type Error = String;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        match s.to_lowercase().as_str() {
            "local" => Ok(Self::Local),
            "production" => Ok(Self::Production),
            other => Err(format!(
                "{other} is not a supported environment. Use either `local` or `production`."
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Environment, Settings};
    use config::{Config, File};

    fn load_settings_from_files(environment: &str) -> Result<Settings, config::ConfigError> {
        let configuration_directory =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("configuration");
        Config::builder()
            .add_source(File::from(configuration_directory.join("base.yaml")))
            .add_source(File::from(
                configuration_directory.join(format!("{environment}.yaml")),
            ))
            .build()?
            .try_deserialize()
    }

    #[test]
    fn parses_valid_environments_case_insensitively() {
        assert_eq!(
            Environment::try_from("local".to_string()),
            Ok(Environment::Local)
        );
        assert_eq!(
            Environment::try_from("PRODUCTION".to_string()),
            Ok(Environment::Production)
        );
    }

    #[test]
    fn rejects_unsupported_environment() {
        assert!(Environment::try_from("staging".to_string()).is_err());
    }

    #[test]
    fn local_configuration_loads_with_dev_defaults() {
        assert!(load_settings_from_files("local").is_ok());
    }

    #[test]
    fn production_configuration_fails_fast_without_injected_secrets() {
        let error = load_settings_from_files("production")
            .err()
            .expect("production config without secrets must fail fast");
        assert!(error.to_string().contains("missing field"), "{error}");
    }
}
