use std::collections::HashMap;
use std::env;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::str::FromStr;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    pub storage: StorageConfig,
    pub parser: ServiceConfig,
    pub llm: LlmConfig,
    pub processing: ProcessingConfig,
    pub log_filter: String,
}

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub bind: SocketAddr,
}

#[derive(Debug, Clone)]
pub struct DatabaseConfig {
    pub url: String,
    pub max_connections: u32,
}

#[derive(Debug, Clone)]
pub struct StorageConfig {
    pub data_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct ServiceConfig {
    pub base_url: String,
    pub timeout_seconds: u64,
}

#[derive(Debug, Clone)]
pub struct LlmConfig {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub timeout_seconds: u64,
}

#[derive(Debug, Clone)]
pub struct ProcessingConfig {
    pub document_concurrency: usize,
    pub preprocessing_concurrency: usize,
    pub generation_concurrency: usize,
}

impl AppConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_env_vars(env::vars())
    }

    pub fn from_env_vars<I, K, V>(vars: I) -> Result<Self, ConfigError>
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let vars = vars
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()))
            .collect::<HashMap<_, _>>();
        let defaults = Self::default();

        Ok(Self {
            server: ServerConfig {
                bind: parse_env(&vars, "SERVER_BIND_ADDRESS", defaults.server.bind)?,
            },
            database: DatabaseConfig {
                url: string_env(&vars, "DATABASE_URL", defaults.database.url),
                max_connections: positive_env(
                    &vars,
                    "DATABASE_MAX_CONNECTIONS",
                    defaults.database.max_connections,
                )?,
            },
            storage: StorageConfig {
                data_dir: PathBuf::from(string_env(
                    &vars,
                    "STORAGE_DATA_DIR",
                    defaults.storage.data_dir.to_string_lossy().into_owned(),
                )),
            },
            parser: ServiceConfig {
                base_url: string_env(&vars, "MARKER_BASE_URL", defaults.parser.base_url),
                timeout_seconds: parse_env(
                    &vars,
                    "MARKER_REQUEST_TIMEOUT_SECONDS",
                    defaults.parser.timeout_seconds,
                )?,
            },
            llm: LlmConfig {
                base_url: string_env(&vars, "OLLAMA_BASE_URL", defaults.llm.base_url),
                api_key: string_env(&vars, "OLLAMA_API_KEY", defaults.llm.api_key),
                model: string_env(&vars, "OLLAMA_MODEL", defaults.llm.model),
                timeout_seconds: parse_env(
                    &vars,
                    "OLLAMA_REQUEST_TIMEOUT_SECONDS",
                    defaults.llm.timeout_seconds,
                )?,
            },
            processing: ProcessingConfig {
                document_concurrency: positive_env(
                    &vars,
                    "PROCESSING_DOCUMENT_CONCURRENCY",
                    defaults.processing.document_concurrency,
                )?,
                preprocessing_concurrency: positive_env(
                    &vars,
                    "PROCESSING_PREPROCESS_CONCURRENCY",
                    defaults.processing.preprocessing_concurrency,
                )?,
                generation_concurrency: positive_env(
                    &vars,
                    "PROCESSING_GENERATION_CONCURRENCY",
                    defaults.processing.generation_concurrency,
                )?,
            },
            log_filter: string_env(&vars, "LOGGING_FILTER", defaults.log_filter),
        })
    }

    pub fn log_startup_summary(&self) {
        tracing::info!(
            database_max_connections = self.database.max_connections,
            data_dir = %self.storage.data_dir.display(),
            parser_base_url = %self.parser.base_url,
            parser_timeout_seconds = self.parser.timeout_seconds,
            llm_base_url = %self.llm.base_url,
            llm_model = %self.llm.model,
            llm_api_key_configured = self.llm.has_api_key(),
            llm_timeout_seconds = self.llm.timeout_seconds,
            processing_document_concurrency = self.processing.document_concurrency,
            processing_preprocessing_concurrency = self.processing.preprocessing_concurrency,
            processing_generation_concurrency = self.processing.generation_concurrency,
            "loaded quizbank configuration"
        );
    }
}

fn string_env(vars: &HashMap<String, String>, key: &'static str, default: String) -> String {
    vars.get(key)
        .filter(|value| !value.trim().is_empty())
        .cloned()
        .unwrap_or(default)
}

fn parse_env<T>(
    vars: &HashMap<String, String>,
    key: &'static str,
    default: T,
) -> Result<T, ConfigError>
where
    T: FromStr,
{
    vars.get(key)
        .filter(|value| !value.trim().is_empty())
        .map(|value| {
            value
                .parse::<T>()
                .map_err(|_| ConfigError::InvalidEnvValue {
                    key,
                    value: value.clone(),
                })
        })
        .unwrap_or(Ok(default))
}

fn positive_env<T>(
    vars: &HashMap<String, String>,
    key: &'static str,
    default: T,
) -> Result<T, ConfigError>
where
    T: FromStr + From<u8> + PartialEq,
{
    let value = parse_env(vars, key, default)?;
    if value == T::from(0) {
        return Err(ConfigError::InvalidEnvValue {
            key,
            value: "0".to_owned(),
        });
    }

    Ok(value)
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("invalid environment value for {key}: {value}")]
    InvalidEnvValue { key: &'static str, value: String },
}

