use anyhow::{anyhow, Result};
use chrono::{DateTime, Local, Utc};
use log::{debug, error, info, warn};
use rusqlite::{params, Connection, OptionalExtension};
use rusqlite_migration::{Error as MigrationError, MigrationDefinitionError, Migrations, M};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::AppHandle;
use tauri_specta::Event;

/// Database migrations for transcription history.
/// Each migration is applied in order. The library tracks which migrations
/// have been applied using SQLite's user_version pragma.
///
/// Note: For users upgrading from tauri-plugin-sql, migrate_from_tauri_plugin_sql()
/// converts the old _sqlx_migrations table tracking to the user_version pragma,
/// ensuring migrations don't re-run on existing databases.
static MIGRATIONS: &[M] = &[
    M::up(
        "CREATE TABLE IF NOT EXISTS transcription_history (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            file_name TEXT NOT NULL,
            timestamp INTEGER NOT NULL,
            saved BOOLEAN NOT NULL DEFAULT 0,
            title TEXT NOT NULL,
            transcription_text TEXT NOT NULL
        );",
    ),
    M::up("ALTER TABLE transcription_history ADD COLUMN post_processed_text TEXT;"),
    M::up("ALTER TABLE transcription_history ADD COLUMN post_process_prompt TEXT;"),
    M::up("ALTER TABLE transcription_history ADD COLUMN post_process_requested BOOLEAN NOT NULL DEFAULT 0;"),
    M::up("ALTER TABLE transcription_history ADD COLUMN model_name TEXT;"),
];

#[derive(Clone, Debug, Serialize, Deserialize, Type)]
pub struct PaginatedHistory {
    pub entries: Vec<HistoryEntry>,
    pub has_more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type, tauri_specta::Event)]
#[serde(tag = "action")]
pub enum HistoryUpdatePayload {
    #[serde(rename = "added")]
    Added { entry: HistoryEntry },
    #[serde(rename = "updated")]
    Updated { entry: HistoryEntry },
    #[serde(rename = "deleted")]
    Deleted { id: i64 },
    #[serde(rename = "toggled")]
    Toggled { id: i64 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct HistoryEntry {
    pub id: i64,
    pub file_name: String,
    pub timestamp: i64,
    pub saved: bool,
    pub title: String,
    pub transcription_text: String,
    pub post_processed_text: Option<String>,
    pub post_process_prompt: Option<String>,
    pub post_process_requested: bool,
}

pub struct HistoryManager {
    app_handle: AppHandle,
    recordings_dir: PathBuf,
    recording_roots: Mutex<RecordingRoots>,
    conn: Mutex<Connection>,
}

/// Explicit recording locations survive preference changes without moving WAVs
/// or changing the history schema. The registry is independent of frontend types.
struct RecordingRoots {
    path: PathBuf,
    roots: Vec<PathBuf>,
    load_error: Option<String>,
}

impl RecordingRoots {
    fn load(path: PathBuf, initial_roots: &[PathBuf]) -> Self {
        let (mut roots, load_error) = match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<Vec<PathBuf>>(&bytes) {
                Ok(roots) => (roots, None),
                Err(error) => (Vec::new(), Some(error.to_string())),
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (Vec::new(), None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        };
        roots.retain(|root| root.is_absolute());
        for root in initial_roots {
            if root.is_absolute() && !roots.contains(root) {
                roots.push(root.clone());
            }
        }
        if let Some(error) = &load_error {
            warn!("Cannot read recording directory registry; preserving it unchanged: {error}");
        }
        Self {
            path,
            roots,
            load_error,
        }
    }

    fn remember(&mut self, directories: &[PathBuf]) -> Result<()> {
        if let Some(error) = &self.load_error {
            return Err(anyhow!(
                "Cannot update recording directory registry: {error}"
            ));
        }
        let mut roots = self.roots.clone();
        for directory in directories {
            if !directory.is_absolute() {
                return Err(anyhow!("Recording directory must be absolute"));
            }
            if !roots.contains(directory) {
                roots.push(directory.clone());
            }
        }
        let parent = self
            .path
            .parent()
            .ok_or_else(|| anyhow!("Invalid registry path"))?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer(&mut temporary, &roots)?;
        temporary.as_file().sync_all()?;
        temporary.persist(&self.path).map_err(|error| error.error)?;
        self.roots = roots;
        Ok(())
    }
}

fn validate_recording_filename(file_name: &str) -> Result<()> {
    if file_name.is_empty()
        || file_name == "."
        || file_name == ".."
        || file_name.contains(['/', '\\', ':'])
        || file_name.chars().any(char::is_control)
        || file_name.ends_with('.')
        || file_name.ends_with(' ')
        || Path::new(file_name).components().count() != 1
        || !Path::new(file_name)
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("wav"))
    {
        return Err(anyhow!("Invalid recording file name"));
    }
    Ok(())
}

fn remove_recording(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(anyhow!("Failed to delete the recording: {error}")),
    }
}

fn find_recording_in_roots(roots: &[PathBuf], file_name: &str) -> Result<Option<PathBuf>> {
    validate_recording_filename(file_name)?;
    let mut found = None;
    for root in roots {
        let root = match root.canonicalize() {
            Ok(root) => root,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                debug!("Recording directory is unavailable: {error}");
                continue;
            }
        };
        let candidate = root.join(file_name);
        let metadata = match fs::symlink_metadata(&candidate) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(anyhow!("Recording must be a regular file"));
        }
        let canonical = candidate.canonicalize()?;
        if canonical.parent() != Some(root.as_path()) {
            return Err(anyhow!("Recording path escapes its directory"));
        }
        if found
            .as_ref()
            .is_some_and(|previous| previous != &canonical)
        {
            return Err(anyhow!(
                "Recording filename exists in more than one directory"
            ));
        }
        found = Some(canonical);
    }
    Ok(found)
}

