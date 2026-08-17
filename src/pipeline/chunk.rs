use super::parse::PipelineError;
use crate::domain::chunk::{ChunkSource, NewChunk};
use crate::storage::files::{FileStorageError, LocalFileStorage};
use serde_json::Value;
use tokio::fs;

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
    let parsed_json = fs::read(storage.parsed_json_path(&input.document_id))
        .await
        .map_err(FileStorageError::from)?;
    let chunks = build_chunks_from_markdown_with_parsed_json(&markdown, &parsed_json)?;

    Ok(BuildChunksOutput {
        document_id: input.document_id,
        chunks,
    })
}

pub fn build_chunks_from_markdown(markdown: &str) -> Vec<NewChunk> {
    build_chunks_from_markdown_with_sources(markdown, &[])
}

pub fn build_chunks_from_markdown_with_parsed_json(
    markdown: &str,
    parsed_json: &[u8],
) -> Result<Vec<NewChunk>, PipelineError> {
    let value: Value = serde_json::from_slice(parsed_json)?;
    let sources = extract_marker_sources(&value);

    Ok(build_chunks_from_markdown_with_sources(markdown, &sources))
}

pub async fn build_chunks(input: BuildChunksInput) -> Result<BuildChunksOutput, PipelineError> {
    Ok(BuildChunksOutput {
        document_id: input.document_id,
        chunks: Vec::new(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedSource {
    text: String,
    source: ChunkSource,
}

fn build_chunks_from_markdown_with_sources(
    markdown: &str,
    parsed_sources: &[ParsedSource],
) -> Vec<NewChunk> {
    let mut section_path = Vec::new();
    let mut chunks = Vec::new();

    for section in markdown.split("\n\n") {
        let content = section.trim();
        if content.is_empty() {
            continue;
        }

        if let Some((level, heading)) = parse_markdown_heading(content) {
            section_path.truncate(level.saturating_sub(1));
            section_path.push(heading.to_owned());
            let rest = content
                .lines()
                .skip(1)
                .collect::<Vec<_>>()
                .join("\n")
                .trim()
                .to_owned();
            if rest.is_empty() {
                continue;
            }

            push_chunk(&mut chunks, rest, section_path.clone(), parsed_sources);
            continue;
        }

        push_chunk(
            &mut chunks,
            content.to_owned(),
            section_path.clone(),
            parsed_sources,
        );
    }

    chunks
}

fn push_chunk(
    chunks: &mut Vec<NewChunk>,
    content: String,
    section_path: Vec<String>,
    parsed_sources: &[ParsedSource],
) {
    let mut source = ChunkSource {
        section_path,
        pages: Vec::new(),
        blocks: Vec::new(),
    };
    merge_matching_sources(&mut source, &content, parsed_sources);
    chunks.push(NewChunk {
        chunk_index: chunks.len() as i32,
        content,
        source,
    });
}

fn parse_markdown_heading(content: &str) -> Option<(usize, &str)> {
    let first_line = content.lines().next()?.trim();
    let level = first_line.chars().take_while(|ch| *ch == '#').count();
    if !(1..=6).contains(&level) {
        return None;
    }

    let heading = first_line[level..].trim();
    if heading.is_empty() || heading.starts_with('#') {
        None
    } else {
        Some((level, heading.trim_end_matches('#').trim()))
    }
}

fn merge_matching_sources(
    source: &mut ChunkSource,
    content: &str,
    parsed_sources: &[ParsedSource],
) {
    let normalized_content = normalize_text(content);
    let matches = parsed_sources.iter().filter(|parsed| {
        let normalized_source = normalize_text(&parsed.text);

        !normalized_source.is_empty()
            && (normalized_content.contains(&normalized_source)
                || normalized_source.contains(&normalized_content))
    });

    for parsed in matches {
        if !parsed.source.section_path.is_empty() {
            source.section_path = parsed.source.section_path.clone();
        }
        extend_unique(&mut source.pages, &parsed.source.pages);
        extend_unique(&mut source.blocks, &parsed.source.blocks);
    }
}

fn extract_marker_sources(value: &Value) -> Vec<ParsedSource> {
    if value
        .get("parser")
        .and_then(Value::as_str)
        .is_some_and(|parser| parser == "plain-text-placeholder")
    {
        return Vec::new();
    }

    let mut sources = Vec::new();
    collect_sources(value, &mut sources);
    sources
}

fn collect_sources(value: &Value, sources: &mut Vec<ParsedSource>) {
    match value {
        Value::Array(items) => {
            for item in items {
                collect_sources(item, sources);
            }
        }
        Value::Object(map) => {
            let text = first_string(
                value,
                &[
                    "text",
                    "content",
                    "markdown",
                    "html",
                    "block_text",
                    "blockText",
                ],
            );
            let source = ChunkSource {
                section_path: first_section_path(
                    value,
                    &[
                        "section_path",
                        "sectionPath",
                        "section",
                        "sections",
                        "heading",
                        "headings",
                        "section_hierarchy",
                        "sectionHierarchy",
                        "title_path",
                        "titlePath",
                    ],
                ),
                pages: first_i32_values(
                    value,
                    &[
                        "pages",
                        "page",
                        "page_id",
                        "pageId",
                        "page_number",
                        "pageNumber",
                    ],
                ),
                blocks: first_i32_values(
                    value,
                    &[
                        "blocks",
                        "block",
                        "id",
                        "block_id",
                        "blockId",
                        "block_index",
                        "blockIndex",
                        "index",
                    ],
                ),
            };

            if let Some(text) = text.filter(|text| !text.trim().is_empty()) {
                if !source.section_path.is_empty()
                    || !source.pages.is_empty()
                    || !source.blocks.is_empty()
                {
                    sources.push(ParsedSource { text, source });
                }
            }

            for child in map.values() {
                collect_sources(child, sources);
            }
        }
        _ => {}
    }
}

fn first_string(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
        .map(ToOwned::to_owned)
}

fn first_section_path(value: &Value, keys: &[&str]) -> Vec<String> {
    keys.iter()
        .find_map(|key| value.get(*key))
        .map(strings_from_value)
        .unwrap_or_default()
}

fn first_i32_values(value: &Value, keys: &[&str]) -> Vec<i32> {
    keys.iter()
        .find_map(|key| value.get(*key))
        .map(i32_values_from_value)
        .unwrap_or_default()
}

fn strings_from_value(value: &Value) -> Vec<String> {
    match value {
        Value::String(text) => {
            let text = text.trim();
            if text.is_empty() {
                Vec::new()
            } else {
                vec![text.to_owned()]
            }
        }
        Value::Array(items) => items
            .iter()
            .flat_map(strings_from_value)
            .collect::<Vec<_>>(),
        Value::Object(map) => {
            let mut items = map.iter().collect::<Vec<_>>();
            items.sort_by_key(|(key, _)| key.parse::<i32>().unwrap_or(i32::MAX));
            items
                .into_iter()
                .flat_map(|(_, value)| strings_from_value(value))
                .collect()
        }
        _ => Vec::new(),
    }
}

fn i32_values_from_value(value: &Value) -> Vec<i32> {
    match value {
        Value::Number(number) => number.as_i64().and_then(to_i32).into_iter().collect(),
        Value::String(text) => text.trim().parse::<i32>().ok().into_iter().collect(),
        Value::Array(items) => items
            .iter()
            .flat_map(i32_values_from_value)
            .collect::<Vec<_>>(),
        _ => Vec::new(),
    }
}

fn to_i32(value: i64) -> Option<i32> {
    i32::try_from(value).ok()
}

fn extend_unique(target: &mut Vec<i32>, values: &[i32]) {
    for value in values {
        if !target.contains(value) {
            target.push(*value);
        }
    }
}

fn normalize_text(value: &str) -> String {
    value.split_whitespace().collect::<String>()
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

    #[test]
    fn build_chunks_from_markdown_tracks_heading_section_path() {
        let chunks = build_chunks_from_markdown(
            "# 第一章\n\n第一段\n\n## 第一节\n\n第二段\n\n### 小节\n\n第三段",
        );

        assert_eq!(chunks.len(), 3);
        assert_eq!(chunks[0].content, "第一段");
        assert_eq!(chunks[0].source.section_path, ["第一章"]);
        assert_eq!(chunks[1].content, "第二段");
        assert_eq!(chunks[1].source.section_path, ["第一章", "第一节"]);
        assert_eq!(chunks[2].content, "第三段");
        assert_eq!(chunks[2].source.section_path, ["第一章", "第一节", "小节"]);
    }

    #[test]
    fn build_chunks_from_markdown_keeps_text_after_heading_in_same_block() {
        let chunks = build_chunks_from_markdown("# 第一章\n第一段");

        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].content, "第一段");
        assert_eq!(chunks[0].source.section_path, ["第一章"]);
    }

    #[test]
    fn build_chunks_from_markdown_ignores_plain_text_placeholder_source() {
        let chunks = build_chunks_from_markdown_with_parsed_json(
            "正文段落",
            r#"{"document_id":"doc-a","parser":"plain-text-placeholder"}"#.as_bytes(),
        )
        .expect("chunks");

        assert_eq!(chunks.len(), 1);
        assert!(chunks[0].source.section_path.is_empty());
        assert!(chunks[0].source.pages.is_empty());
        assert!(chunks[0].source.blocks.is_empty());
    }

    #[test]
    fn build_chunks_from_markdown_extracts_marker_block_source() {
        let chunks = build_chunks_from_markdown_with_parsed_json(
            "# 第一章\n\nRust 所有权用于管理内存安全。",
            r#"{
              "blocks": [
                {
                  "id": 42,
                  "page": 3,
                  "section": ["第一章", "所有权"],
                  "text": "Rust 所有权用于管理内存安全。"
                }
              ]
            }"#
            .as_bytes(),
        )
        .expect("chunks");

        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].source.section_path, ["第一章", "所有权"]);
        assert_eq!(chunks[0].source.pages, [3]);
        assert_eq!(chunks[0].source.blocks, [42]);
    }

    #[test]
    fn build_chunks_from_markdown_extracts_marker_section_hierarchy() {
        let chunks = build_chunks_from_markdown_with_parsed_json(
            "Rust 所有权用于管理内存安全。",
            r#"{
              "children": [
                {
                  "id": "/page/0/Text/1",
                  "block_type": "Text",
                  "html": "<p>Rust 所有权用于管理内存安全。</p>",
                  "page_id": 1,
                  "section_hierarchy": {"1": "第一章", "2": "所有权"}
                }
              ]
            }"#
            .as_bytes(),
        )
        .expect("chunks");

        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].source.section_path, ["第一章", "所有权"]);
        assert_eq!(chunks[0].source.pages, [1]);
    }
}
