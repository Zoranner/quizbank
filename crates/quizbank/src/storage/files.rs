use std::path::PathBuf;

use sha2::{Digest, Sha256};
use tokio::fs;

#[derive(Debug, Clone)]
pub struct LocalFileStorage {
    data_dir: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FileStorageError {
    #[error("invalid document id: {0}")]
    InvalidDocumentId(String),
    #[error("io error: {0}")]
    Io(String),
}

impl From<std::io::Error> for FileStorageError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

impl LocalFileStorage {
    pub fn new(data_dir: PathBuf) -> Self {
        Self { data_dir }
    }

    pub fn origin_path(&self, document_id: &str) -> PathBuf {
        self.data_dir.join("docs").join("origins").join(document_id)
    }

    pub fn parsed_dir(&self, document_id: &str) -> PathBuf {
        self.data_dir.join("docs").join("parsed").join(document_id)
    }

    pub fn parsed_json_path(&self, document_id: &str) -> PathBuf {
        self.parsed_dir(document_id).join("parsed.json")
    }

    pub fn content_markdown_path(&self, document_id: &str) -> PathBuf {
        self.parsed_dir(document_id).join("content.md")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    pub fn validate_document_id(&self, document_id: &str) -> Result<(), FileStorageError> {
        validate_document_id(document_id)
    }

    pub async fn save_origin_bytes(&self, bytes: &[u8]) -> Result<SavedOrigin, FileStorageError> {
        let document_id = sha256_hex(bytes);
        self.save_origin_bytes_with_id(&document_id, bytes).await
    }

    pub async fn save_origin_bytes_with_id(
        &self,
        document_id: &str,
        bytes: &[u8],
    ) -> Result<SavedOrigin, FileStorageError> {
        self.validate_document_id(document_id)?;

        let origins_dir = self.data_dir.join("docs").join("origins");
        fs::create_dir_all(&origins_dir).await?;

        let temp_path = origins_dir.join(format!("{document_id}.{}.tmp", uuid::Uuid::new_v4()));
        let final_path = self.origin_path(document_id);

        fs::write(&temp_path, bytes).await?;
        if fs::try_exists(&final_path).await? {
            fs::remove_file(&temp_path).await?;
        } else {
            fs::rename(&temp_path, &final_path).await?;
        }

        Ok(SavedOrigin {
            document_id: document_id.to_owned(),
            path: final_path,
        })
    }

    pub async fn save_parsed_outputs(
        &self,
        document_id: &str,
        parsed_json: &[u8],
        markdown: &str,
    ) -> Result<(), FileStorageError> {
        self.validate_document_id(document_id)?;

        let parsed_dir = self.parsed_dir(document_id);
        fs::create_dir_all(&parsed_dir).await?;
        fs::write(self.parsed_json_path(document_id), parsed_json).await?;
        fs::write(self.content_markdown_path(document_id), markdown).await?;

        Ok(())
    }

    pub async fn read_origin_bytes(&self, document_id: &str) -> Result<Vec<u8>, FileStorageError> {
        self.validate_document_id(document_id)?;

        Ok(fs::read(self.origin_path(document_id)).await?)
    }

    pub async fn read_content_markdown(
        &self,
        document_id: &str,
    ) -> Result<String, FileStorageError> {
        self.validate_document_id(document_id)?;

        Ok(fs::read_to_string(self.content_markdown_path(document_id)).await?)
    }

    pub async fn delete_document_files(&self, document_id: &str) -> Result<(), FileStorageError> {
        self.validate_document_id(document_id)?;

        remove_file_if_exists(self.origin_path(document_id)).await?;
        remove_dir_if_exists(self.parsed_dir(document_id)).await?;

        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedOrigin {
    pub document_id: String,
    pub path: PathBuf,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    hex::encode(digest)
}

pub fn validate_document_id(document_id: &str) -> Result<(), FileStorageError> {
    let is_sha256_hex = document_id.len() == 64
        && document_id
            .chars()
            .all(|ch| ch.is_ascii_hexdigit() && !ch.is_ascii_uppercase());

    if is_sha256_hex {
        Ok(())
    } else {
        Err(FileStorageError::InvalidDocumentId(document_id.to_owned()))
    }
}

async fn remove_file_if_exists(path: PathBuf) -> Result<(), FileStorageError> {
    match fs::remove_file(path).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

async fn remove_dir_if_exists(path: PathBuf) -> Result<(), FileStorageError> {
    match fs::remove_dir_all(path).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    const DOC_ID: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn document_paths_are_derived_only_from_document_id() {
        let store = LocalFileStorage::new(PathBuf::from("data"));

        assert_eq!(
            store.origin_path(DOC_ID),
            PathBuf::from("data/docs/origins").join(DOC_ID)
        );
        assert_eq!(
            store.parsed_json_path(DOC_ID),
            PathBuf::from("data/docs/parsed")
                .join(DOC_ID)
                .join("parsed.json")
        );
        assert_eq!(
            store.content_markdown_path(DOC_ID),
            PathBuf::from("data/docs/parsed")
                .join(DOC_ID)
                .join("content.md")
        );
        assert_eq!(store.logs_dir(), PathBuf::from("data/logs"));
    }

    #[test]
    fn sha256_hex_matches_document_id_rule() {
        assert_eq!(
            sha256_hex(b"quiz-bank"),
            "0a42b2443ec463791e15c8d16e9af5823d38d1bd2a1018e954b213c48baa41f8"
        );
    }

    #[tokio::test]
    async fn save_origin_bytes_with_id_uses_document_id_as_final_path() {
        let data_dir =
            std::env::temp_dir().join(format!("quizbank-file-test-{}", uuid::Uuid::new_v4()));
        let store = LocalFileStorage::new(data_dir.clone());
        let document_id = sha256_hex(b"same-content");

        let saved = store
            .save_origin_bytes_with_id(&document_id, b"same-content")
            .await
            .expect("origin should be saved");

        assert_eq!(saved.document_id, document_id);
        assert_eq!(saved.path, store.origin_path(&document_id));
        assert!(store.origin_path(&document_id).exists());

        std::fs::remove_dir_all(data_dir).expect("temp dir should be removed");
    }

    #[test]
    fn rejects_invalid_document_id_for_paths() {
        let store = LocalFileStorage::new(PathBuf::from("data"));

        assert!(store.validate_document_id("../escape").is_err());
        assert!(store.validate_document_id("abc").is_err());
        assert!(store.validate_document_id(DOC_ID).is_ok());
    }
}
