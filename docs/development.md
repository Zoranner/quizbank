# 题库生成服务开发说明

## 本地运行

启动 PostgreSQL：

```powershell
docker compose up -d postgres
```

启动服务：

```powershell
cargo run -p quizbank
```

默认读取 `.env.example` 中列出的环境变量。常用本地配置：

```powershell
$env:DATABASE_URL="postgres://quizbank:quizbank@localhost:5432/quizbank"
$env:QUIZBANK_DATA_DIR="./data"
$env:MARKER_BASE_URL="http://localhost:8000"
$env:OLLAMA_BASE_URL="http://localhost:11434/v1"
$env:OLLAMA_MODEL="qwen3:8b"
```

服务日志写入：

```text
data/logs/YYYY-MM-DD.log
```

## 使用流程

上传文档：

```powershell
curl.exe -F "file=@sample.md" http://localhost:8080/api/documents
```

新文档上传后会自动进入解析和切片流程。重复上传相同文件时返回已有文档，不重复入队。

查询文档状态：

```powershell
curl.exe http://localhost:8080/api/documents/{document_id}
```

状态为 `chunked` 后触发生成：

```powershell
curl.exe -X POST http://localhost:8080/api/documents/{document_id}/generate
```

查询题目：

```powershell
curl.exe "http://localhost:8080/api/questions?document_id={document_id}&status=ready"
```

## 外部服务

Marker 解析默认调用：

```text
POST {MARKER_BASE_URL}/marker
```

请求使用 multipart 字段 `file`。响应 JSON 中需要包含 `markdown`、`content` 或 `text` 字段之一，完整响应会保存为 `parsed.json`。

Ollama 生成默认调用：

```text
POST {OLLAMA_BASE_URL}/chat/completions
```

请求采用 OpenAI-compatible chat completions，并要求模型返回结构化 JSON。失败会进入 worker 的三次尝试流程。

## 验证命令

每次 Rust 代码修改后运行：

```powershell
cargo fmt --all
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
```

真实 PDF、PPT、扫描件解析和真实模型生成依赖本机 Marker/Ollama 服务、模型和镜像可用性，需要在完整本地环境中手动验收。
