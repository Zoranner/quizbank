# Bruno 接口文档

本目录是 quiz-bank 的 Bruno collection。Bruno 可以直接打开 `docs/bruno` 作为集合目录。

## 使用方式

1. 启动服务，默认地址为 `http://localhost:8080`。
2. 在 Bruno 中打开 `docs/bruno`。
3. 选择 `Development` 环境。
4. 先执行 `健康检查 / 健康检查`。
5. 执行 `文档管理 / 上传文档`，成功后会把响应中的 `document_id` 写入运行时变量 `documentId`。
6. 使用 `文档管理 / 查询文档详情`、`文档管理 / 查询文档切片`、`文档管理 / 生成题目` 和 `题目管理` 分组继续调试。

## 变量

- `baseUrl`：服务地址，默认 `http://localhost:8080`。
- `documentId`：文档 ID。上传请求成功后会写入运行时变量；也可以在请求地址里直接填写。
- `questionId`：题目 ID，需要查询题目列表后在请求地址里直接填写。

分页和过滤参数写在各请求的 query 参数里。需要临时调整页码、页大小、状态或题型时，直接改对应请求，不改环境变量。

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
