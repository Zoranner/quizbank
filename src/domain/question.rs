use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuestionStatus {
    Draft,
    Ready,
}

impl QuestionStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Ready => "ready",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown question status: {0}")]
pub struct ParseQuestionStatusError(pub String);

impl FromStr for QuestionStatus {
    type Err = ParseQuestionStatusError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "draft" => Ok(Self::Draft),
            "ready" => Ok(Self::Ready),
            other => Err(ParseQuestionStatusError(other.to_owned())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub id: Uuid,
    pub document_id: String,
    pub chunk_id: Uuid,
    pub question_type: String,
    pub stem: String,
    pub options: Option<serde_json::Value>,
    pub answer: serde_json::Value,
    pub explanation: String,
    pub status: QuestionStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewQuestion {
    pub chunk_id: Uuid,
    pub question_type: String,
    pub stem: String,
    pub options: Option<serde_json::Value>,
    pub answer: serde_json::Value,
    pub explanation: String,
    pub status: QuestionStatus,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn question_status_maps_to_design_text_values() {
        let cases = [
            (QuestionStatus::Draft, "draft"),
            (QuestionStatus::Ready, "ready"),
        ];

        for (status, value) in cases {
            assert_eq!(status.as_str(), value);
            assert_eq!(value.parse::<QuestionStatus>().unwrap(), status);
        }
    }

    #[test]
    fn question_status_rejects_unknown_text() {
        assert!("archived".parse::<QuestionStatus>().is_err());
    }
}
