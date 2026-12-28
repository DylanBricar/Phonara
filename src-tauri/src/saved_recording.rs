//! Files that hold the audio of a dictation until history owns them.

use log::warn;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static MISSING_RECORDING_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static RECORDING_SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub(crate) fn history_recording_name(saved_file_name: Option<String>) -> String {
    saved_file_name.unwrap_or_else(|| {
        format!(
            "phonara-missing-{}-{}-{}.wav",
            chrono::Utc::now().timestamp_micros(),
            std::process::id(),
            MISSING_RECORDING_SEQUENCE.fetch_add(1, Ordering::Relaxed),
        )
    })
}

/// Save a recording under an unused name. `save_wav_file` atomically claims each
/// candidate so concurrent tasks and older files cannot overwrite one another.
pub(crate) fn save_recording(
    recordings_dir: &Path,
    samples: &[f32],
    timestamp_millis: i64,
) -> anyhow::Result<String> {
    loop {
        let sequence = RECORDING_SEQUENCE
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |sequence| {
                sequence.checked_add(1)
            })
            .map_err(|_| anyhow::anyhow!("No unused recording filename available"))?;
        let file_name = format!(
            "phonara-{timestamp_millis}-{}-{sequence}.wav",
            std::process::id(),
        );
        match crate::audio_toolkit::save_wav_file(recordings_dir.join(&file_name), samples) {
            Ok(()) => return Ok(file_name),
            Err(error)
                if error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|error| error.kind() == std::io::ErrorKind::AlreadyExists) => {}
            Err(error) => return Err(error),
        }
    }
}

/// Audio written to disk that no history entry references yet. Dropping it
/// deletes the file, so a cancelled dictation leaves nothing behind.
pub(crate) struct UnsavedRecording {
    path: Option<PathBuf>,
    file_name: String,
    is_verified: bool,
}

impl UnsavedRecording {
    pub(crate) fn new(recordings_dir: &Path, file_name: String, is_verified: bool) -> Self {
        Self {
            path: Some(recordings_dir.join(&file_name)),
            file_name,
            is_verified,
        }
    }

    /// Hand the file over to history and return the name to store there. Audio
    /// that failed verification is only worth keeping when there is no text.
    pub(crate) fn into_history_name(mut self, has_transcription: bool) -> String {
        if has_transcription && !self.is_verified {
            return history_recording_name(None);
        }
        self.path = None;
        std::mem::take(&mut self.file_name)
    }
}

impl Drop for UnsavedRecording {
    fn drop(&mut self) {
        let Some(path) = self.path.take() else {
            return;
        };
        if let Err(error) = std::fs::remove_file(&path) {
            warn!("Failed to delete a discarded recording: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;

    #[test]
    fn a_cancelled_recording_is_deleted() {
        let directory = tempfile::tempdir().expect("create recording directory");
        for is_verified in [true, false] {
            let path = directory.path().join("cancelled.wav");
            std::fs::write(&path, b"audio").expect("write recording");
            drop(UnsavedRecording::new(
                directory.path(),
                "cancelled.wav".to_string(),
                is_verified,
            ));
            assert!(!path.exists());
        }
    }

    #[test]
    fn doubtful_audio_is_kept_only_when_the_transcription_failed() {
        let directory = tempfile::tempdir().expect("create recording directory");
        let path = directory.path().join("dictation.wav");
        for (is_verified, has_transcription, kept) in [
            (true, true, true),
            (true, false, true),
            (false, true, false),
            (false, false, true),
        ] {
            std::fs::write(&path, b"audio").expect("write recording");
            let name =
                UnsavedRecording::new(directory.path(), "dictation.wav".to_string(), is_verified)
                    .into_history_name(has_transcription);
            assert_eq!(path.exists(), kept);
            assert_eq!(name == "dictation.wav", kept);
        }
    }

    #[test]
    fn saving_recording_preserves_legacy_audio_and_history_filename() {
        let directory = tempfile::tempdir().expect("create recording directory");
        let existing = directory.path().join("phonara-123.wav");
        std::fs::write(&existing, b"existing audio").expect("write existing recording");

        let name = save_recording(directory.path(), &[0.25, -0.25], 123)
            .expect("save a different recording");

        assert_ne!(name, "phonara-123.wav");
        assert_eq!(
            std::fs::read(existing).expect("read original"),
            b"existing audio"
        );
        crate::audio_toolkit::verify_wav_file(directory.path().join(name), 2)
            .expect("new recording remains readable using its history filename");
    }

    #[test]
    fn concurrent_recordings_with_the_same_timestamp_keep_distinct_audio() {
        let directory = tempfile::tempdir().expect("create recording directory");
        let barrier = Arc::new(std::sync::Barrier::new(8));
        let handles = (1..=8)
            .map(|sample_count| {
                let recordings_dir = directory.path().to_path_buf();
                let barrier = Arc::clone(&barrier);
                thread::spawn(move || {
                    let samples = vec![sample_count as f32 / 16.0; sample_count];
                    barrier.wait();
                    let name = save_recording(&recordings_dir, &samples, 123)
                        .expect("save simultaneous recording");
                    (name, sample_count)
                })
            })
            .collect::<Vec<_>>();
        let recordings = handles
            .into_iter()
            .map(|handle| handle.join().expect("recording thread"))
            .collect::<Vec<_>>();
        let names = recordings
            .iter()
            .map(|(name, _)| name)
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(names.len(), 8);
        for (name, sample_count) in recordings {
            let path = directory.path().join(name);
            crate::audio_toolkit::verify_wav_file(&path, sample_count)
                .expect("recording keeps its own samples");
            let samples = crate::audio_toolkit::read_wav_samples(path).expect("read saved audio");
            assert!(samples.iter().all(|sample| {
                (sample - sample_count as f32 / 16.0).abs() < 1.0 / i16::MAX as f32
            }));
        }
    }

    #[test]
    fn recording_io_error_returns_without_retrying() {
        let directory = tempfile::tempdir().expect("create recording directory");
        assert!(save_recording(&directory.path().join("missing"), &[0.25], 123).is_err());
    }

    #[test]
    fn recording_names_remain_distinct_after_changing_directories() {
        let first = tempfile::tempdir().expect("create first recording directory");
        let second = tempfile::tempdir().expect("create second recording directory");
        let first_name = save_recording(first.path(), &[0.25], 123).expect("save first audio");
        let second_name = save_recording(second.path(), &[0.5], 123).expect("save second audio");

        assert_ne!(first_name, second_name);
        assert!(first.path().join(first_name).is_file());
        assert!(second.path().join(second_name).is_file());
    }

    #[test]
    fn missing_audio_still_has_a_distinct_history_reference() {
        let existing = "phonara-123.wav".to_string();
        assert_eq!(history_recording_name(Some(existing.clone())), existing);
        let first = history_recording_name(None);
        let second = history_recording_name(None);
        assert_ne!(first, second);
        assert!(first.starts_with("phonara-missing-"));
        assert!(first.ends_with(".wav"));
        assert_eq!(std::path::Path::new(&first).components().count(), 1);
    }
}
