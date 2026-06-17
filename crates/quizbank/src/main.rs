mod app;
mod config;
mod error;

use tracing_subscriber::fmt::writer::MakeWriterExt;

const LOG_FILE_PREFIX: &str = "";
const LOG_FILE_SUFFIX: &str = "log";
const PROCESSING_QUEUE_CAPACITY: usize = 1024;
const _: () = assert!(PROCESSING_QUEUE_CAPACITY >= 500);

#[tokio::main]
async fn main() -> Result<(), error::AppError> {
    let config = config::AppConfig::from_env()?;
    let _log_guard = init_tracing(&config)?;
    config.log_startup_summary();

    let pool = quizbank::storage::db::connect(
        &config.database.url,
        config.worker.max_concurrent_documents as u32,
    )
    .await?;
    sqlx::migrate!("../../migrations").run(&pool).await?;
    let (queue, receiver) = quizbank::worker::ProcessingQueue::new(PROCESSING_QUEUE_CAPACITY);
    let files = quizbank::storage::files::LocalFileStorage::new(config.storage.data_dir.clone());
    let marker = if config.parser.enabled {
        Some(quizbank::parser::MarkerClient::new(
            quizbank::parser::MarkerConfig {
                base_url: config.parser.base_url.clone(),
                timeout_seconds: config.parser.timeout_seconds,
            },
        )?)
    } else {
        None
    };
    let llm = quizbank::llm::OllamaClient::new(quizbank::llm::OllamaConfig {
        base_url: config.llm.base_url.clone(),
        api_key: config.llm.api_key.clone(),
        model: config.llm.model.clone(),
        timeout_seconds: config.llm.timeout_seconds,
    })?;
    let limits = quizbank::worker::WorkerLimits::new(
        config.limits.parse_concurrency,
        config.limits.llm_concurrency,
    );
    quizbank::worker::spawn_worker(pool.clone(), files, marker, Some(llm), limits, receiver);
    quizbank::worker::recover_startup_queue(pool.clone(), &queue).await?;
    let app = app::build_router_with_state(quizbank::state::AppState::new(
        pool,
        config.storage.data_dir.clone(),
        queue,
    ));
    let listener = tokio::net::TcpListener::bind(config.server.bind).await?;
    tracing::info!("quizbank listening on {}", listener.local_addr()?);
    axum::serve(listener, app).await?;

    Ok(())
}

fn init_tracing(
    config: &config::AppConfig,
) -> Result<tracing_appender::non_blocking::WorkerGuard, error::AppError> {
    std::fs::create_dir_all(config.storage.data_dir.join("logs"))?;
    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(&config.log_filter));
    let file_appender = build_daily_log_appender(config.storage.data_dir.join("logs"))?;
    let (file_writer, guard) = tracing_appender::non_blocking(file_appender);
    let writer = file_writer.and(std::io::stdout);

    tracing_subscriber::fmt()
        .with_env_filter(env_filter)
        .with_writer(writer)
        .init();

    Ok(guard)
}

fn build_daily_log_appender(
    log_dir: impl AsRef<std::path::Path>,
) -> Result<tracing_appender::rolling::RollingFileAppender, tracing_appender::rolling::InitError> {
    tracing_appender::rolling::RollingFileAppender::builder()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix(LOG_FILE_PREFIX)
        .filename_suffix(LOG_FILE_SUFFIX)
        .build(log_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn daily_log_file_name_is_date_based_and_not_project_name() {
        let log_dir = std::env::temp_dir().join(format!("daily-log-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&log_dir).expect("log dir should be created");

        let mut appender = build_daily_log_appender(&log_dir).expect("appender should build");
        writeln!(appender, "test log").expect("log should be written");
        drop(appender);

        let file_name = std::fs::read_dir(&log_dir)
            .expect("log dir should be readable")
            .map(|entry| {
                entry
                    .expect("log entry should be readable")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .find(|name| name.ends_with(".log"))
            .expect("daily log file should exist");

        assert_eq!(file_name.len(), "YYYY-MM-DD.log".len());
        assert_eq!(&file_name[4..5], "-");
        assert_eq!(&file_name[7..8], "-");
        assert!(file_name.ends_with(".log"));
        assert!(!file_name.contains("quizbank"));
        assert!(!file_name.contains("quiz-bank"));

        std::fs::remove_dir_all(log_dir).expect("log dir should be removed");
    }
}
