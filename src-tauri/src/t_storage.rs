/**
 * Database storage, backup, and restore operations.
 * Handles custom DB storage directory, migration, backup/restore of library databases.
 * project: Lap
 * author:  julyx10
 * date:    2026-01-15
 */
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use zip::ZipWriter;
use zip::read::ZipArchive;
use zip::write::FileOptions;

use crate::t_config::{self, AppConfig, LibraryState};

pub mod projections;
pub mod catalogue;

static DB_MIGRATION_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

// Both operations claim this flag. Only an actual migration closes the query gate.
static BACKUP_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

struct BackupGuard;

impl BackupGuard {
    fn acquire() -> Result<Self, String> {
        BACKUP_IN_PROGRESS.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "A catalogue backup, restore or migration is already in progress.".to_string())?;
        Ok(Self)
    }
}

impl Drop for BackupGuard {
    fn drop(&mut self) {
        BACKUP_IN_PROGRESS.store(false, Ordering::Release);
    }
}

pub(crate) struct DbMigrationGuard { _exclusive: BackupGuard }

impl DbMigrationGuard {
    pub(crate) fn acquire() -> Result<Self, String> {
        let exclusive = BackupGuard::acquire()?;
        DB_MIGRATION_IN_PROGRESS.store(true, Ordering::SeqCst);
        Ok(Self { _exclusive: exclusive })
    }
}

#[test]
fn backup_allows_queries_and_excludes_catalogue_operations() {
    let backup = BackupGuard::acquire().unwrap();
    assert!(!is_db_migration_in_progress());
    assert!(BackupGuard::acquire().is_err());
    assert!(DbMigrationGuard::acquire().is_err());
    drop(backup);
    let migration = DbMigrationGuard::acquire().unwrap();
    assert!(is_db_migration_in_progress());
    assert!(BackupGuard::acquire().is_err());
    drop(migration);
    assert!(!is_db_migration_in_progress());
}

impl Drop for DbMigrationGuard {
    fn drop(&mut self) {
        DB_MIGRATION_IN_PROGRESS.store(false, Ordering::SeqCst);
    }
}

fn get_db_storage_dir_from_config(config: &AppConfig) -> Result<PathBuf, String> {
    if let Some(dir) = config.db_storage_dir.as_deref() {
        let path = PathBuf::from(dir);
        fs::create_dir_all(&path)
            .map_err(|e| format!("Failed to create database storage directory: {}", e))?;
        Ok(path)
    } else {
        t_config::get_libraries_dir()
    }
}

fn get_library_db_path_from_config(config: &AppConfig, library_id: &str) -> Result<String, String> {
    let db_dir = get_db_storage_dir_from_config(config)?;
    Ok(db_dir
        .join(format!("{}.db", library_id))
        .to_string_lossy()
        .into_owned())
}

pub fn get_db_storage_dir() -> Result<String, String> {
    let config = t_config::load_app_config()?;
    get_db_storage_dir_from_config(&config).map(|p| p.to_string_lossy().into_owned())
}

pub fn is_using_custom_db_storage() -> Result<bool, String> {
    let config = t_config::load_app_config()?;
    Ok(config.db_storage_dir.is_some())
}

pub fn is_db_migration_in_progress() -> bool {
    DB_MIGRATION_IN_PROGRESS.load(Ordering::SeqCst)
}

/// Get the database file path for a library
pub fn get_library_db_path(library_id: &str) -> Result<String, String> {
    if is_db_migration_in_progress() {
        return Err("Database storage migration is in progress.".to_string());
    }
    let config = t_config::load_app_config()?;
    get_library_db_path_from_config(&config, library_id)
}

/// Get the current library's database file path
pub fn get_current_db_path() -> Result<String, String> {
    if let Some(error) = catalogue::startup_error() { return Err(error); }
    if is_db_migration_in_progress() {
        return Err("Database storage migration is in progress.".to_string());
    }
    t_config::resolved_db_path()
}

pub(crate) fn resolve_current_db(config: &AppConfig) -> Result<String, String> {
    if !config.libraries.iter().any(|lib| lib.id == config.current_library_id) {
        return Err("The existing photo catalogue is not registered.".into());
    }
    get_library_db_path_from_config(config, &config.current_library_id)
}

#[test]
fn resolve_current_catalogue_rejects_unregistered_id() {
    let mut config = AppConfig::default();
    config.current_library_id = "missing".into();
    assert!(resolve_current_db(&config).is_err());
}

