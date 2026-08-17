use sqlx::postgres::PgPool;
use sqlx::FromRow;
use uuid::Uuid;

use crate::domain::chunk::{Chunk, NewChunk};

#[derive(Debug, Clone)]
pub struct ChunkRepository {
    pool: PgPool,
}

impl ChunkRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn delete_by_document(&self, document_id: &str) -> Result<u64, ChunkRepositoryError> {
        let result = sqlx::query("DELETE FROM chunks WHERE document_id = $1")
            .bind(document_id)
            .execute(&self.pool)
            .await?;

        Ok(result.rows_affected())
    }

    pub async fn insert_many(
        &self,
        document_id: &str,
        chunks: &[NewChunk],
    ) -> Result<Vec<Chunk>, ChunkRepositoryError> {
        let mut inserted = Vec::with_capacity(chunks.len());

        for chunk in chunks {
            let source_json = serde_json::to_value(&chunk.source)?;
            let row = sqlx::query_as::<_, ChunkRow>(
                r#"
                INSERT INTO chunks (document_id, chunk_index, content, source_json)
                VALUES ($1, $2, $3, $4)
                RETURNING id, document_id, chunk_index, content, source_json
                "#,
            )
            .bind(document_id)
            .bind(chunk.chunk_index)
            .bind(&chunk.content)
            .bind(source_json)
            .fetch_one(&self.pool)
            .await?;

            inserted.push(row.try_into()?);
        }

        Ok(inserted)
    }

    pub async fn list_by_document(
        &self,
        document_id: &str,
    ) -> Result<Vec<Chunk>, ChunkRepositoryError> {
        let rows = sqlx::query_as::<_, ChunkRow>(
            r#"
            SELECT id, document_id, chunk_index, content, source_json
            FROM chunks
            WHERE document_id = $1
            ORDER BY chunk_index ASC
            "#,
        )
        .bind(document_id)
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(TryInto::try_into).collect()
    }
}

#[derive(Debug, FromRow)]
struct ChunkRow {
    id: Uuid,
    document_id: String,
    chunk_index: i32,
    content: String,
    source_json: serde_json::Value,
}

impl TryFrom<ChunkRow> for Chunk {
    type Error = ChunkRepositoryError;

    fn try_from(row: ChunkRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id,
            document_id: row.document_id,
            chunk_index: row.chunk_index,
            content: row.content,
            source: serde_json::from_value(row.source_json)?,
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ChunkRepositoryError {
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}
