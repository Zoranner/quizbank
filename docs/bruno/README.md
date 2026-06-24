# Bruno 接口文档

本目录是 quiz-bank 的 Bruno collection。Bruno 可以直接打开 `docs/bruno` 作为集合目录。

## 使用方式

1. 启动服务，默认地址为 `http://localhost:8080`。
2. 在 Bruno 中打开 `docs/bruno`。
3. 选择 `Development` 环境。
4. 先执行 `Health / Health Check`。
5. 执行 `Documents / Upload Document`，成功后会把响应中的 `document_id` 写入运行时变量 `documentId`。
6. 使用 `Documents / Get Document`、`Documents / List Document Chunks`、`Documents / Generate Questions` 和 `Questions` 分组继续调试。

## 变量

- `baseUrl`：服务地址，默认 `http://localhost:8080`。
- `documentId`：文档 ID。上传请求成功后会写入运行时变量；也可以在 `Development` 环境中手动填写。
- `questionId`：题目 ID，需要查询题目列表后手动填写。
- `documentStatus`：文档状态过滤值，默认 `chunked`。
- `questionStatus`：题目状态过滤值，默认 `ready`。
- `questionType`：题型过滤值，默认 `single_choice`。
- `page`、`pageSize`：分页参数。

## 覆盖接口

- `GET /health`
- `POST /api/documents`
- `GET /api/documents`
- `GET /api/documents/{document_id}`
- `DELETE /api/documents/{document_id}`
- `GET /api/documents/{document_id}/chunks`
- `POST /api/documents/{document_id}/parse`
- `POST /api/documents/{document_id}/generate`
- `GET /api/questions`
- `GET /api/questions/{question_id}`

上传请求使用 `files/sample.md` 作为默认 multipart 文件。真实 PDF、PPT 或扫描件需要在 Bruno UI 中替换 `file` 字段。
