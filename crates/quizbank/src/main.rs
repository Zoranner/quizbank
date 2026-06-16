mod app;
mod config;
mod error;

#[tokio::main]
async fn main() -> Result<(), error::AppError> {
    let config = config::AppConfig::from_env()?;
    init_tracing(&config);
    config.log_startup_summary();

    let pool = quizbank::storage::db::connect(
        &config.database.url,
        config.worker.max_concurrent_documents as u32,
    )
    .await?;
    sqlx::migrate!("../../migrations").run(&pool).await?;
    let (queue, receiver) =
        quizbank::worker::ProcessingQueue::new(config.worker.max_concurrent_documents.max(1));
    let files = quizbank::storage::files::LocalFileStorage::new(config.storage.data_dir.clone());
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
    quizbank::worker::spawn_worker(pool.clone(), files, Some(llm), limits, receiver);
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

fn init_tracing(config: &config::AppConfig) {
    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(&config.log_filter));

    tracing_subscriber::fmt().with_env_filter(env_filter).init();
}
