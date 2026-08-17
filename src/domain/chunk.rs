use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkSource {
    pub section_path: Vec<String>,
    pub pages: Vec<i32>,
    pub blocks: Vec<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chunk {
    pub id: Uuid,
    pub document_id: String,
    pub chunk_index: i32,
    pub content: String,
    pub source: ChunkSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewChunk {
    pub chunk_index: i32,
    pub content: String,
    pub source: ChunkSource,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_source_uses_minimal_traceability_shape() {
        let source = ChunkSource {
            section_path: vec!["第一章".to_owned(), "第一节".to_owned()],
            pages: vec![1, 2],
            blocks: vec![10, 11],
        };

        let value = serde_json::to_value(&source).unwrap();

        assert_eq!(
            value["section_path"],
            serde_json::json!(["第一章", "第一节"])
        );
        assert_eq!(value["pages"], serde_json::json!([1, 2]));
        assert_eq!(value["blocks"], serde_json::json!([10, 11]));
    }
}
