# 题库生成服务设计文档

## 背景

本服务用于个人离线生成题库：导入文档，解析内容，切分片段，调用本地大模型生成试题。

项目周期按一周控制，设计优先简洁、可实现、少表、少部署组件。Rust 服务负责 API、进程内处理队列、后台执行和数据管理；文档解析由预构建的 Marker sidecar 镜像提供；大模型由本地 Ollama 或兼容服务提供。

## 目标

- 提供纯后端 API。
- 支持文档上传、解析、切片、生成和题库查询。
- 支持几百个文档排队处理。
- 支持每个文档生成几百道题。
- 题目通过来源片段关联文档和原文依据。
- 数据保存在本地 PostgreSQL 和本地文件目录。

## 技术选型

| 模块 | 选型 | 说明 |
| --- | --- | --- |
| 后端 | Rust + Axum + Tokio | 一个服务内同时运行 API 和后台处理 |
| 数据库 | PostgreSQL + SQLx | 保存文档、片段和题目本体 |
| 文件存储 | 本地目录 | 保存原文、解析 JSON、Markdown 和日志 |
| 文档解析 | Marker sidecar | 本地离线解析文档 |
| 大模型 | Ollama | 本地 OpenAI-compatible API |
| 部署 | Docker Compose | 单机部署 |

数据库访问采用 SQLx。业务层通过 repository 调用数据库。后台处理使用进程内队列，不建后台处理表，不对外暴露队列资源。

## 总体架构

```text
Client
  -> quizbank
      -> PostgreSQL
      -> data/
      -> marker
      -> ollama
```

运行组件：

- `quizbank`：Rust 服务，包含 API 和后台处理 worker。
- `marker`：预构建的 Marker HTTP sidecar 镜像，固定 `/marker` 契约。
- `ollama`：本地大模型服务。
- `postgres`：业务数据库。
- `data/`：本地文件存储目录。

## Rust 工程结构

```text
crates/
  api/        # Axum 路由和 DTO
  domain/     # 领域模型和状态枚举
  storage/    # SQLx repository 和本地文件存储
  parser/     # Marker client
  llm/        # Ollama/OpenAI-compatible client
  pipeline/   # 解析、切片和生成流程
  worker/     # 进程内处理队列和后台执行
  config/     # 配置
migrations/
docs/
```

## 本地文件存储

```text
data/
  docs/
    origins/{document_id}
    parsed/{document_id}/parsed.json
    parsed/{document_id}/content.md
  logs/
```

上传文件先计算 SHA-256，并将该值作为 `documents.id`。原文按 `data/docs/origins/{document_id}` 保存。
`documents.id` 表示唯一文件内容，不表示上传批次。重复上传相同文件时不创建新记录，直接返回已有 `document_id` 和当前处理状态。修改后的文件 SHA-256 不同，视为新文档。

更新文档按删除旧文档后重新上传处理。删除旧文档时同时删除对应原文、解析文件、chunks 和 questions，本期不做文档版本管理。

服务日志按日期切分写入 `data/logs/`，日志文件名使用日期，不使用项目名称；不按文档单独建日志文件。

固定路径由程序根据字段推导：

- 原文：`data/docs/origins/{document_id}`
- 解析 JSON：`data/docs/parsed/{document_id}/parsed.json`
- Markdown：`data/docs/parsed/{document_id}/content.md`

## 核心表

系统只保留三张业务表：

- `documents`：唯一文件内容和处理状态。
- `chunks`：从文档中切出的知识片段。
- `questions`：生成的题目。

解析原始结果保存在文件中。数据库只保存业务查询和页面展示需要的最小字段。

## 数据库字段设计

字段命名使用 `snake_case`。文档主键使用文件 SHA-256，其他主键使用 UUID，时间字段使用 `timestamptz`。状态字段使用受控文本，由 Rust enum 映射。

### documents

一条记录对应一个唯一文件内容。

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| id | char(64) | 文档 ID，即原文 SHA-256 |
| file_name | text | 上传时的文件名称 |
| status | text | 文档处理状态 |
| created_at | timestamptz | 创建时间 |
| updated_at | timestamptz | 更新时间 |

索引：

