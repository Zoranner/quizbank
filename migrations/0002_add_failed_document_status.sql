ALTER TABLE documents DROP CONSTRAINT IF EXISTS ck_documents_status;

ALTER TABLE documents
  ADD CONSTRAINT ck_documents_status CHECK (
    status IN ('uploaded', 'parsing', 'parsed', 'chunking', 'chunked', 'generating', 'generated', 'failed')
  );