fn reserve_snapshot(source: &Path, target: &Path) -> Result<rusqlite::Connection, String> {
    // Keep exclusive access until the configuration points to the verified snapshots.
    let db = rusqlite::Connection::open_with_flags(source, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(|e| e.to_string())?;
    db.busy_timeout(Duration::from_secs(5)).map_err(|e| e.to_string())?;
    db.execute_batch("PRAGMA locking_mode=EXCLUSIVE; BEGIN EXCLUSIVE; COMMIT;").map_err(|e| e.to_string())?;
    let busy: i64 = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if busy != 0 { return Err("Catalogue checkpoint is busy".into()); }
    for ext in ["db-wal", "db-shm", "db-journal"] {
        if target.with_extension(ext).try_exists().map_err(|e| e.to_string())? {
            return Err(format!("Destination has existing SQLite files: {}", target.display()));
        }
    }
    let file = fs::OpenOptions::new().write(true).create_new(true).open(target)
        .map_err(|e| format!("Cannot reserve {}: {e}", target.display()))?;
    let result = (|| {
        db.execute("VACUUM INTO ?1", [target.to_string_lossy().as_ref()]).map_err(|e| e.to_string())?;
        let copy = rusqlite::Connection::open_with_flags(target, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
        let integrity: String = copy.query_row("PRAGMA quick_check", [], |r| r.get(0)).map_err(|e| e.to_string())?;
        if integrity != "ok" { return Err(format!("Snapshot failed integrity check: {integrity}")); }
        file.sync_all().map_err(|e| e.to_string())
    })();
    drop(file);
    if let Err(error) = result { let _ = fs::remove_file(target); return Err(error); }
    Ok(db)
}

pub(crate) fn relocate_storage(dir: Option<&str>) -> Result<String, String> {
    crate::t_utils::wait_for_folder_sync();
    crate::t_sqlite::drain_connections()?;
    let config = t_config::load_app_config()?;
    let current = fs::canonicalize(get_db_storage_dir_from_config(&config)?).map_err(|e| e.to_string())?;
    let target = match dir { Some(dir) => PathBuf::from(dir), None => t_config::get_libraries_dir()? };
    fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    let target = fs::canonicalize(target).map_err(|e| e.to_string())?;
    let path = target.to_string_lossy().into_owned();
    let mut copies = Vec::new();
    let result = (|| {
        if current != target {
            for lib in &config.libraries {
                let name = format!("{}.db", lib.id);
                let source = current.join(&name);
                let dest = target.join(&name);
                if !source.try_exists().map_err(|e| e.to_string())? {
                    if lib.id == config.current_library_id || dest.try_exists().map_err(|e| e.to_string())? {
                        return Err(format!("Missing source catalogue: {}", source.display()));
                    }
                    continue;
                }
                let lock = reserve_snapshot(&source, &dest)?;
                copies.push((source, dest, lock));
            }
        }
        t_config::update_app_config(|latest| {
            if !copies.is_empty() && !latest.previous_storage_roots.contains(&current) {
                latest.previous_storage_roots.push(current.clone());
            }
            latest.db_storage_dir = dir.map(|_| path.clone());
            Ok(())
        })
    })();
    if let Err(error) = result {
        for (_, dest, _) in copies { let _ = fs::remove_file(dest); }
        return Err(error);
    }
    for (source, _, lock) in copies {
        drop(lock);
        let previous = source.with_extension(format!("db.previous-{}", uuid::Uuid::new_v4()));
        fs::rename(&source, &previous).map_err(|e| format!("Catalogue moved to {path}, but preserving {} failed: {e}", source.display()))?;
    }
    Ok(path)
}

#[test]
fn migration_snapshot_preserves_wal_and_refuses_existing_target() {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    fs::create_dir(&dir).unwrap();
    let source = dir.join("source.db");
    let dest = dir.join("dest.db");
    let db = rusqlite::Connection::open(&source).unwrap();
    db.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE photos(id); INSERT INTO photos VALUES(7)").unwrap();
    drop(db);
    drop(reserve_snapshot(&source, &dest).unwrap());
    assert!(reserve_snapshot(&source, &dest).is_err());
    let copy = rusqlite::Connection::open(&dest).unwrap();
    assert_eq!(copy.query_row("SELECT id FROM photos", [], |r| r.get::<_, i64>(0)).unwrap(), 7);
    drop(copy);
    fs::remove_dir_all(dir).unwrap();
}

// ============================================================================
// Backup / Restore
// ============================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DbStorageInfo {
    pub library_id: String,
    pub library_name: String,
    pub db_file_size: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupResult {
    pub file_path: String,
    pub file_size: i64,
    pub library_count: usize,
    pub library_names: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupMetaLibrary {
    pub name: String,
    pub db_size: i64,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupMetaData {
    pub created_at: i64,
    pub libraries: Vec<BackupMetaLibrary>,
}

pub fn get_db_storage_info() -> Result<Vec<DbStorageInfo>, String> {
    let config = t_config::load_app_config()?;

    let mut results = Vec::new();
    for lib in config.libraries.iter().filter(|l| l.id == config.current_library_id) {
        let db_path = get_library_db_path_from_config(&config, &lib.id)?;
        let db_file_size = {
            let p = Path::new(&db_path);
            if p.exists() {
                fs::metadata(p).ok().map(|m| m.len() as i64).unwrap_or(0)
            } else {
                0
            }
        };

        results.push(DbStorageInfo {
            library_id: lib.id.clone(),
            library_name: lib.name.clone(),
            db_file_size,
        });
    }

    Ok(results)
}

pub fn parse_backup_file(path: &str) -> Result<BackupMetaData, String> {
    let file = fs::File::open(path).map_err(|e| format!("Failed to open backup file: {}", e))?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| format!("Failed to read backup zip: {}", e))?;

    let info_index = archive
        .index_for_name("backup-info.json")
        .ok_or_else(|| "Invalid backup file: missing backup-info.json".to_string())?;
    let mut info_file = archive
        .by_index(info_index)
        .map_err(|e| format!("Failed to read backup-info.json: {}", e))?;
    let mut info_content = String::new();
    info_file
        .read_to_string(&mut info_content)
        .map_err(|e| format!("Failed to read backup-info.json: {}", e))?;

    let info: BackupMetaData = serde_json::from_str(&info_content)
        .map_err(|e| format!("Failed to parse backup-info.json: {}", e))?;

    Ok(info)
}

fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim()
        .to_string()
}
