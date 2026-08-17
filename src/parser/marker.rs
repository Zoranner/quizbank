use serde_json::Value;

#[derive(Debug, Clone)]
pub struct MarkerConfig {
    pub base_url: String,
    pub timeout_seconds: u64,
}

#[derive(Debug, Clone)]
pub struct MarkerClient {
    base_url: String,
    http: reqwest::Client,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkerOutput {
    pub parsed_json: Vec<u8>,
    pub markdown: String,
}

impl MarkerClient {
    pub fn new(config: MarkerConfig) -> Result<Self, MarkerError> {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(config.timeout_seconds))
            .build()
            .map_err(|error| MarkerError::HttpClient(error.to_string()))?;

        Ok(Self {
            base_url: config.base_url.trim_end_matches('/').to_owned(),
            http,
        })
    }

    pub async fn parse_bytes(
        &self,
        file_name: &str,
        bytes: Vec<u8>,
    ) -> Result<MarkerOutput, MarkerError> {
        let part = reqwest::multipart::Part::bytes(bytes).file_name(file_name.to_owned());
        let form = reqwest::multipart::Form::new().part("file", part);
        let response = self
            .http
            .post(self.marker_url())
            .multipart(form)
            .send()
            .await
            .map_err(|error| MarkerError::Request(error.to_string()))?
            .error_for_status()
            .map_err(|error| MarkerError::Status(error.to_string()))?;
        let payload = response
            .json::<Value>()
            .await
            .map_err(|error| MarkerError::ResponseJson(error.to_string()))?;

        marker_output_from_value(payload)
    }

    fn marker_url(&self) -> String {
        format!("{}/marker", self.base_url)
    }
}

pub fn marker_output_from_value(payload: Value) -> Result<MarkerOutput, MarkerError> {
    let markdown = payload
        .get("markdown")
        .or_else(|| payload.get("content"))
        .or_else(|| payload.get("text"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|markdown| !markdown.is_empty())
        .ok_or(MarkerError::MissingMarkdown)?
        .to_owned();
    let parsed_json = serde_json::to_vec(&payload)
        .map_err(|error| MarkerError::ResponseJson(error.to_string()))?;

    Ok(MarkerOutput {
        parsed_json,
        markdown,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MarkerError {
    #[error("marker http client error: {0}")]
    HttpClient(String),
    #[error("marker request failed: {0}")]
    Request(String),
    #[error("marker returned error status: {0}")]
    Status(String),
    #[error("marker response json error: {0}")]
    ResponseJson(String),
    #[error("marker response does not contain markdown content")]
    MissingMarkdown,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn extracts_markdown_and_preserves_raw_json() {
        let output = marker_output_from_value(json!({
            "markdown": " # 标题 ",
            "blocks": [{ "id": 1 }]
        }))
        .expect("marker output");

        assert_eq!(output.markdown, "# 标题");
        let raw: Value = serde_json::from_slice(&output.parsed_json).expect("raw json");
        assert_eq!(raw["blocks"][0]["id"], 1);
    }

    #[test]
    fn accepts_content_field_as_markdown_fallback() {
        let output = marker_output_from_value(json!({ "content": "正文" })).expect("marker output");

        assert_eq!(output.markdown, "正文");
    }

    #[test]
    fn rejects_response_without_markdown() {
        assert_eq!(
            marker_output_from_value(json!({ "blocks": [] })),
            Err(MarkerError::MissingMarkdown)
        );
    }
}
