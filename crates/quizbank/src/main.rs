mod app;
mod config;
mod error;

#[tokio::main]
async fn main() -> Result<(), error::AppError> {
    let config = config::AppConfig::from_env()?;
    init_tracing(&config);
    config.log_startup_summary();

    let app = app::build_router();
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