impl HistoryManager {
    pub fn new(app_handle: &AppHandle) -> Result<Self> {
        // Create recordings directory in app data dir
        let app_data_dir = crate::portable::app_data_dir(app_handle)?;
        let recordings_dir = app_data_dir.join("recordings");
        let db_path = app_data_dir.join("history.db");

        // Ensure recordings directory exists
        if !recordings_dir.exists() {
            fs::create_dir_all(&recordings_dir)?;
            debug!("Created recordings directory: {:?}", recordings_dir);
        }
        let recordings_dir = recordings_dir.canonicalize()?;
        let custom = crate::settings::get_settings(app_handle)
            .custom_recordings_directory
            .map(PathBuf::from)
            .filter(|path| path.is_absolute());
        let mut initial_roots = vec![recordings_dir.clone()];
        if let Some(custom) = custom {
            initial_roots.push(custom.canonicalize().unwrap_or(custom));
        }
        let recording_roots =
            RecordingRoots::load(app_data_dir.join("recording-roots.json"), &initial_roots);

        // Open the connection once and run migrations on it
        let conn = Self::init_database(&db_path)?;

        let manager = Self {
            app_handle: app_handle.clone(),
            recordings_dir,
            recording_roots: Mutex::new(recording_roots),
            conn: Mutex::new(conn),
        };

        Ok(manager)
    }

    fn init_database(db_path: &PathBuf) -> Result<Connection> {
        match Self::try_open_and_migrate(db_path) {
            Ok(conn) => Ok(conn),
            Err(err) => {
                // If the DB was written by a newer app version (schema ahead of current
                // migrations), rusqlite_migration returns DatabaseTooFarAhead. Rather than
                // panicking and bricking dev runs on an older checkout, rename the file
                // aside and start fresh. User data is preserved in the backup.
                if Self::is_database_too_far_ahead(&err) {
                    let backup_path = Self::quarantine_database(db_path)?;
                    warn!(
                        "History database is from a newer app version. \
                         Moved to {:?} and creating a fresh database. \
                         Restore manually if needed.",
                        backup_path
                    );
                    return Self::try_open_and_migrate(db_path);
                }
                Err(err)
            }
        }
    }

    fn try_open_and_migrate(db_path: &PathBuf) -> Result<Connection> {
        info!("Initializing database at {:?}", db_path);

        let mut conn = Connection::open(db_path)?;
        // Overwrite deleted transcripts instead of leaving them in free pages.
        conn.execute_batch("PRAGMA secure_delete = ON;")?;

        // Handle migration from tauri-plugin-sql to rusqlite_migration
        // tauri-plugin-sql used _sqlx_migrations table, rusqlite_migration uses user_version pragma
        Self::migrate_from_tauri_plugin_sql_static(&conn)?;

        // Create migrations object and run to latest version
        let migrations = Migrations::new(MIGRATIONS.to_vec());

        // Validate migrations in debug builds
        #[cfg(debug_assertions)]
        migrations.validate().expect("Invalid migrations");

        // Get current version before migration
        let version_before: i32 =
            conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        debug!("Database version before migration: {}", version_before);

        // Apply any pending migrations
        migrations.to_latest(&mut conn)?;

        // Get version after migration
        let version_after: i32 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;

        if version_after > version_before {
            info!(
                "Database migrated from version {} to {}",
                version_before, version_after
            );
        } else {
            debug!("Database already at latest version {}", version_after);
        }

        Ok(conn)
    }

    fn is_database_too_far_ahead(err: &anyhow::Error) -> bool {
        err.downcast_ref::<MigrationError>().is_some_and(|e| {
            matches!(
                e,
                MigrationError::MigrationDefinition(MigrationDefinitionError::DatabaseTooFarAhead)
            )
        })
    }

