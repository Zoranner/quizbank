use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    pub storage: StorageConfig,
    pub parser: ServiceConfig,
    pub llm: LlmConfig,
    pub worker: WorkerConfig,
    pub limits: LimitsConfig,
    pub log_filter: String,
}

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub bind: SocketAddr,
}

#[derive(Debug, Clone)]
pub struct DatabaseConfig {
    pub url: String,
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
pub struct WorkerConfig {
    pub max_concurrent_documents: usize,
}

#[derive(Debug, Clone)]
pub struct LimitsConfig {
    pub parse_concurrency: usize,
    pub llm_concurrency: usize,
}

impl AppConfig {
    pub fn from_env() -> Self {
        Self::default()
    }

    pub fn log_startup_summary(&self) {
        tracing::info!(
            database_url = %self.database.url,
            data_dir = %self.storage.data_dir.display(),
            parser_base_url = %self.parser.base_url,
            parser_timeout_seconds = self.parser.timeout_seconds,
            llm_base_url = %self.llm.base_url,
            llm_model = %self.llm.model,
            llm_api_key_configured = self.llm.has_api_key(),
            llm_timeout_seconds = self.llm.timeout_seconds,
            worker_max_concurrent_documents = self.worker.max_concurrent_documents,
            parse_concurrency = self.limits.parse_concurrency,
            llm_concurrency = self.limits.llm_concurrency,
            "loaded quizbank configuration"
        );
    }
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
            worker: WorkerConfig {
                max_concurrent_documents: 10,
            },
            limits: LimitsConfig {
                parse_concurrency: 2,
                llm_concurrency: 1,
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
        assert_eq!(config.worker.max_concurrent_documents, 10);
        assert_eq!(config.limits.parse_concurrency, 2);
        assert_eq!(config.limits.llm_concurrency, 1);
        assert_eq!(config.llm.model, "qwen3:8b");
    }
}
