use std::str::FromStr;

use chrono::{DateTime, Utc};
use sqlx::postgres::PgPool;
use sqlx::FromRow;

use crate::domain::document::{Document, DocumentStatus, NewDocument, ParseDocumentStatusError};

#[derive(Debug, Clone)]
pub struct DocumentRepository {
    pool: PgPool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentListQuery {
    pub status: Option<DocumentStatus>,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindOrInsertDocumentResult {
    pub document: Document,
    pub inserted: bool,
}

impl FindOrInsertDocumentResult {
    pub fn inserted(document: Document) -> Self {
        Self {
            document,
            inserted: true,
        }
    }

    pub fn existing(document: Document) -> Self {
        Self {
            document,
            inserted: false,
        }
    }
}

impl Default for DocumentListQuery {
    fn default() -> Self {
        Self {
            status: None,
            page: 1,
            page_size: 20,
        }
    }
}

impl DocumentRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn find_by_id(&self, id: &str) -> Result<Option<Document>, DocumentRepositoryError> {
        let row = sqlx::query_as::<_, DocumentRow>(
            r#"
            SELECT id, file_name, status, created_at, updated_at
            FROM documents
            WHERE id = $1
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        row.map(TryInto::try_into).transpose()
    }

    pub async fn insert(
        &self,
        document: &NewDocument,
    ) -> Result<Document, DocumentRepositoryError> {
        let row = sqlx::query_as::<_, DocumentRow>(
            r#"
            INSERT INTO documents (id, file_name, status)
            VALUES ($1, $2, $3)
            RETURNING id, file_name, status, created_at, updated_at
            "#,
        )
        .bind(&document.id)
        .bind(&document.file_name)
        .bind(document.status.as_str())
        .fetch_one(&self.pool)
        .await?;

        row.try_into()
    }

    pub async fn find_or_insert(
        &self,
        document: &NewDocument,
    ) -> Result<FindOrInsertDocumentResult, DocumentRepositoryError> {
        match self.insert(document).await {
            Ok(inserted) => Ok(FindOrInsertDocumentResult::inserted(inserted)),
            Err(DocumentRepositoryError::Sqlx(sqlx::Error::Database(error)))
                if error.is_unique_violation() =>
            {
                let existing = self.find_by_id(&document.id).await?.ok_or_else(|| {
                    DocumentRepositoryError::MissingAfterConflict(document.id.clone())
                })?;
                Ok(FindOrInsertDocumentResult::existing(existing))
            }
            Err(error) => Err(error),
        }
    }

    pub async fn update_status(
        &self,
        id: &str,
        status: DocumentStatus,
    ) -> Result<Option<Document>, DocumentRepositoryError> {
        let row = sqlx::query_as::<_, DocumentRow>(
            r#"
            UPDATE documents
            SET status = $2, updated_at = now()
            WHERE id = $1
            RETURNING id, file_name, status, created_at, updated_at
            "#,
        )
        .bind(id)
        .bind(status.as_str())
        .fetch_optional(&self.pool)
        .await?;

        row.map(TryInto::try_into).transpose()
    }

    pub async fn list(
        &self,
        query: DocumentListQuery,
    ) -> Result<Vec<Document>, DocumentRepositoryError> {
        let page = query.page.max(1);
        let page_size = query.page_size.clamp(1, 100);
        let offset = (page - 1) * page_size;

        let rows = if let Some(status) = query.status {
            sqlx::query_as::<_, DocumentRow>(
                r#"
                SELECT id, file_name, status, created_at, updated_at
                FROM documents
                WHERE status = $1
                ORDER BY updated_at DESC
                LIMIT $2 OFFSET $3
                "#,
            )
            .bind(status.as_str())
            .bind(page_size)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?
        } else {
            sqlx::query_as::<_, DocumentRow>(
                r#"
                SELECT id, file_name, status, created_at, updated_at
                FROM documents
                ORDER BY updated_at DESC
                LIMIT $1 OFFSET $2
                "#,
            )
            .bind(page_size)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?
        };

        rows.into_iter().map(TryInto::try_into).collect()
    }

    pub async fn count(&self, query: DocumentListQuery) -> Result<u64, DocumentRepositoryError> {
        let total = if let Some(status) = query.status {
            sqlx::query_scalar::<_, i64>(
                r#"
                SELECT COUNT(*)
                FROM documents
                WHERE status = $1
                "#,
            )
            .bind(status.as_str())
            .fetch_one(&self.pool)
            .await?
        } else {
            sqlx::query_scalar::<_, i64>(
                r#"
                SELECT COUNT(*)
                FROM documents
                "#,
            )
            .fetch_one(&self.pool)
            .await?
        };

        Ok(total as u64)
    }

    pub async fn delete(&self, id: &str) -> Result<bool, DocumentRepositoryError> {
        let result = sqlx::query("DELETE FROM documents WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }

    pub async fn documents_for_startup_recovery_decision(
        &self,
    ) -> Result<Vec<Document>, DocumentRepositoryError> {
        let rows = sqlx::query_as::<_, DocumentRow>(
            r#"
            SELECT id, file_name, status, created_at, updated_at
            FROM documents
            WHERE status IN ('uploaded', 'parsing', 'parsed', 'chunking', 'generating')
            ORDER BY updated_at ASC
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(TryInto::try_into).collect()
    }
}

#[derive(Debug, FromRow)]
struct DocumentRow {
    id: String,
    file_name: String,
    status: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl TryFrom<DocumentRow> for Document {
    type Error = DocumentRepositoryError;

    fn try_from(row: DocumentRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id,
            file_name: row.file_name,
            status: DocumentStatus::from_str(&row.status)?,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DocumentRepositoryError {
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error(transparent)]
    InvalidStatus(#[from] ParseDocumentStatusError),
    #[error("document was not found after unique conflict: {0}")]
    MissingAfterConflict(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_list_query_defaults_to_first_page_without_status_filter() {
        let query = DocumentListQuery::default();

        assert_eq!(query.status, None);
        assert_eq!(query.page, 1);
        assert_eq!(query.page_size, 20);
    }

    #[test]
    fn find_or_insert_result_marks_inserted_document() {
        let document = Document {
            id: "doc-a".to_owned(),
            file_name: "a.pdf".to_owned(),
            status: DocumentStatus::Uploaded,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };

        let result = FindOrInsertDocumentResult::inserted(document.clone());

        assert!(result.inserted);
        assert_eq!(result.document, document);
    }

    #[test]
    fn find_or_insert_result_marks_existing_document() {
        let document = Document {
            id: "doc-a".to_owned(),
            file_name: "a.pdf".to_owned(),
            status: DocumentStatus::Uploaded,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };

        let result = FindOrInsertDocumentResult::existing(document.clone());

        assert!(!result.inserted);
        assert_eq!(result.document, document);
    }

    #[tokio::test]
    async fn repository_exposes_count_for_document_list_filters() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://quizbank:quizbank@127.0.0.1:1/quizbank")
            .expect("lazy pool should build");
        let repository = DocumentRepository::new(pool);

        let _future = repository.count(DocumentListQuery::default());
    }
}
