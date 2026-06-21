CREATE EXTENSION IF NOT EXISTS pgcrypto;

CREATE TABLE documents (
  id char(64) PRIMARY KEY,
  file_name text NOT NULL,
  status text NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT ck_documents_id_sha256 CHECK (id ~ '^[0-9a-f]{64}$'),
  CONSTRAINT ck_documents_status CHECK (
    status IN ('uploaded', 'parsing', 'parsed', 'chunking', 'chunked', 'generating', 'generated', 'failed')
  )
);

CREATE TABLE chunks (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  document_id char(64) NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
  chunk_index int NOT NULL,
  content text NOT NULL,
  source_json jsonb NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT uq_chunks_document_index UNIQUE (document_id, chunk_index)
);

CREATE TABLE questions (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  chunk_id uuid NOT NULL REFERENCES chunks(id) ON DELETE CASCADE,
  question_type text NOT NULL,
  stem text NOT NULL,
  options_json jsonb NULL,
  answer_json jsonb NOT NULL,
  explanation text NOT NULL,
  status text NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT ck_questions_status CHECK (status IN ('draft', 'ready'))
);

CREATE INDEX idx_documents_updated_at ON documents(updated_at DESC);
CREATE INDEX idx_documents_status ON documents(status);
CREATE INDEX idx_chunks_document ON chunks(document_id);
CREATE INDEX idx_questions_status ON questions(status, created_at);
CREATE INDEX idx_questions_chunk ON questions(chunk_id);
CREATE INDEX idx_questions_type ON questions(question_type);
