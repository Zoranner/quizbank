# 题库生成服务开发说明

## 镜像部署

部署只使用 `deploy/docker-compose.yaml` 中声明的固定镜像，不从本仓库构建任何服务。Marker 使用已发布的 `ghcr.io/zoranner/marker-api:2.0.0-r1`；题库镜像由本仓库 `v*` tag 发布工作流构建，`v0.1.0` 对应 `ghcr.io/zoranner/quizbank:0.1.0`，提供 `linux/amd64` 和 `linux/arm64`，同一 GitHub Release 也附带对应平台的离线镜像文件。首次版本 tag 发布前，Compose 配置不能作为可启动部署包。

Marker 镜像必须保持 `GET /health` 和 `POST /marker` 契约。本仓库不提供 Marker sidecar 源码，也不支持通过 Compose 现场构建。

## 配置与启动

`.env` 只为 `quizbank` 服务提供运行配置。首次部署时在 `deploy/` 中从 `.env.example` 创建 `.env`；示例中的服务地址使用 Docker 网络名称，适用于容器内连接。PostgreSQL 数据持久化到 `./data/`；Marker 缓存、题库文件和 Ollama 模型分别持久化到 `./app/marker`、`./app/quizbank`、`./app/ollama`。这些都是相对路径 bind mount，不创建 Docker 命名卷。

首次部署时创建外部网络：

```powershell
docker network create quizbank
```

```powershell
Set-Location deploy
docker compose up -d
```

检查服务：

```powershell
curl.exe http://localhost:8080/health
```

服务日志写入应用数据卷：

```text
data/logs/YYYY-MM-DD.log
```

服务日志也会输出到容器标准输出，可通过 `docker compose logs quizbank` 查看启动、请求和后台处理信息。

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

Marker 以预构建镜像部署，固定对 quizbank 暴露：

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

默认 `docker compose up -d` 不会启动 Ollama。题目生成依赖 Ollama 或其他兼容服务；使用 Compose 内的 Ollama 时，通过 `full` profile 启动：

```powershell
docker compose --profile full up -d ollama
```

`.env` 中的 `OLLAMA_MODEL` 必须与 Ollama 数据卷内已准备的模型一致。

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

真实 PDF、PPT、扫描件解析和真实模型生成依赖 Marker/Ollama 服务、模型和镜像可用性，需要在完整镜像部署环境中手动验收。
