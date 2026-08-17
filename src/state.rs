use std::path::PathBuf;

use sqlx::PgPool;

use crate::storage::files::LocalFileStorage;
use crate::worker::ProcessingQueue;

#[derive(Debug, Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub files: LocalFileStorage,
    pub queue: ProcessingQueue,
}

impl AppState {
    pub fn new(pool: PgPool, data_dir: PathBuf, queue: ProcessingQueue) -> Self {
        Self {
            pool,
            files: LocalFileStorage::new(data_dir),
            queue,
        }
    }
}
