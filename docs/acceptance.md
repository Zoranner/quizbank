# 端到端手动验收

本文档用于最小端到端验收，不新增 tasks、task_id、表或生成批次概念。处理进度只通过 `documents.status` 观察，失败细节查看按日期写入的服务日志。

## 准备环境

`deploy/docker-compose.yaml` 只消费固定镜像，不从源码构建服务。Marker 使用已发布的 `ghcr.io/zoranner/marker-api:2.0.0-r1`；题库镜像由本仓库 `v*` tag 发布工作流构建，`v0.1.0` 对应 `ghcr.io/zoranner/quizbank:0.1.0`，提供 `linux/amd64` 和 `linux/arm64`，同一 GitHub Release 也附带对应平台的离线镜像文件。首次版本 tag 发布前，不能执行部署验收。`.env` 只为 `quizbank` 服务提供运行参数，首次部署时在 `deploy/` 中从 `.env.example` 创建并按实际环境调整。PostgreSQL 数据位于 `./data/`；Marker 缓存、题库文件和 Ollama 模型分别位于 `./app/marker`、`./app/quizbank`、`./app/ollama`。这些都是相对路径 bind mount，不创建 Docker 命名卷。

首次部署时创建外部网络：

```powershell
docker network create quizbank
```

启动基础解析栈：

```powershell
Set-Location deploy
docker compose up -d
```

Marker 由预构建的 `ghcr.io/zoranner/marker-api:2.0.0-r1` 镜像提供，并固定暴露：

```text
POST {MARKER_BASE_URL}/marker
```

默认 `docker compose up -d` 不会启动 Ollama。需要执行题目生成时，使用 Compose 的 `full` profile 启动：

```powershell
docker compose --profile full up -d ollama
```

`.env` 中的 `OLLAMA_MODEL` 必须与 Ollama 数据卷内已准备的模型一致。

## 检查服务

检查健康状态：

```powershell
curl.exe http://localhost:8080/health
```

## 上传文档

文本或 Markdown 文档适合作为最小样例，也统一走 Marker 解析：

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
- 题库应用镜像来源或加载方式。
- Marker 镜像版本、`MARKER_BASE_URL`、真实文档类型。
- 是否启用 Ollama、`OLLAMA_MODEL`。
- 上传响应中的 `document_id`。
- 最终文档状态。
- `content.md`、`parsed.json` 是否存在。
- `GET /api/questions?document_id=...&status=ready` 是否返回题目。
- 当天日志文件路径和关键错误。