impl LlmConfig {
    fn has_api_key(&self) -> bool {
        !self.api_key.is_empty()
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            server: ServerConfig {
                bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 8080),
            },
            database: DatabaseConfig {
                url: "postgres://quizbank:quizbank@postgres:5432/quizbank".to_owned(),
                max_connections: 10,
            },
            storage: StorageConfig {
                data_dir: PathBuf::from("/app/data"),
            },
            parser: ServiceConfig {
                base_url: "http://marker:8000".to_owned(),
                timeout_seconds: 600,
            },
            llm: LlmConfig {
                base_url: "http://ollama:11434/v1".to_owned(),
                api_key: "ollama".to_owned(),
                model: "qwen3:8b".to_owned(),
                timeout_seconds: 300,
            },
            processing: ProcessingConfig {
                document_concurrency: 10,
                preprocessing_concurrency: 2,
                generation_concurrency: 1,
            },
            log_filter: "quizbank=info,tower_http=info".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_matches_design_defaults() {
        let config = AppConfig::default();

        assert_eq!(config.server.bind.port(), 8080);
        assert_eq!(config.database.max_connections, 10);
        assert_eq!(config.parser.base_url, "http://marker:8000");
        assert_eq!(config.processing.document_concurrency, 10);
        assert_eq!(config.processing.preprocessing_concurrency, 2);
        assert_eq!(config.processing.generation_concurrency, 1);
        assert_eq!(config.llm.model, "qwen3:8b");
    }

    #[test]
    fn env_vars_override_defaults() {
        let config = AppConfig::from_env_vars([
            ("SERVER_BIND_ADDRESS", "127.0.0.1:18080"),
            ("DATABASE_URL", "postgres://local/test"),
            ("STORAGE_DATA_DIR", "C:/quizbank-data"),
            ("MARKER_BASE_URL", "http://localhost:18000"),
            ("MARKER_REQUEST_TIMEOUT_SECONDS", "42"),
            ("OLLAMA_BASE_URL", "http://localhost:11434/v1"),
            ("OLLAMA_API_KEY", "local-key"),
            ("OLLAMA_MODEL", "qwen3:4b"),
            ("OLLAMA_REQUEST_TIMEOUT_SECONDS", "43"),
            ("DATABASE_MAX_CONNECTIONS", "7"),
            ("PROCESSING_DOCUMENT_CONCURRENCY", "3"),
            ("PROCESSING_PREPROCESS_CONCURRENCY", "2"),
            ("PROCESSING_GENERATION_CONCURRENCY", "1"),
            ("LOGGING_FILTER", "quizbank=debug"),
        ])
        .expect("env config should parse");

        assert_eq!(config.server.bind.to_string(), "127.0.0.1:18080");
        assert_eq!(config.database.url, "postgres://local/test");
        assert_eq!(config.storage.data_dir, PathBuf::from("C:/quizbank-data"));
        assert_eq!(config.parser.base_url, "http://localhost:18000");
        assert_eq!(config.parser.timeout_seconds, 42);
        assert_eq!(config.llm.base_url, "http://localhost:11434/v1");
        assert_eq!(config.llm.api_key, "local-key");
        assert_eq!(config.llm.model, "qwen3:4b");
        assert_eq!(config.llm.timeout_seconds, 43);
        assert_eq!(config.database.max_connections, 7);
        assert_eq!(config.processing.document_concurrency, 3);
        assert_eq!(config.processing.preprocessing_concurrency, 2);
        assert_eq!(config.processing.generation_concurrency, 1);
        assert_eq!(config.log_filter, "quizbank=debug");
    }

    #[test]
    fn zero_concurrency_values_are_rejected() {
        for key in [
            "DATABASE_MAX_CONNECTIONS",
            "PROCESSING_DOCUMENT_CONCURRENCY",
            "PROCESSING_PREPROCESS_CONCURRENCY",
            "PROCESSING_GENERATION_CONCURRENCY",
        ] {
            let error = AppConfig::from_env_vars([(key, "0")])
                .expect_err("zero concurrency must be rejected");

            assert!(matches!(
                error,
                ConfigError::InvalidEnvValue { key: error_key, .. } if error_key == key
            ));
        }
    }

    #[test]
    fn database_connection_count_above_u32_range_is_rejected() {
        let error = AppConfig::from_env_vars([("DATABASE_MAX_CONNECTIONS", "4294967296")])
            .expect_err("connection count above u32 range must be rejected");

        assert!(matches!(
            error,
            ConfigError::InvalidEnvValue {
                key: "DATABASE_MAX_CONNECTIONS",
                ..
            }
        ));
    }

    #[test]
    fn invalid_env_vars_return_error() {
        let error = AppConfig::from_env_vars([("SERVER_BIND_ADDRESS", "not-a-socket")])
            .expect_err("invalid bind should fail");

        assert!(matches!(
            error,
            ConfigError::InvalidEnvValue {
                key: "SERVER_BIND_ADDRESS",
                ..
            }
        ));
    }
}