```sql
CREATE INDEX idx_documents_updated_at ON documents(updated_at DESC);
CREATE INDEX idx_documents_status ON documents(status);
```

### chunks

一条记录对应一个可用于出题的知识片段。

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| id | uuid | 片段 ID |
| document_id | char(64) | 来源文档 |
| chunk_index | int | 文档内顺序 |
| content | text | 片段正文 |
| source_json | jsonb | 章节路径、页码、block 范围、表格等来源信息 |
| created_at | timestamptz | 创建时间 |
| updated_at | timestamptz | 更新时间 |

索引：

```sql
CREATE UNIQUE INDEX uq_chunks_document_index ON chunks(document_id, chunk_index);
CREATE INDEX idx_chunks_document ON chunks(document_id);
```

### questions

一条记录对应一道生成题。

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| id | uuid | 题目 ID |
| chunk_id | uuid | 主要来源片段 |
| question_type | text | 单选、多选、判断等 |
| stem | text | 题干 |
| options_json | jsonb null | 选项 |
| answer_json | jsonb | 答案 |
| explanation | text | 解析 |
| status | text | 题目状态 |
| created_at | timestamptz | 创建时间 |
| updated_at | timestamptz | 更新时间 |

索引：

```sql
CREATE INDEX idx_questions_status ON questions(status, created_at);
CREATE INDEX idx_questions_chunk ON questions(chunk_id);
CREATE INDEX idx_questions_type ON questions(question_type);
```

### JSON 字段约定

`chunks.source_json` 只保存来源追溯需要的最小结构：

```json
{
  "section_path": ["第一章", "第一节"],
  "pages": [1, 2],
  "blocks": [10, 11]
}
```

`blocks` 是 `parsed.json` 中可回查的 block 序号或 ID。表格、坐标、图片等解析细节保留在 `parsed.json` 文件中。本期每道题只关联一个主要 chunk，不处理跨 chunk 来源。

`questions.answer_json` 按题型保存最小答案结构：

```json
{ "answer": "A" }
{ "answers": ["A", "C"] }
{ "answer": true }
```

## 状态

### 文档状态

```text
uploaded
parsing
parsed
chunking
chunked
generating
generated
```

### 题目状态

```text
draft
ready
```

`ready` 表示题目已进入题库查询范围。

## 进程内处理队列

后台处理保存在内存中，由 `quizbank` 进程内的 worker 执行。队列只服务于当前进程，不提供独立查询 API，不保存到数据库。

处理类型：

```text
parse_document
build_chunks
generate_questions
```

进程内状态只用于 worker 内部调度：

```text
queued
running
```

内存结构：

```text
ProcessingQueue
Semaphore(parse)
Semaphore(llm)
```

推荐并发：

```toml
[worker]
max_concurrent_documents = 10

[limits]
parse_concurrency = 2
llm_concurrency = 1
```

后台处理只在当前进程内有效。服务重启后不恢复进程内队列，而是根据 `documents.status` 重建待处理队列：

- `uploaded`：入队解析。
- `parsing`：视为上次解析中断，重新入队解析。
- `parsed`：入队切片。
- `chunking`：视为上次切片中断，先清理该文档旧 chunks 和 questions，再重新切片。
- `chunked`：等待用户触发生成。
- `generating`：视为上次生成中断，等待用户重新触发生成。
- `generated`：不入队。

每个后台处理最多尝试 3 次，包含首次执行。每次失败写入服务日志，日志至少包含 `document_id`、处理类型、尝试次数和错误摘要。3 次仍失败后不再自动重试，文档保留在当前阶段状态；用户可重新触发对应处理，或重启服务后按上述状态恢复规则重新处理。

## 主流程

### 上传和解析

```text
上传文档
  -> 计算 SHA-256
  -> 如 documents 已存在则直接返回已有文档
  -> 保存到 data/docs/origins/{document_id}
  -> 写 documents，status = uploaded
  -> 入队解析
  -> Marker 解析
  -> 保存 parsed.json 和 content.md
  -> 更新 documents，status = parsed
  -> 入队切片
```

### 切片

```text
读取 parsed.json / content.md
  -> 更新 documents，status = chunking
  -> 按章节和语义切片
  -> 写 chunks
  -> 更新 documents，status = chunked
```

### 生成题目

