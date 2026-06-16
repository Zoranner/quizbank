use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::domain::chunk::Chunk;
use crate::domain::question::{NewQuestion, QuestionStatus};

#[derive(Debug, Clone)]
pub struct OllamaConfig {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub timeout_seconds: u64,
}

#[derive(Debug, Clone)]
pub struct OllamaClient {
    base_url: String,
    api_key: String,
    model: String,
    http: reqwest::Client,
}

impl OllamaClient {
    pub fn new(config: OllamaConfig) -> Result<Self, LlmError> {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(config.timeout_seconds))
            .build()
            .map_err(|error| LlmError::HttpClient(error.to_string()))?;

        Ok(Self {
            base_url: config.base_url.trim_end_matches('/').to_owned(),
            api_key: config.api_key,
            model: config.model,
            http,
        })
    }

    pub async fn generate_questions_for_chunk(
        &self,
        chunk: &Chunk,
    ) -> Result<Vec<NewQuestion>, LlmError> {
        let response = self
            .http
            .post(self.chat_completions_url())
            .bearer_auth(&self.api_key)
            .json(&build_chat_request(&self.model, chunk))
            .send()
            .await
            .map_err(|error| LlmError::Request(error.to_string()))?
            .error_for_status()
            .map_err(|error| LlmError::Status(error.to_string()))?;
        let response: ChatCompletionResponse = response
            .json()
            .await
            .map_err(|error| LlmError::ResponseJson(error.to_string()))?;

        parse_questions_response(chunk, &response)
    }

    fn chat_completions_url(&self) -> String {
        format!("{}/chat/completions", self.base_url)
    }
}

pub fn build_chat_request(model: &str, chunk: &Chunk) -> ChatCompletionRequest {
    ChatCompletionRequest {
        model: model.to_owned(),
        temperature: 0.0,
        response_format: json!({
            "type": "json_schema",
            "json_schema": {
                "name": "quiz_questions",
                "schema": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "questions": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "additionalProperties": false,
                                "properties": {
                                    "question_type": { "type": "string" },
                                    "stem": { "type": "string" },
                                    "options": {},
                                    "answer": { "type": "object" },
                                    "explanation": { "type": "string" }
                                },
                                "required": [
                                    "question_type",
                                    "stem",
                                    "options",
                                    "answer",
                                    "explanation"
                                ]
                            }
                        }
                    },
                    "required": ["questions"]
                }
            }
        }),
        messages: vec![
            ChatMessage {
                role: "system".to_owned(),
                content: "你是题库生成器。只根据用户给出的片段生成题目，返回严格 JSON。".to_owned(),
            },
            ChatMessage {
                role: "user".to_owned(),
                content: format!(
                    "请基于以下片段生成 1 到 3 道简答题。片段：\n{}",
                    chunk.content
                ),
            },
        ],
    }
}

pub fn parse_questions_response(
    chunk: &Chunk,
    response: &ChatCompletionResponse,
) -> Result<Vec<NewQuestion>, LlmError> {
    let content = response
        .choices
        .first()
        .map(|choice| choice.message.content.trim())
        .filter(|content| !content.is_empty())
        .ok_or(LlmError::EmptyResponse)?;
    let payload: GeneratedQuestionsPayload =
        serde_json::from_str(content).map_err(|error| LlmError::ModelJson(error.to_string()))?;
    let questions = payload
        .questions
        .into_iter()
        .filter(|question| !question.stem.trim().is_empty())
        .map(|question| NewQuestion {
            chunk_id: chunk.id,
            question_type: question.question_type,
            stem: question.stem,
            options: question.options,
            answer: question.answer,
            explanation: question.explanation,
            status: QuestionStatus::Ready,
        })
        .collect::<Vec<_>>();

    if questions.is_empty() {
        Err(LlmError::EmptyQuestions)
    } else {
        Ok(questions)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChatCompletionRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub temperature: f32,
    pub response_format: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ChatCompletionResponse {
    pub choices: Vec<ChatCompletionChoice>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ChatCompletionChoice {
    pub message: ChatCompletionMessage,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ChatCompletionMessage {
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct GeneratedQuestionsPayload {
    questions: Vec<GeneratedQuestion>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct GeneratedQuestion {
    question_type: String,
    stem: String,
    options: Option<Value>,
    answer: Value,
    explanation: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LlmError {
    #[error("http client error: {0}")]
    HttpClient(String),
    #[error("llm request failed: {0}")]
    Request(String),
    #[error("llm returned error status: {0}")]
    Status(String),
    #[error("llm response json error: {0}")]
    ResponseJson(String),
    #[error("llm model json error: {0}")]
    ModelJson(String),
    #[error("llm response is empty")]
    EmptyResponse,
    #[error("llm returned no usable questions")]
    EmptyQuestions,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::chunk::ChunkSource;
    use uuid::Uuid;

    fn chunk(content: &str) -> Chunk {
        Chunk {
            id: Uuid::new_v4(),
            document_id: "doc-a".to_owned(),
            chunk_index: 0,
            content: content.to_owned(),
            source: ChunkSource {
                section_path: Vec::new(),
                pages: Vec::new(),
                blocks: Vec::new(),
            },
        }
    }

    #[test]
    fn chat_request_targets_structured_json_generation() {
        let request = build_chat_request("qwen3:8b", &chunk("Rust ownership"));

        assert_eq!(request.model, "qwen3:8b");
        assert_eq!(request.temperature, 0.0);
        assert_eq!(request.response_format["type"], "json_schema");
        assert!(request.messages[1].content.contains("Rust ownership"));
    }

    #[test]
    fn parses_questions_response_into_ready_questions() {
        let chunk = chunk("Rust ownership");
        let response = ChatCompletionResponse {
            choices: vec![ChatCompletionChoice {
                message: ChatCompletionMessage {
                    content: json!({
                        "questions": [{
                            "question_type": "short_answer",
                            "stem": "什么是 Rust 所有权？",
                            "options": null,
                            "answer": { "answer": "编译期内存管理机制" },
                            "explanation": "来源片段说明了 ownership。"
                        }]
                    })
                    .to_string(),
                },
            }],
        };

        let questions = parse_questions_response(&chunk, &response).expect("questions");

        assert_eq!(questions.len(), 1);
        assert_eq!(questions[0].chunk_id, chunk.id);
        assert_eq!(questions[0].question_type, "short_answer");
        assert_eq!(questions[0].status, QuestionStatus::Ready);
        assert_eq!(questions[0].options, None);
    }

    #[test]
    fn rejects_invalid_model_json() {
        let response = ChatCompletionResponse {
            choices: vec![ChatCompletionChoice {
                message: ChatCompletionMessage {
                    content: "not-json".to_owned(),
                },
            }],
        };

        assert!(matches!(
            parse_questions_response(&chunk("content"), &response),
            Err(LlmError::ModelJson(_))
        ));
    }

    #[test]
    fn rejects_empty_questions() {
        let response = ChatCompletionResponse {
            choices: vec![ChatCompletionChoice {
                message: ChatCompletionMessage {
                    content: json!({ "questions": [] }).to_string(),
                },
            }],
        };

        assert_eq!(
            parse_questions_response(&chunk("content"), &response),
            Err(LlmError::EmptyQuestions)
        );
    }
}
