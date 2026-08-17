use std::str::FromStr;

use chrono::{DateTime, Utc};
use sqlx::postgres::PgPool;
use sqlx::FromRow;
use uuid::Uuid;

use crate::domain::question::{NewQuestion, ParseQuestionStatusError, Question, QuestionStatus};

#[derive(Debug, Clone)]
pub struct QuestionRepository {
    pool: PgPool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionListQuery {
    pub document_id: Option<String>,
    pub question_type: Option<String>,
    pub status: Option<QuestionStatus>,
    pub page: i64,
    pub page_size: i64,
}

impl Default for QuestionListQuery {
    fn default() -> Self {
        Self {
            document_id: None,
            question_type: None,
            status: None,
            page: 1,
            page_size: 20,
        }
    }
}

impl QuestionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn delete_by_document(
        &self,
        document_id: &str,
    ) -> Result<u64, QuestionRepositoryError> {
        let result = sqlx::query(
            r#"
            DELETE FROM questions
            USING chunks
            WHERE questions.chunk_id = chunks.id
              AND chunks.document_id = $1
            "#,
        )
        .bind(document_id)
        .execute(&self.pool)
        .await?;

        Ok(result.rows_affected())
    }

    pub async fn insert_many(
        &self,
        questions: &[NewQuestion],
    ) -> Result<Vec<Question>, QuestionRepositoryError> {
        let mut inserted = Vec::with_capacity(questions.len());

        for question in questions {
            let row = sqlx::query_as::<_, QuestionRow>(
                r#"
                WITH inserted AS (
                  INSERT INTO questions (
                    chunk_id,
                    question_type,
                    stem,
                    options_json,
                    answer_json,
                    explanation,
                    status
                  )
                  VALUES ($1, $2, $3, $4, $5, $6, $7)
                  RETURNING
                    id,
                    chunk_id,
                    question_type,
                    stem,
                    options_json,
                    answer_json,
                    explanation,
                    status,
                    created_at,
                    updated_at
                )
                SELECT
                  inserted.id,
                  chunks.document_id,
                  inserted.chunk_id,
                  inserted.question_type,
                  inserted.stem,
                  inserted.options_json,
                  inserted.answer_json,
                  inserted.explanation,
                  inserted.status,
                  inserted.created_at,
                  inserted.updated_at
                FROM inserted
                JOIN chunks ON chunks.id = inserted.chunk_id
                "#,
            )
            .bind(question.chunk_id)
            .bind(&question.question_type)
            .bind(&question.stem)
            .bind(&question.options)
            .bind(&question.answer)
            .bind(&question.explanation)
            .bind(question.status.as_str())
            .fetch_one(&self.pool)
            .await?;

            inserted.push(row.try_into()?);
        }

        Ok(inserted)
    }

    pub async fn list(
        &self,
        query: QuestionListQuery,
    ) -> Result<Vec<Question>, QuestionRepositoryError> {
        let page = query.page.max(1);
        let page_size = query.page_size.clamp(1, 100);
        let offset = (page - 1) * page_size;
        let status = query.status.map(QuestionStatus::as_str);

        let rows = sqlx::query_as::<_, QuestionRow>(
            r#"
            SELECT
              questions.id,
              chunks.document_id,
              questions.chunk_id,
              questions.question_type,
              questions.stem,
              questions.options_json,
              questions.answer_json,
              questions.explanation,
              questions.status,
              questions.created_at,
              questions.updated_at
            FROM questions
            JOIN chunks ON chunks.id = questions.chunk_id
            WHERE ($1::char(64) IS NULL OR chunks.document_id = $1)
              AND ($2::text IS NULL OR questions.question_type = $2)
              AND ($3::text IS NULL OR questions.status = $3)
            ORDER BY questions.created_at DESC
            LIMIT $4 OFFSET $5
            "#,
        )
        .bind(query.document_id)
        .bind(query.question_type)
        .bind(status)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(TryInto::try_into).collect()
    }

    pub async fn count(&self, query: QuestionListQuery) -> Result<u64, QuestionRepositoryError> {
        let status = query.status.map(QuestionStatus::as_str);
        let total = sqlx::query_scalar::<_, i64>(
            r#"
            SELECT COUNT(*)
            FROM questions
            JOIN chunks ON chunks.id = questions.chunk_id
            WHERE ($1::char(64) IS NULL OR chunks.document_id = $1)
              AND ($2::text IS NULL OR questions.question_type = $2)
              AND ($3::text IS NULL OR questions.status = $3)
            "#,
        )
        .bind(query.document_id)
        .bind(query.question_type)
        .bind(status)
        .fetch_one(&self.pool)
        .await?;

        Ok(total as u64)
    }

    pub async fn find_by_id(&self, id: Uuid) -> Result<Option<Question>, QuestionRepositoryError> {
        let row = sqlx::query_as::<_, QuestionRow>(
            r#"
            SELECT
              questions.id,
              chunks.document_id,
              questions.chunk_id,
              questions.question_type,
              questions.stem,
              questions.options_json,
              questions.answer_json,
              questions.explanation,
              questions.status,
              questions.created_at,
              questions.updated_at
            FROM questions
            JOIN chunks ON chunks.id = questions.chunk_id
            WHERE questions.id = $1
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        row.map(TryInto::try_into).transpose()
    }
}

#[derive(Debug, FromRow)]
struct QuestionRow {
    id: Uuid,
    document_id: String,
    chunk_id: Uuid,
    question_type: String,
    stem: String,
    options_json: Option<serde_json::Value>,
    answer_json: serde_json::Value,
    explanation: String,
    status: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl TryFrom<QuestionRow> for Question {
    type Error = QuestionRepositoryError;

    fn try_from(row: QuestionRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id,
            document_id: row.document_id,
            chunk_id: row.chunk_id,
            question_type: row.question_type,
            stem: row.stem,
            options: row.options_json,
            answer: row.answer_json,
            explanation: row.explanation,
            status: QuestionStatus::from_str(&row.status)?,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum QuestionRepositoryError {
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error(transparent)]
    InvalidStatus(#[from] ParseQuestionStatusError),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn question_list_query_defaults_to_first_page_without_filters() {
        let query = QuestionListQuery::default();

        assert_eq!(query.document_id, None);
        assert_eq!(query.question_type, None);
        assert_eq!(query.status, None);
        assert_eq!(query.page, 1);
        assert_eq!(query.page_size, 20);
    }

    #[tokio::test]
    async fn repository_exposes_count_for_question_list_filters() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://quizbank:quizbank@127.0.0.1:1/quizbank")
            .expect("lazy pool should build");
        let repository = QuestionRepository::new(pool);

        let _future = repository.count(QuestionListQuery::default());
    }
}
