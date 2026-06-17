# 端到端手动验收

本文档用于最小端到端验收，不新增 tasks、task_id、表或生成批次概念。处理进度只通过 `documents.status` 观察，失败细节查看按日期写入的服务日志。

## 准备环境

启动 PostgreSQL：

```powershell
docker compose up -d postgres
```

设置服务环境变量：

```powershell
$env:DATABASE_URL="postgres://quizbank:quizbank@localhost:5432/quizbank"
$env:QUIZBANK_DATA_DIR="./data"
$env:RUST_LOG="quizbank=info,tower_http=info"
```

可选启用 Marker。Marker 不由本仓库 compose 管理，请先启动兼容的外部 Marker HTTP 服务，并确认它提供：

```text
POST {MARKER_BASE_URL}/marker
```

然后设置：

```powershell
$env:MARKER_ENABLED="true"
$env:MARKER_BASE_URL="http://localhost:8000"
```

可选启用 Ollama：

```powershell
ollama pull qwen3:8b
$env:OLLAMA_BASE_URL="http://localhost:11434/v1"
$env:OLLAMA_API_KEY="ollama"
$env:OLLAMA_MODEL="qwen3:8b"
```

如果使用 compose 管理 Ollama：

```powershell
docker compose --profile full up -d ollama
```

## 启动服务

```powershell
cargo run -p quizbank
```

另开一个 PowerShell 窗口检查健康状态：

```powershell
curl.exe http://localhost:8080/health
```

## 上传文档

文本或 Markdown 文档适合作为最小样例。默认 `MARKER_ENABLED=false` 时会走本地 UTF-8 解析；如果启用了 Marker，仍需先启动 Marker：

```powershell
Set-Content -LiteralPath .\sample.md -Encoding UTF8 -Value "# 示例材料`n`n这是用于题库生成验收的一段文本。"
curl.exe -F "file=@sample.md" http://localhost:8080/api/documents
```

真实 PDF、PPT 或扫描件用于 Marker 链路验收：

```powershell
curl.exe -F "file=@D:\path\to\real-document.pdf" http://localhost:8080/api/documents
```

记录响应中的 `document_id`。重复上传同一文件应返回同一个 `document_id`，不会创建新的上传批次。

## 查看状态和切片

轮询文档状态：

```powershell
$doc = "<document_id>"
curl.exe "http://localhost:8080/api/documents/$doc"
```

期望状态从 `uploaded` 进入 `parsing`、`parsed`、`chunking`，最终到 `chunked`。如果状态长时间不变或服务返回错误，查看当天日志：

```powershell
Get-Content -LiteralPath ".\data\logs\$(Get-Date -Format 'yyyy-MM-dd').log" -Tail 200
```

查看 chunks：

```powershell
curl.exe "http://localhost:8080/api/documents/$doc/chunks"
```

## 查看解析产物

检查解析产物：

```powershell
Get-ChildItem -LiteralPath ".\data\docs\parsed\$doc"
Get-Content -LiteralPath ".\data\docs\parsed\$doc\content.md" -TotalCount 40
Get-Content -LiteralPath ".\data\docs\parsed\$doc\parsed.json" -TotalCount 40
```

验收点：

- `content.md` 存在且包含可切片文本。
- `parsed.json` 存在，真实文档验收时应能回查 Marker 返回的结构化内容。

## 生成题目

确认文档已到 `chunked` 后触发生成：

```powershell
curl.exe -X POST "http://localhost:8080/api/documents/$doc/generate"
```

轮询状态：

```powershell
curl.exe "http://localhost:8080/api/documents/$doc"
```

期望状态进入 `generating`，最终到 `generated`。查询 ready 题目：

```powershell
curl.exe "http://localhost:8080/api/questions?document_id=$doc&status=ready"
```

生成链路需要 Ollama 或兼容服务可用。如果外部模型不可用，服务会按三次尝试规则失败并写入日志；修复外部服务后可重新触发生成。

## 验收结论记录

一次完整验收至少记录：

- PostgreSQL 启动方式。
- 服务启动命令和环境变量差异。
- 是否启用 Marker、`MARKER_BASE_URL`、真实文档类型。
- 是否启用 Ollama、`OLLAMA_MODEL`。
- 上传响应中的 `document_id`。
- 最终文档状态。
- `content.md`、`parsed.json` 是否存在。
- `GET /api/questions?document_id=...&status=ready` 是否返回题目。
- 当天日志文件路径和关键错误。
