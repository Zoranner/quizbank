use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DocumentStatus {
    Uploaded,
    Parsing,
    Parsed,
    Chunking,
    Chunked,
    Generating,
    Generated,
    Failed,
}

impl DocumentStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Uploaded => "uploaded",
            Self::Parsing => "parsing",
            Self::Parsed => "parsed",
            Self::Chunking => "chunking",
            Self::Chunked => "chunked",
            Self::Generating => "generating",
            Self::Generated => "generated",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown document status: {0}")]
pub struct ParseDocumentStatusError(pub String);

impl FromStr for DocumentStatus {
    type Err = ParseDocumentStatusError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "uploaded" => Ok(Self::Uploaded),
            "parsing" => Ok(Self::Parsing),
            "parsed" => Ok(Self::Parsed),
            "chunking" => Ok(Self::Chunking),
            "chunked" => Ok(Self::Chunked),
            "generating" => Ok(Self::Generating),
            "generated" => Ok(Self::Generated),
            "failed" => Ok(Self::Failed),
            other => Err(ParseDocumentStatusError(other.to_owned())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    pub id: String,
    pub file_name: String,
    pub status: DocumentStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDocument {
    pub id: String,
    pub file_name: String,
    pub status: DocumentStatus,
}

impl NewDocument {
    pub fn uploaded(id: String, file_name: String) -> Self {
        Self {
            id,
            file_name,
            status: DocumentStatus::Uploaded,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_status_maps_to_design_text_values() {
        let cases = [
            (DocumentStatus::Uploaded, "uploaded"),
            (DocumentStatus::Parsing, "parsing"),
            (DocumentStatus::Parsed, "parsed"),
            (DocumentStatus::Chunking, "chunking"),
            (DocumentStatus::Chunked, "chunked"),
            (DocumentStatus::Generating, "generating"),
            (DocumentStatus::Generated, "generated"),
            (DocumentStatus::Failed, "failed"),
        ];

        for (status, value) in cases {
            assert_eq!(status.as_str(), value);
            assert_eq!(value.parse::<DocumentStatus>().unwrap(), status);
        }
    }

    #[test]
    fn document_status_rejects_unknown_text() {
        assert!("unknown".parse::<DocumentStatus>().is_err());
    }
}