    /// Rename the existing DB to a timestamped backup beside it and return the new path.
    /// Also moves any SQLite sidecar files (-wal, -shm) so the next open starts truly fresh.
    fn quarantine_database(db_path: &PathBuf) -> Result<PathBuf> {
        let timestamp = Utc::now().format("%Y%m%d-%H%M%S");
        let file_name = db_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("history.db");
        let backup_name = format!("{}.too-far-ahead-{}.bak", file_name, timestamp);
        let backup_path = db_path.with_file_name(backup_name);

        fs::rename(db_path, &backup_path)
            .map_err(|e| anyhow!("Failed to quarantine database {:?}: {}", db_path, e))?;

        for suffix in ["-wal", "-shm"] {
            let sidecar = db_path.with_extension(format!(
                "{}{}",
                db_path.extension().and_then(|e| e.to_str()).unwrap_or("db"),
                suffix
            ));
            if sidecar.exists() {
                let sidecar_backup = backup_path.with_extension(format!(
                    "{}{}",
                    backup_path
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("bak"),
                    suffix
                ));
                if let Err(e) = fs::rename(&sidecar, &sidecar_backup) {
                    warn!("Failed to move sidecar {:?}: {}", sidecar, e);
                }
            }
        }

        Ok(backup_path)
    }

