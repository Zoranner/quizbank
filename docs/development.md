# 题库生成服务开发说明

## 本地运行

启动 PostgreSQL 和 Marker：

```powershell
docker compose up -d postgres marker
```

设置本地环境变量：

```powershell
$env:DATABASE_URL="postgres://quizbank:quizbank@localhost:5432/quizbank"
$env:QUIZBANK_DATA_DIR="./data"
```

启动服务：

```powershell
cargo run -p quizbank
```

默认读取 `.env.example` 中列出的环境变量。Marker 是文档解析主链路组件，
由本仓库 `services/marker-api` sidecar 提供。若本地直接运行 Rust 服务，
需要确认 Marker 已在 `localhost:8000` 启动：

```powershell
$env:MARKER_BASE_URL="http://localhost:8000"
```

启用 Ollama 时再补充：

```powershell
$env:OLLAMA_BASE_URL="http://localhost:11434/v1"
$env:OLLAMA_MODEL="qwen3:8b"
```

服务日志写入：

```text
data/logs/YYYY-MM-DD.log
```

服务日志也会输出到控制台，便于 `cargo run` 和容器日志直接查看启动、请求和后台处理信息。

完整手动验收步骤见 `docs/acceptance.md`。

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

### Marker

Marker 已纳入本仓库 Compose 部署。仓库提供 `services/marker-api` 包装层，
固定对 quizbank 暴露：

```text
POST {MARKER_BASE_URL}/marker
```

启动 Marker：

```powershell
docker compose up -d marker
```

请求使用 multipart 字段 `file`。响应 JSON 中需要包含 `markdown`、`content`
或 `text` 字段之一，完整响应会保存为 `parsed.json`。文本、Markdown、PDF、
PPT、扫描件等文档统一走 Marker 解析，不再通过环境变量让用户按文件类型切换。

### Ollama

Ollama 可使用本机服务，也可使用 compose 的 `full` profile：

```powershell
docker compose --profile full up -d ollama
```

模型需要提前准备，例如：

```powershell
ollama pull qwen3:8b
```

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

真实 PDF、PPT、扫描件解析和真实模型生成依赖 Marker/Ollama 服务、模型和镜像可用性，需要在完整本地环境中手动验收。
