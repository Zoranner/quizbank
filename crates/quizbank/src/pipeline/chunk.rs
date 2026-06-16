use super::parse::PipelineError;
use crate::domain::chunk::{ChunkSource, NewChunk};
use crate::storage::files::LocalFileStorage;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildChunksInput {
    pub document_id: String,
}

impl BuildChunksInput {
    pub fn new(document_id: impl Into<String>) -> Self {
        Self {
            document_id: document_id.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildChunksOutput {
    pub document_id: String,
    pub chunks: Vec<NewChunk>,
}

pub async fn build_chunks_from_storage(
    storage: &LocalFileStorage,
    input: BuildChunksInput,
) -> Result<BuildChunksOutput, PipelineError> {
    let markdown = storage.read_content_markdown(&input.document_id).await?;
    let chunks = build_chunks_from_markdown(&markdown);

    Ok(BuildChunksOutput {
        document_id: input.document_id,
        chunks,
    })
}

pub fn build_chunks_from_markdown(markdown: &str) -> Vec<NewChunk> {
    markdown
        .split("\n\n")
        .filter_map(|section| {
            let content = section.trim();
            if content.is_empty() {
                None
            } else {
                Some(content.to_owned())
            }
        })
        .enumerate()
        .map(|(index, content)| NewChunk {
            chunk_index: index as i32,
            content,
            source: ChunkSource {
                section_path: Vec::new(),
                pages: Vec::new(),
                blocks: Vec::new(),
            },
        })
        .collect()
}

pub async fn build_chunks(input: BuildChunksInput) -> Result<BuildChunksOutput, PipelineError> {
    Ok(BuildChunksOutput {
        document_id: input.document_id,
        chunks: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_chunks_from_markdown_splits_non_empty_paragraphs() {
        let chunks = build_chunks_from_markdown(" 第一段 \n\n\n第二段\n\n  \n\n第三段");

        assert_eq!(chunks.len(), 3);
        assert_eq!(chunks[0].chunk_index, 0);
        assert_eq!(chunks[0].content, "第一段");
        assert_eq!(chunks[1].chunk_index, 1);
        assert_eq!(chunks[1].content, "第二段");
        assert_eq!(chunks[2].chunk_index, 2);
        assert_eq!(chunks[2].content, "第三段");
        assert!(chunks[0].source.section_path.is_empty());
        assert!(chunks[0].source.pages.is_empty());
        assert!(chunks[0].source.blocks.is_empty());
    }
}
