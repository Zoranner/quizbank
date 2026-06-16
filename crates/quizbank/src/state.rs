use std::path::PathBuf;

use sqlx::PgPool;

use crate::storage::files::LocalFileStorage;

#[derive(Debug, Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub files: LocalFileStorage,
}

impl AppState {
    pub fn new(pool: PgPool, data_dir: PathBuf) -> Self {
        Self {
            pool,
            files: LocalFileStorage::new(data_dir),
        }
    }
}
