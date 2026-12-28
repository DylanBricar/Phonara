//! Unpacks the archive of a directory-based model.

use super::ModelManager;
use anyhow::Result;
use flate2::read::GzDecoder;
use hf_hub::api::tokio::CancellationToken;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tar::Archive;
use tauri::Emitter;

/// Marks a model as being extracted until it is dropped, on every exit path.
struct ExtractionMark {
    extracting: Arc<Mutex<HashSet<String>>>,
    model_id: String,
}

impl ExtractionMark {
    fn new(extracting: &Arc<Mutex<HashSet<String>>>, model_id: &str) -> Self {
        extracting
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(model_id.to_string());
        Self {
            extracting: extracting.clone(),
            model_id: model_id.to_string(),
        }
    }
}

impl Drop for ExtractionMark {
    fn drop(&mut self) {
        self.extracting
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&self.model_id);
    }
}

struct ModelArchive {
    archive: PathBuf,
    temporary: PathBuf,
    destination: PathBuf,
}

impl ModelArchive {
    /// Returns `false` when cancelled before the model was put in place.
    fn install(&self, cancel_token: &CancellationToken) -> io::Result<bool> {
        let result = self.unpack_and_move(cancel_token);
        if self.temporary.exists() {
            let _ = fs::remove_dir_all(&self.temporary);
        }
        // Otherwise the archive is still good: cancelled, or a model file is locked.
        if matches!(result, Ok(true)) {
            let _ = fs::remove_file(&self.archive);
        }
        result
    }

    fn unpack_and_move(&self, cancel_token: &CancellationToken) -> io::Result<bool> {
        if self.temporary.exists() {
            fs::remove_dir_all(&self.temporary)?;
        }
        fs::create_dir_all(&self.temporary)?;
        self.unpack()?;
        if cancel_token.is_cancelled() {
            return Ok(false);
        }
        let source = model_root(&self.temporary)?;
        if self.destination.exists() {
            fs::remove_dir_all(&self.destination)?;
        }
        fs::rename(source, &self.destination)?;
        Ok(true)
    }
}

impl ModelArchive {
    fn unpack(&self) -> io::Result<()> {
        let archive = File::open(&self.archive)?;
        let result = Archive::new(GzDecoder::new(archive)).unpack(&self.temporary);
        // Never resume from a broken archive (issue #858). When only space is
        // missing it is fine, so a retry does not download it again.
        if let Err(error) = &result {
            if error.kind() != io::ErrorKind::StorageFull {
                let _ = fs::remove_file(&self.archive);
            }
        }
        result
    }
}

/// The archive's only top-level directory, or the extraction directory itself.
fn model_root(extracted: &Path) -> io::Result<PathBuf> {
    let directories: Vec<_> = fs::read_dir(extracted)?
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .collect();
    Ok(match directories.as_slice() {
        [only] => only.path(),
        _ => extracted.to_path_buf(),
    })
}

impl ModelManager {
    /// Returns `false` when the download was cancelled during extraction.
    pub(super) async fn extract_model(
        &self,
        model_id: &str,
        filename: &str,
        archive: &Path,
        cancel_token: &CancellationToken,
    ) -> Result<bool> {
        let mark = ExtractionMark::new(&self.extracting_models, model_id);
        let _ = self.app_handle.emit("model-extraction-started", model_id);
        let job = ModelArchive {
            archive: archive.to_path_buf(),
            temporary: self.models_dir.join(format!("{filename}.extracting")),
            destination: self.models_dir.join(filename),
        };
        let token = cancel_token.clone();
        let result = tokio::task::spawn_blocking(move || job.install(&token))
            .await
            .map_err(io::Error::other)
            .and_then(|installed| installed);
        drop(mark);

        match result {
            Ok(installed) => {
                if installed {
                    let _ = self.app_handle.emit("model-extraction-completed", model_id);
                }
                Ok(installed)
            }
            Err(error) => {
                let message = format!("Failed to extract archive: {error}");
                let _ = self.app_handle.emit(
                    "model-extraction-failed",
                    serde_json::json!({ "model_id": model_id, "error": message }),
                );
                Err(anyhow::anyhow!(message))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::GzEncoder, Compression};

    fn write_archive(path: &Path, entries: &[(&str, &[u8])]) {
        let mut builder = tar::Builder::new(GzEncoder::new(
            File::create(path).unwrap(),
            Compression::fast(),
        ));
        for (name, content) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(content.len() as u64);
            header.set_mode(0o644);
            builder.append_data(&mut header, name, *content).unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap();
    }

    fn job(root: &Path) -> ModelArchive {
        ModelArchive {
            archive: root.join("model.partial"),
            temporary: root.join("model.extracting"),
            destination: root.join("model"),
        }
    }

    #[test]
    fn a_nested_model_directory_becomes_the_model() {
        let root = tempfile::tempdir().unwrap();
        let job = job(root.path());
        write_archive(&job.archive, &[("nested/model.onnx", b"weights")]);

        assert!(job.install(&CancellationToken::new()).unwrap());

        let model = job.destination.join("model.onnx");
        assert_eq!(fs::read(model).unwrap(), b"weights");
        assert!(!job.archive.exists());
        assert!(!job.temporary.exists());
    }

    #[test]
    fn a_broken_archive_is_removed_and_the_installed_model_kept() {
        let root = tempfile::tempdir().unwrap();
        let job = job(root.path());
        fs::write(&job.archive, b"not an archive").unwrap();
        fs::create_dir(&job.destination).unwrap();

        assert!(job.install(&CancellationToken::new()).is_err());

        assert!(!job.archive.exists());
        assert!(!job.temporary.exists());
        assert!(job.destination.exists());
    }

    #[test]
    fn an_archive_is_kept_when_the_model_cannot_be_put_in_place() {
        let root = tempfile::tempdir().unwrap();
        let mut job = job(root.path());
        job.destination = root.path().join("missing/model");
        write_archive(&job.archive, &[("nested/model.onnx", b"weights")]);

        assert!(job.install(&CancellationToken::new()).is_err());

        assert!(job.archive.exists());
        assert!(!job.temporary.exists());
    }

    #[test]
    fn cancelling_keeps_the_archive_and_installs_nothing() {
        let root = tempfile::tempdir().unwrap();
        let job = job(root.path());
        write_archive(&job.archive, &[("nested/model.onnx", b"weights")]);
        let token = CancellationToken::new();
        token.cancel();

        assert!(!job.install(&token).unwrap());

        assert!(job.archive.exists());
        assert!(!job.temporary.exists());
        assert!(!job.destination.exists());
    }

    #[test]
    fn the_extraction_mark_is_cleared_when_dropped() {
        let extracting = Arc::new(Mutex::new(HashSet::new()));
        let mark = ExtractionMark::new(&extracting, "model");
        assert!(extracting.lock().unwrap().contains("model"));
        drop(mark);
        assert!(extracting.lock().unwrap().is_empty());
    }
}
