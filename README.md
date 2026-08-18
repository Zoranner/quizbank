# quizbank

`quizbank` 是一个本地题库生成后端服务。它接收文档上传，使用 Marker 解析文档内容，切分知识片段，再通过本地 Ollama 或兼容 OpenAI Chat Completions 的模型服务生成题目。

项目当前保持收缩设计：一个 Rust 服务同时提供 API 和后台 worker，业务数据只保留 `documents`、`chunks`、`questions` 三张表，后台队列保存在进程内，不对外暴露任务资源。

## 功能范围

- 文档上传、去重、删除和状态查询。
- 预构建的 Marker sidecar 镜像解析文档，保存 `parsed.json` 和 `content.md`。
- 文档内容切片入库，并保留章节、页码、block 等来源信息。
- 基于 chunk 生成题目，题目可按文档、题型和状态查询。
- 重复上传同一文件时返回已有文档，不重复入队。
- 后台处理失败后文档进入 `failed` 状态，失败详情只写服务日志。
- 服务重启后按 `documents.status` 恢复可继续处理的队列。
- Bruno 接口文档位于 `docs/bruno`。

## 技术栈

| 模块 | 技术 |
| --- | --- |
| 后端服务 | Rust、Axum、Tokio |
| 数据库 | PostgreSQL、SQLx |
| 文档解析 | Marker sidecar |
| 题目生成 | Ollama 或兼容 OpenAI Chat Completions 的服务 |
| 本地存储 | 文件系统 |
| 部署 | Docker Compose |

## 项目结构

```text
src/
  api/       # Axum 路由和 DTO
  domain/    # 领域模型和状态枚举
  storage/   # SQLx repository 和本地文件存储
  parser/    # Marker client
  llm/       # Ollama/OpenAI-compatible client
  pipeline/  # 解析、切片和生成流程
  worker/    # 进程内处理队列和后台执行
tests/       # 集成测试
migrations/      # PostgreSQL 迁移
docs/            # 设计、开发、验收和 Bruno 接口文档
```

## 镜像部署

部署入口为 `deploy/docker-compose.yaml`。该文件只引用镜像，不包含 `build`、`context` 或 Dockerfile 配置。

当前 Compose 引用以下应用镜像：

```text
ghcr.io/zoranner/quizbank:0.1.0
ghcr.io/zoranner/marker-api:2.0.0-r1
```

Marker 镜像已由 `marker-docker` 仓库发布到 GHCR，固定提供 `GET /health` 与 `POST /marker`。题库镜像由本仓库的 tag 发布工作流构建并发布到 GHCR；推送与 crate 版本一致的 `v0.1.0` tag 后，生成 `ghcr.io/zoranner/quizbank:0.1.0`，提供 `linux/amd64` 和 `linux/arm64`。同一 GitHub Release 附带两个可离线导入的镜像文件：`quizbank-0.1.0-linux-amd64.tar` 和 `quizbank-0.1.0-linux-arm64.tar`。在首次题库版本 tag 发布成功前，该镜像尚不存在，当前 Compose 不能作为可启动部署包。

离线部署时，下载与目标主机架构对应的 `.tar` 文件后执行：

```powershell
docker load --input .\quizbank-0.1.0-linux-amd64.tar
```

`.env` 只为 `quizbank` 服务提供运行配置。首次部署时在 `deploy/` 中从 `.env.example` 创建 `.env`，再按实际部署环境调整题库、模型和处理并发。PostgreSQL 数据使用 `./data/`；Marker 缓存、题库文件和 Ollama 模型分别使用 `./app/marker`、`./app/quizbank`、`./app/ollama`。这些都是相对路径 bind mount，不创建 Docker 命名卷。

首次部署时创建外部网络：

```powershell
docker network create quizbank
```

题库应用镜像和 `.env` 就绪后进入 `deploy/`，启动基础解析栈：

```powershell
Set-Location deploy
docker compose up -d
```

检查服务：

```powershell
curl.exe http://localhost:8080/health
```

默认 `docker compose up -d` 不会启动带 `full` profile 的 Ollama。需要执行题目生成时，再启动 Ollama：

```powershell
docker compose --profile full up -d ollama
```

`.env` 中的 `OLLAMA_MODEL` 必须与 Ollama 数据卷内已准备的模型一致。

## 使用流程

上传文档：

```powershell
curl.exe -F "file=@sample.md" http://localhost:8080/api/documents
```

查询文档状态：

```powershell
curl.exe http://localhost:8080/api/documents/{document_id}
```

文档到 `chunked` 后触发生成：

```powershell
curl.exe -X POST http://localhost:8080/api/documents/{document_id}/generate
```

查询题目：

```powershell
curl.exe "http://localhost:8080/api/questions?document_id={document_id}&status=ready"
```

## 主要接口

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| `GET` | `/health` | 健康检查 |
| `POST` | `/api/documents` | 上传文档，multipart 字段名为 `file` |
| `GET` | `/api/documents` | 查询文档列表，支持 `status`、`page`、`page_size` |
| `GET` | `/api/documents/{document_id}` | 查询文档详情和处理状态 |
| `DELETE` | `/api/documents/{document_id}` | 删除文档及相关文件、chunks、questions |
| `GET` | `/api/documents/{document_id}/chunks` | 查询文档切片 |
| `POST` | `/api/documents/{document_id}/parse` | 重新触发解析 |
| `POST` | `/api/documents/{document_id}/generate` | 触发题目生成 |
| `GET` | `/api/questions` | 查询题目列表，支持 `document_id`、`question_type`、`status`、分页 |
| `GET` | `/api/questions/{question_id}` | 查询题目详情 |

## 状态

文档状态：

```text
uploaded
parsing
parsed
chunking
chunked
generating
generated
failed
```

题目状态：

```text
draft
ready
```

处理失败只通过文档状态暴露为 `failed`。具体错误原因查看服务日志，不通过 API 返回。

## 本地文件

默认数据目录由 `STORAGE_DATA_DIR` 指定，镜像部署时为 `/app/data`。

```text
data/
  docs/
    origins/{document_id}
    parsed/{document_id}/parsed.json
    parsed/{document_id}/content.md
  logs/YYYY-MM-DD.log
```

## 接口文档

Bruno collection 位于：

```text
docs/bruno
```

当前分组：

- `健康检查`
- `文档管理`
- `题目管理`

打开 Bruno 后选择 `Development` 环境。环境中只保留 `baseUrl`；分页、状态、题型等参数直接在具体请求的 query 参数中调整。

## 验证

Rust 代码变更后执行：

```powershell
cargo fmt --all
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
```

文档和 Compose 变更可先检查：

```powershell
git diff --check
docker compose config
```

真实 PDF、PPT、扫描件解析和真实模型生成依赖 Marker/Ollama 服务、模型和镜像可用性，需要按 `docs/acceptance.md` 做完整本地验收。

## 相关文档

- [设计文档](docs/design.md)
- [技术方案](docs/technical-solution.md)
- [开发说明](docs/development.md)
- [端到端手动验收](docs/acceptance.md)
- [Bruno 接口文档](docs/bruno/README.md)