```text
选择文档
  -> 更新 documents，status = generating
  -> 入队生成
  -> 按 chunk 批量调用 Ollama
  -> 写 questions，status = ready
  -> 更新 documents，status = generated
```

生成约束：

- 生成依据限定为当前 chunk。
- 每道题保存 `chunk_id`，来源文本和定位从 `chunks` 读取。
- chunk 缺少可考内容时返回跳过原因。
- 同一文档重复生成时，先删除该文档旧 questions，再重新生成。
题库查询读取 `status = ready` 的题目。

## API 草案

```text
POST   /api/documents
GET    /api/documents
GET    /api/documents/{id}
DELETE /api/documents/{id}
GET    /api/documents/{id}/chunks
POST   /api/documents/{id}/parse
POST   /api/documents/{id}/generate

GET    /api/questions
GET    /api/questions/{id}
```

最小契约：

- `POST /api/documents` 使用 multipart 文件上传，字段名为 `file`。返回 `document_id`、`file_name`、`status`。重复上传相同文件时返回已有文档，不重复写入。
- `GET /api/documents` 支持按 `status` 分页查询。
- `GET /api/documents/{id}` 返回文档状态和基础信息。处理进度只通过文档状态观察。
- `DELETE /api/documents/{id}` 删除文档、原文文件、解析文件、chunks 和 questions。
- `POST /api/documents/{id}/parse` 触发解析，返回文档状态。
- `POST /api/documents/{id}/generate` 触发生成；若已有 questions，先删除旧题后重建。
- `GET /api/questions` 支持按 `document_id`、`question_type`、`status` 和分页参数查询。
- API 错误统一返回 `error.code` 和 `error.message`。

## 配置草案

```toml
[server]
bind = "0.0.0.0:8080"

[database]
url = "postgres://quizbank:quizbank@postgres:5432/quizbank"
max_connections = 10

[storage]
data_dir = "/app/data"

[parser]
base_url = "http://marker:8000"
timeout_seconds = 600

[llm]
base_url = "http://ollama:11434/v1"
api_key = "ollama"
model = "qwen3:8b"
timeout_seconds = 300

[processing]
document_concurrency = 10
preprocess_concurrency = 2
generation_concurrency = 1
```

## 部署草案

```text
services:
  quizbank:
    image: quizbank

  postgres:
    image: postgres

  marker:
    image: ghcr.io/zoranner/marker-api:2.0.0-r1

  ollama:
    image: ollama/ollama
```

该 Compose 只引用镜像，不承担构建职责。Marker 使用已发布的 `ghcr.io/zoranner/marker-api:2.0.0-r1`；题库镜像由本仓库的 `v*` tag 发布工作流构建，`v0.1.0` 对应 `ghcr.io/zoranner/quizbank:0.1.0`，提供 `linux/amd64` 和 `linux/arm64`，并在同一 GitHub Release 附带对应平台的离线镜像文件。首次版本 tag 发布前，题库镜像尚不存在。PostgreSQL 数据目录映射到 `./data/`；Marker 缓存、题库文件和 Ollama 模型目录分别映射到 `./app/marker`、`./app/quizbank`、`./app/ollama`。这些均为相对路径 bind mount，不使用 Docker 命名卷。默认 Compose 不启动 `full` profile 中的 Ollama；执行题目生成前需显式启动该 profile 或配置其他兼容模型服务。

## 验收清单

- 上传同一个文件两次，第二次返回已有文档。
- 上传修改后的文件，生成新的 `document_id`。
- 用真实 PDF、PPT、扫描件完成解析、切片和生成。
- Marker 或 Ollama 失败时最多尝试 3 次，包含首次执行，并写入服务日志。
- 服务重启后能根据 `documents.status` 重建待处理队列。
- 同一文档重复生成时删除旧题后重建。
- `GET /api/questions` 支持分页、按文档过滤和按题型过滤。
- 每道题能回查来源 chunk、页码和原文片段。

## 当前结论

推荐方案：

```text
Rust + Axum + PostgreSQL + 本地文件存储 + Marker sidecar + Ollama
```

数据库保持三张业务表，后台处理放在进程内队列，文件路径按固定规则推导。不保留独立后台处理资源，不引入生成批次模型。