    /// Migrate from tauri-plugin-sql's migration tracking to rusqlite_migration's.
    /// tauri-plugin-sql used a _sqlx_migrations table, while rusqlite_migration uses
    /// SQLite's user_version pragma. This function checks if the old system was in use
    /// and sets the user_version accordingly so migrations don't re-run.
    fn migrate_from_tauri_plugin_sql_static(conn: &Connection) -> Result<()> {
        // Check if the old _sqlx_migrations table exists
        let has_sqlx_migrations: bool = conn
            .query_row(
                "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type='table' AND name='_sqlx_migrations'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(false);

        if !has_sqlx_migrations {
            return Ok(());
        }

        // Check current user_version
        let current_version: i32 =
            conn.pragma_query_value(None, "user_version", |row| row.get(0))?;

        if current_version > 0 {
            // Already migrated to rusqlite_migration system
            return Ok(());
        }

        // Get the highest version from the old migrations table
        let old_version: i32 = conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM _sqlx_migrations WHERE success = 1",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);

        if old_version > 0 {
            info!(
                "Migrating from tauri-plugin-sql (version {}) to rusqlite_migration",
                old_version
            );

            // Set user_version to match the old migration state
            conn.pragma_update(None, "user_version", old_version)?;

            // Optionally drop the old migrations table (keeping it doesn't hurt)
            // conn.execute("DROP TABLE IF EXISTS _sqlx_migrations", [])?;

            info!(
                "Migration tracking converted: user_version set to {}",
                old_version
            );
        }

        Ok(())
    }

    fn get_connection(&self) -> Result<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|e| anyhow!("Failed to lock database connection: {}", e))
    }

    fn map_history_entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryEntry> {
        Ok(HistoryEntry {
            id: row.get("id")?,
            file_name: row.get("file_name")?,
            timestamp: row.get("timestamp")?,
            saved: row.get("saved")?,
            title: row.get("title")?,
            transcription_text: row.get("transcription_text")?,
            post_processed_text: row.get("post_processed_text")?,
            post_process_prompt: row.get("post_process_prompt")?,
            post_process_requested: row.get("post_process_requested")?,
        })
    }

    pub fn recordings_dir(&self) -> PathBuf {
        let custom = crate::settings::get_settings(&self.app_handle)
            .custom_recordings_directory
            .map(PathBuf::from)
            .filter(|path| path.is_absolute());
        let directory = custom
            .map(|path| path.canonicalize().unwrap_or(path))
            .unwrap_or_else(|| self.recordings_dir.clone());
        let mut registry = self
            .recording_roots
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        // This runs only once for a new imported setting, never on repeated reads.
        if !registry.roots.contains(&directory) {
            if let Err(error) = registry.remember(std::slice::from_ref(&directory)) {
                warn!("Cannot persist the recording directory; retaining it for this session: {error}");
                registry.roots.push(directory.clone());
            }
        }
        directory
    }

    /// Validate and remember a newly selected location before changing settings.
    pub fn prepare_recordings_directory(&self, directory: Option<&Path>) -> Result<PathBuf> {
        let directory = match directory {
            Some(path) => path.canonicalize()?,
            None => self.recordings_dir.clone(),
        };
        if !directory.is_dir() {
            return Err(anyhow!("Recording directory does not exist"));
        }
        // A reversible probe catches read-only/full locations before saving the preference.
        let probe = tempfile::Builder::new()
            .prefix(".phonara-write-test-")
            .tempfile_in(&directory)?;
        drop(probe);
        let previous = self.recordings_dir();
        self.recording_roots
            .lock()
            .map_err(|_| anyhow!("Recording directory registry lock poisoned"))?
            .remember(&[previous, directory.clone()])?;
        Ok(directory)
    }

    fn known_recording_roots(&self) -> Vec<PathBuf> {
        let _ = self.recordings_dir();
        self.recording_roots
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .roots
            .clone()
    }

    /// Save a new history entry to the database.
    /// Audio is normally saved first; a missing audio reference is allowed so
    /// storage failures never discard an otherwise successful transcription.
    pub fn save_entry(
        &self,
        file_name: String,
        transcription_text: String,
        post_process_requested: bool,
        post_processed_text: Option<String>,
        post_process_prompt: Option<String>,
    ) -> Result<HistoryEntry> {
        validate_recording_filename(&file_name)?;
        let timestamp = Utc::now().timestamp();
        let title = self.format_timestamp_title(timestamp);

        // Scope the connection guard so it is released before cleanup_old_entries acquires it
        let entry = {
            let conn = self.get_connection()?;
            conn.execute(
                "INSERT INTO transcription_history (
                file_name,
                timestamp,
                saved,
                title,
                transcription_text,
                post_processed_text,
                post_process_prompt,
                post_process_requested
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    &file_name,
                    timestamp,
                    false,
                    &title,
                    &transcription_text,
                    &post_processed_text,
                    &post_process_prompt,
                    post_process_requested,
                ],
            )?;

            HistoryEntry {
                id: conn.last_insert_rowid(),
                file_name,
                timestamp,
                saved: false,
                title,
                transcription_text,
                post_processed_text,
                post_process_prompt,
                post_process_requested,
            }
        };

        debug!("Saved history entry with id {}", entry.id);

        // The entry is saved: a failed cleanup is retried after the next one.
        if let Err(error) = self.cleanup_old_entries() {
            error!("Failed to clean up old history entries: {error}");
        }

        // Emit typed event for real-time frontend updates
        if let Err(e) = (HistoryUpdatePayload::Added {
            entry: entry.clone(),
        })
        .emit(&self.app_handle)
        {
            error!("Failed to emit history-updated event: {}", e);
        }

        Ok(entry)
    }

    /// Update an existing history entry with new transcription results (used by retry).
    pub fn update_transcription(
        &self,
        id: i64,
        transcription_text: String,
        post_processed_text: Option<String>,
        post_process_prompt: Option<String>,
    ) -> Result<HistoryEntry> {
        let conn = self.get_connection()?;
        let updated = conn.execute(
            "UPDATE transcription_history
             SET transcription_text = ?1,
                 post_processed_text = ?2,
                 post_process_prompt = ?3
             WHERE id = ?4",
            params![
                transcription_text,
                post_processed_text,
                post_process_prompt,
                id
            ],
        )?;

        if updated == 0 {
            return Err(anyhow!("History entry {} not found", id));
        }

        let entry = conn
            .query_row(
                "SELECT id, file_name, timestamp, saved, title, transcription_text, post_processed_text, post_process_prompt, post_process_requested
                 FROM transcription_history WHERE id = ?1",
                params![id],
                Self::map_history_entry,
            )?;

        debug!("Updated transcription for history entry {}", id);

        if let Err(e) = (HistoryUpdatePayload::Updated {
            entry: entry.clone(),
        })
        .emit(&self.app_handle)
        {
            error!("Failed to emit history-updated event: {}", e);
        }

        Ok(entry)
    }

    pub fn cleanup_old_entries(&self) -> Result<()> {
        let retention_period = crate::settings::get_recording_retention_period(&self.app_handle);

        match retention_period {
            crate::settings::RecordingRetentionPeriod::Never => {
                // Don't delete anything
                Ok(())
            }
            crate::settings::RecordingRetentionPeriod::PreserveLimit => {
                // Use the old count-based logic with history_limit
                let limit = crate::settings::get_history_limit(&self.app_handle);
                self.cleanup_by_count(limit)
            }
            _ => {
                // Use time-based logic
                self.cleanup_by_time(retention_period)
            }
        }
    }

    fn delete_entries_and_files(&self, entries: &[(i64, String)]) -> Result<usize> {
        if entries.is_empty() {
            return Ok(0);
        }

        let roots = self.known_recording_roots();
        let deleted_ids = {
            let conn = self.get_connection()?;
            Self::delete_entries_and_files_with_conn(&conn, &roots, entries)?
        };

        for id in &deleted_ids {
            if let Err(e) = (HistoryUpdatePayload::Deleted { id: *id }).emit(&self.app_handle) {
                error!("Failed to emit history-updated event: {}", e);
            }
        }

        Ok(deleted_ids.len())
    }

    fn delete_entries_and_files_with_conn(
        conn: &Connection,
        recording_roots: &[PathBuf],
        entries: &[(i64, String)],
    ) -> Result<Vec<i64>> {
        let mut deleted_ids = Vec::new();

        for (id, file_name) in entries {
            match find_recording_in_roots(recording_roots, file_name) {
                Ok(Some(file_path)) => {
                    if let Err(error) = remove_recording(&file_path) {
                        // Keep the entry so that the next cleanup tries again.
                        error!("{error}");
                        continue;
                    }
                }
                Ok(None) => {}
                Err(error) => warn!("Skipping unsafe or ambiguous recording deletion: {error}"),
            }
            let deleted = conn.execute(
                "DELETE FROM transcription_history WHERE id = ?1",
                params![id],
            )?;
            if deleted > 0 {
                deleted_ids.push(*id);
            }
        }

        Ok(deleted_ids)
    }

    fn cleanup_by_count(&self, limit: usize) -> Result<()> {
        // Use OFFSET to fetch only the entries that exceed the limit,
        // avoiding loading all entries into memory.
        let entries_to_delete: Vec<(i64, String)> = {
            let conn = self.get_connection()?;
            let mut stmt = conn.prepare(
                // Tie-break on the monotonic id so recordings sharing the same
                // 1-second timestamp are evicted oldest-first deterministically
                // (plain `timestamp DESC` leaves same-second ties unspecified).
                "SELECT id, file_name FROM transcription_history
                 WHERE saved = 0
                 ORDER BY timestamp DESC, id DESC
                 LIMIT -1 OFFSET ?1",
            )?;

            let rows = stmt.query_map(params![limit as i64], |row| {
                Ok((row.get::<_, i64>("id")?, row.get::<_, String>("file_name")?))
            })?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };

        if !entries_to_delete.is_empty() {
            let deleted_count = self.delete_entries_and_files(&entries_to_delete)?;
            if deleted_count > 0 {
                debug!("Cleaned up {} old history entries by count", deleted_count);
            }
        }

        Ok(())
    }

    fn cleanup_by_time(
        &self,
        retention_period: crate::settings::RecordingRetentionPeriod,
    ) -> Result<()> {
        // Calculate cutoff timestamp (current time minus retention period)
        let now = Utc::now().timestamp();
        let cutoff_timestamp = match retention_period {
            crate::settings::RecordingRetentionPeriod::Days3 => now - (3 * 24 * 60 * 60), // 3 days in seconds
            crate::settings::RecordingRetentionPeriod::Weeks2 => now - (2 * 7 * 24 * 60 * 60), // 2 weeks in seconds
            crate::settings::RecordingRetentionPeriod::Months3 => now - (3 * 30 * 24 * 60 * 60), // 3 months in seconds (approximate)
            _ => unreachable!("Should not reach here"),
        };

        // Scope the connection guard so it is released before delete_entries_and_files acquires it
        let entries_to_delete: Vec<(i64, String)> = {
            let conn = self.get_connection()?;
            let mut stmt = conn.prepare(
                "SELECT id, file_name FROM transcription_history WHERE saved = 0 AND timestamp < ?1",
            )?;

            let rows = stmt.query_map(params![cutoff_timestamp], |row| {
                Ok((row.get::<_, i64>("id")?, row.get::<_, String>("file_name")?))
            })?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };

        let deleted_count = self.delete_entries_and_files(&entries_to_delete)?;

        if deleted_count > 0 {
            debug!(
                "Cleaned up {} old history entries based on retention period",
                deleted_count
            );
        }

        Ok(())
    }

    pub async fn get_history_entries(
        &self,
        cursor: Option<i64>,
        limit: Option<usize>,
    ) -> Result<PaginatedHistory> {
        let conn = self.get_connection()?;
        let limit = limit.map(|l| l.min(100));

        let mut entries: Vec<HistoryEntry> = match (cursor, limit) {
            (Some(cursor_id), Some(lim)) => {
                let fetch_count = (lim + 1) as i64;
                let mut stmt = conn.prepare(
                    "SELECT id, file_name, timestamp, saved, title, transcription_text, post_processed_text, post_process_prompt, post_process_requested
                     FROM transcription_history
                     WHERE id < ?1
                     ORDER BY id DESC
                     LIMIT ?2",
                )?;
                let result = stmt
                    .query_map(params![cursor_id, fetch_count], Self::map_history_entry)?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                result
            }
            (None, Some(lim)) => {
                let fetch_count = (lim + 1) as i64;
                let mut stmt = conn.prepare(
                    "SELECT id, file_name, timestamp, saved, title, transcription_text, post_processed_text, post_process_prompt, post_process_requested
                     FROM transcription_history
                     ORDER BY id DESC
                     LIMIT ?1",
                )?;
                let result = stmt
                    .query_map(params![fetch_count], Self::map_history_entry)?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                result
            }
            (_, None) => {
                let mut stmt = conn.prepare(
                    "SELECT id, file_name, timestamp, saved, title, transcription_text, post_processed_text, post_process_prompt, post_process_requested
                     FROM transcription_history
                     ORDER BY id DESC",
                )?;
                let result = stmt
                    .query_map([], Self::map_history_entry)?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                result
            }
        };

        let has_more = limit.is_some_and(|lim| entries.len() > lim);
        if has_more {
            entries.pop();
        }

        Ok(PaginatedHistory { entries, has_more })
    }

    #[cfg(test)]
    fn get_latest_entry_with_conn(conn: &Connection) -> Result<Option<HistoryEntry>> {
        let mut stmt = conn.prepare(
            "SELECT
                id,
                file_name,
                timestamp,
                saved,
                title,
                transcription_text,
                post_processed_text,
                post_process_prompt,
                post_process_requested
             FROM transcription_history
             ORDER BY timestamp DESC
             LIMIT 1",
        )?;

        let entry = stmt.query_row([], Self::map_history_entry).optional()?;
        Ok(entry)
    }

    /// Get the latest entry with non-empty transcription text.
    pub fn get_latest_completed_entry(&self) -> Result<Option<HistoryEntry>> {
        let conn = self.get_connection()?;
        Self::get_latest_completed_entry_with_conn(&conn)
    }

    fn get_latest_completed_entry_with_conn(conn: &Connection) -> Result<Option<HistoryEntry>> {
        let mut stmt = conn.prepare(
            "SELECT
                id,
                file_name,
                timestamp,
                saved,
                title,
                transcription_text,
                post_processed_text,
                post_process_prompt,
                post_process_requested
             FROM transcription_history
             WHERE transcription_text != ''
             ORDER BY timestamp DESC
             LIMIT 1",
        )?;

        let entry = stmt.query_row([], Self::map_history_entry).optional()?;
        Ok(entry)
    }

    pub async fn toggle_saved_status(&self, id: i64) -> Result<()> {
        let conn = self.get_connection()?;

        // Get current saved status
        let current_saved: bool = conn.query_row(
            "SELECT saved FROM transcription_history WHERE id = ?1",
            params![id],
            |row| row.get("saved"),
        )?;

        let new_saved = !current_saved;

        conn.execute(
            "UPDATE transcription_history SET saved = ?1 WHERE id = ?2",
            params![new_saved, id],
        )?;

        debug!("Toggled saved status for entry {}: {}", id, new_saved);

        // Emit history updated event
        if let Err(e) = (HistoryUpdatePayload::Toggled { id }).emit(&self.app_handle) {
            error!("Failed to emit history-updated event: {}", e);
        }

        Ok(())
    }

    pub fn get_audio_file_path(&self, file_name: &str) -> Result<PathBuf> {
        find_recording_in_roots(&self.known_recording_roots(), file_name)?
            .ok_or_else(|| anyhow!("Audio file not found"))
    }

    pub async fn get_entry_by_id(&self, id: i64) -> Result<Option<HistoryEntry>> {
        let conn = self.get_connection()?;
        let mut stmt = conn.prepare(
            "SELECT
                id,
                file_name,
                timestamp,
                saved,
                title,
                transcription_text,
                post_processed_text,
                post_process_prompt,
                post_process_requested
             FROM transcription_history
             WHERE id = ?1",
        )?;

        let entry = stmt.query_row([id], Self::map_history_entry).optional()?;

        Ok(entry)
    }

    pub async fn delete_entry(&self, id: i64) -> Result<()> {
        // Look up the file name and delete the audio file before taking the connection lock
        // for the DELETE query, to avoid holding the lock during file I/O.
        let file_name_opt: Option<String> = {
            let conn = self.get_connection()?;
            conn.query_row(
                "SELECT file_name FROM transcription_history WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?
        };

        if let Some(file_path) = file_name_opt
            .as_deref()
            .and_then(|file_name| self.get_audio_file_path(file_name).ok())
        {
            // Keep the entry: without it the recording could no longer be found.
            remove_recording(&file_path)?;
        }

        // Delete from database
        {
            let conn = self.get_connection()?;
            conn.execute(
                "DELETE FROM transcription_history WHERE id = ?1",
                params![id],
            )?;
        }

        debug!("Deleted history entry with id: {}", id);

        // Emit history updated event
        if let Err(e) = (HistoryUpdatePayload::Deleted { id }).emit(&self.app_handle) {
            error!("Failed to emit history-updated event: {}", e);
        }

        Ok(())
    }

    fn format_timestamp_title(&self, timestamp: i64) -> String {
        if let Some(utc_datetime) = DateTime::from_timestamp(timestamp, 0) {
            // Convert UTC to local timezone
            let local_datetime = utc_datetime.with_timezone(&Local);
            local_datetime.format("%B %e, %Y - %l:%M%p").to_string()
        } else {
            format!("Recording {}", timestamp)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::{params, Connection};

    fn setup_conn() -> Connection {
        let conn = Connection::open_in_memory().expect("open in-memory db");
        conn.execute_batch(
            "CREATE TABLE transcription_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                file_name TEXT NOT NULL,
                timestamp INTEGER NOT NULL,
                saved BOOLEAN NOT NULL DEFAULT 0,
                title TEXT NOT NULL,
                transcription_text TEXT NOT NULL,
                post_processed_text TEXT,
                post_process_prompt TEXT,
                post_process_requested BOOLEAN NOT NULL DEFAULT 0,
                model_name TEXT
            );",
        )
        .expect("create transcription_history table");
        conn
    }

    fn insert_entry(conn: &Connection, timestamp: i64, text: &str, post_processed: Option<&str>) {
        conn.execute(
            "INSERT INTO transcription_history (
                file_name,
                timestamp,
                saved,
                title,
                transcription_text,
                post_processed_text,
                post_process_prompt,
                post_process_requested
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                format!("phonara-{}.wav", timestamp),
                timestamp,
                false,
                format!("Recording {}", timestamp),
                text,
                post_processed,
                Option::<String>::None,
                false,
            ],
        )
        .expect("insert history entry");
    }

    #[test]
    fn get_latest_entry_returns_none_when_empty() {
        let conn = setup_conn();
        let entry = HistoryManager::get_latest_entry_with_conn(&conn).expect("fetch latest entry");
        assert!(entry.is_none());
    }

    #[test]
    fn get_latest_entry_returns_newest_entry() {
        let conn = setup_conn();
        insert_entry(&conn, 100, "first", None);
        insert_entry(&conn, 200, "second", Some("processed"));

        let entry = HistoryManager::get_latest_entry_with_conn(&conn)
            .expect("fetch latest entry")
            .expect("entry exists");

        assert_eq!(entry.timestamp, 200);
        assert_eq!(entry.transcription_text, "second");
        assert_eq!(entry.post_processed_text.as_deref(), Some("processed"));
    }

    #[test]
    fn get_latest_completed_entry_skips_empty_entries() {
        let conn = setup_conn();
        insert_entry(&conn, 100, "completed", None);
        insert_entry(&conn, 200, "", None);

        let entry = HistoryManager::get_latest_completed_entry_with_conn(&conn)
            .expect("fetch latest completed entry")
            .expect("completed entry exists");

        assert_eq!(entry.timestamp, 100);
        assert_eq!(entry.transcription_text, "completed");
    }

    #[test]
    fn retention_cleanup_reports_db_deletions_when_audio_files_are_missing() {
        let temp_dir = tempfile::tempdir().expect("create temp dir");
        let conn = setup_conn();
        insert_entry(&conn, 100, "first", None);
        insert_entry(&conn, 200, "second", None);

        let entries = vec![
            (1, "phonara-100.wav".to_string()),
            (2, "phonara-200.wav".to_string()),
        ];
        let deleted = HistoryManager::delete_entries_and_files_with_conn(
            &conn,
            &[temp_dir.path().to_path_buf()],
            &entries,
        )
        .expect("delete entries");

        assert_eq!(deleted, vec![1, 2]);
        let remaining: i64 = conn
            .query_row("SELECT COUNT(*) FROM transcription_history", [], |row| {
                row.get(0)
            })
            .expect("count rows");
        assert_eq!(remaining, 0);
    }

    #[test]
    fn retention_cleanup_deletes_existing_audio_files() {
        let temp_dir = tempfile::tempdir().expect("create temp dir");
        let conn = setup_conn();
        insert_entry(&conn, 100, "first", None);
        let recording = temp_dir.path().join("phonara-100.wav");
        fs::write(&recording, b"audio").expect("write recording");

        let deleted = HistoryManager::delete_entries_and_files_with_conn(
            &conn,
            &[temp_dir.path().to_path_buf()],
            &[(1, "phonara-100.wav".to_string())],
        )
        .expect("delete entry");

        assert_eq!(deleted, vec![1]);
        assert!(!recording.exists());
    }

    #[test]
    fn a_recording_that_cannot_be_deleted_is_an_error_but_a_missing_one_is_not() {
        let recordings = tempfile::tempdir().expect("create temp dir");
        // A directory cannot be removed as a file, on any platform.
        assert!(remove_recording(recordings.path()).is_err());
        assert!(remove_recording(&recordings.path().join("missing.wav")).is_ok());
    }

    #[test]
    fn deleted_transcripts_do_not_stay_in_the_database_file() {
        let directory = tempfile::tempdir().expect("create temp dir");
        let path = directory.path().join("history.db");
        let conn = HistoryManager::try_open_and_migrate(&path).expect("open the database");
        insert_entry(&conn, 100, "private-dictation-marker", None);
        conn.execute("DELETE FROM transcription_history", [])
            .expect("delete the entry");
        drop(conn);
        let bytes = fs::read(&path).expect("read the database");
        assert!(!bytes
            .windows(b"private-dictation-marker".len())
            .any(|window| window == b"private-dictation-marker"));
    }

    #[test]
    fn recording_roots_survive_directory_changes_and_restart_without_moving_audio() {
        let directory = tempfile::tempdir().expect("create test directories");
        let default = directory.path().join("default");
        let first = directory.path().join("first");
        let second = directory.path().join("second");
        for path in [&default, &first, &second] {
            fs::create_dir(path).expect("create recording root");
        }
        let default = default.canonicalize().expect("resolve default root");
        let first = first.canonicalize().expect("resolve first root");
        let second = second.canonicalize().expect("resolve second root");
        let registry_path = directory.path().join("recording-roots.json");
        let mut registry =
            RecordingRoots::load(registry_path.clone(), std::slice::from_ref(&default));
        fs::write(default.join("phonara-default.wav"), b"default audio")
            .expect("write old default recording");

        registry
            .remember(std::slice::from_ref(&first))
            .expect("select first root");
        fs::write(first.join("phonara-first.wav"), b"first audio").expect("write first recording");
        registry
            .remember(std::slice::from_ref(&second))
            .expect("select second root");
        fs::write(second.join("phonara-second.wav"), b"second audio")
            .expect("write second recording");
        let reloaded = RecordingRoots::load(registry_path, &[default.clone(), second.clone()]);

        for (root, name, audio) in [
            (&default, "phonara-default.wav", b"default audio".as_slice()),
            (&first, "phonara-first.wav", b"first audio".as_slice()),
            (&second, "phonara-second.wav", b"second audio".as_slice()),
        ] {
            let found = find_recording_in_roots(&reloaded.roots, name)
                .expect("resolve historical audio")
                .expect("historical recording remains present");
            assert_eq!(found, root.join(name));
            assert_eq!(fs::read(found).expect("read preserved recording"), audio);
        }
        assert_eq!(
            fs::read_dir(&first).expect("list first directory").count(),
            1
        );
        assert_eq!(
            fs::read_dir(&second)
                .expect("list second directory")
                .count(),
            1
        );
    }

    #[test]
    fn cleanup_finds_recordings_in_previous_directories() {
        let directory = tempfile::tempdir().expect("create recording directory");
        let previous = directory.path().join("previous");
        let current = directory.path().join("current");
        fs::create_dir(&previous).expect("create previous root");
        fs::create_dir(&current).expect("create current root");
        fs::write(previous.join("phonara-100.wav"), b"old recording")
            .expect("write previous audio");
        fs::write(current.join("phonara-200.wav"), b"current recording")
            .expect("write current audio");
        let conn = setup_conn();
        insert_entry(&conn, 100, "first", None);
        insert_entry(&conn, 200, "second", None);

        let deleted = HistoryManager::delete_entries_and_files_with_conn(
            &conn,
            &[previous.clone(), current.clone()],
            &[(1, "phonara-100.wav".into()), (2, "phonara-200.wav".into())],
        )
        .expect("clean up both recording locations");

        assert_eq!(deleted, vec![1, 2]);
        assert!(!previous.join("phonara-100.wav").exists());
        assert!(!current.join("phonara-200.wav").exists());
    }

    #[test]
    fn recording_lookup_and_cleanup_reject_path_traversal() {
        let directory = tempfile::tempdir().expect("create test directory");
        let root = directory.path().join("recordings");
        fs::create_dir(&root).expect("create recording root");
        let outside = directory.path().join("outside.wav");
        fs::write(&outside, b"unrelated audio").expect("write unrelated file");
        for name in [
            "",
            ".",
            "..",
            "../outside.wav",
            "..\\outside.wav",
            "/outside.wav",
            "C:\\outside.wav",
            "recording.wav:stream",
            "nested/recording.wav",
            "secrets.txt",
        ] {
            assert!(
                find_recording_in_roots(std::slice::from_ref(&root), name).is_err(),
                "unsafe filename: {name}"
            );
        }
        let conn = setup_conn();
        insert_entry(&conn, 100, "first", None);
        HistoryManager::delete_entries_and_files_with_conn(
            &conn,
            &[root],
            &[(1, "../outside.wav".into())],
        )
        .expect("remove unsafe history reference without deleting unrelated files");
        assert_eq!(
            fs::read(outside).expect("read unrelated file"),
            b"unrelated audio"
        );
    }

    #[test]
    fn ambiguous_legacy_names_never_delete_an_arbitrary_recording() {
        let first = tempfile::tempdir().expect("create first recording directory");
        let second = tempfile::tempdir().expect("create second recording directory");
        let name = "phonara-100.wav";
        fs::write(first.path().join(name), b"first").expect("write first audio");
        fs::write(second.path().join(name), b"second").expect("write second audio");
        let roots = [first.path().to_path_buf(), second.path().to_path_buf()];
        assert!(find_recording_in_roots(&roots, name).is_err());
        let conn = setup_conn();
        insert_entry(&conn, 100, "first", None);

        HistoryManager::delete_entries_and_files_with_conn(&conn, &roots, &[(1, name.into())])
            .expect("remove ambiguous history reference without deleting either file");

        assert_eq!(
            fs::read(first.path().join(name)).expect("first audio remains"),
            b"first"
        );
        assert_eq!(
            fs::read(second.path().join(name)).expect("second audio remains"),
            b"second"
        );
    }

    #[test]
    fn corrupted_recording_registry_is_preserved() {
        let directory = tempfile::tempdir().expect("create recording directory");
        let path = directory.path().join("recording-roots.json");
        let corrupt = b"{broken registry";
        fs::write(&path, corrupt).expect("write corrupt registry");
        let mut registry = RecordingRoots::load(path.clone(), &[directory.path().to_path_buf()]);

        assert!(registry.remember(&[]).is_err());
        assert_eq!(fs::read(path).expect("read original registry"), corrupt);
    }

    #[cfg(unix)]
    #[test]
    fn recording_lookup_and_cleanup_never_follow_file_symlinks() {
        let directory = tempfile::tempdir().expect("create test directory");
        let root = directory.path().join("recordings");
        fs::create_dir(&root).expect("create root");
        let outside = directory.path().join("outside.wav");
        fs::write(&outside, b"unrelated audio").expect("write unrelated file");
        std::os::unix::fs::symlink(&outside, root.join("phonara-100.wav"))
            .expect("create escaping symlink");
        assert!(find_recording_in_roots(std::slice::from_ref(&root), "phonara-100.wav").is_err());
        let conn = setup_conn();
        insert_entry(&conn, 100, "first", None);

        HistoryManager::delete_entries_and_files_with_conn(
            &conn,
            &[root],
            &[(1, "phonara-100.wav".into())],
        )
        .expect("remove unsafe history reference");
        assert_eq!(
            fs::read(outside).expect("unrelated audio remains"),
            b"unrelated audio"
        );
    }
}
