//! Single-catalogue backups and restart-time restore. Never moves photo files.
use super::*;
use rusqlite::{Connection, OpenFlags};
use std::sync::Mutex;
use uuid::Uuid;

static STARTUP_ERROR: Mutex<Option<String>> = Mutex::new(None);

pub fn startup_error() -> Option<String> {
    STARTUP_ERROR
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Keep two completed recovery generations per category, and per library for relocated DBs.
fn prune_recovery_entries(root: &Path, directory: bool, key: impl Fn(&str, &Path) -> Option<String>) {
    let Ok(meta) = fs::symlink_metadata(root) else { return };
    if !meta.is_dir() || meta.file_type().is_symlink() { return; }
    #[cfg(windows)]
    if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 { return; }
    let Ok(root) = root.canonicalize() else { return };
    let Ok(entries) = fs::read_dir(&root) else { return };
    let mut groups = std::collections::BTreeMap::<String, Vec<_>>::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else { continue };
        if meta.file_type().is_symlink() || (directory && !meta.is_dir()) || (!directory && !meta.is_file()) { continue; }
        #[cfg(windows)]
        if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 { continue; }
        let Some(category) = path.file_name().and_then(|n| n.to_str()).and_then(|n| key(n, &path)) else { continue };
        if let Ok(time) = meta.modified() { groups.entry(category).or_default().push((time, path)); }
    }
    for entries in groups.values_mut() {
        entries.sort_unstable_by(|a, b| b.cmp(a));
        for (_, path) in entries.iter().skip(2) {
            if path.canonicalize().ok().as_deref() != Some(path.as_path()) || path.parent() != Some(&root) { continue; }
            let result = if directory { fs::remove_dir_all(path) } else { fs::remove_file(path) };
            if let Err(error) = result { eprintln!("Could not remove old recovery copy {}: {error}", path.display()); }
        }
    }
}

pub(crate) fn cleanup_after_startup() -> Result<(), String> {
    let _guard = BackupGuard::acquire()?;
    let root = t_config::get_app_data_dir()?;
    if startup_error().is_some() || pending_path(&root).try_exists().map_err(|e| e.to_string())? { return Ok(()); }
    let config = t_config::load_app_config()?;
    prune_recovery_entries(&root.join("catalogue-restores"), true, |name, path| {
        (Uuid::parse_str(name).is_ok() && path.join("applied").is_file()).then(String::new)
    });
    let mut roots = config.previous_storage_roots.clone();
    roots.push(t_config::get_libraries_dir()?);
    roots.push(get_db_storage_dir_from_config(&config)?);
    roots.sort();
    roots.dedup();
    for dir in roots {
        prune_recovery_entries(&dir, false, |name, _| {
            let (library, token) = name.rsplit_once(".db.previous-")?;
            (Uuid::parse_str(token).is_ok() && config.libraries.iter().any(|l| l.id == library)).then(|| library.to_owned())
        });
    }
    let gpu = crate::t_gpu::runtime_dir()?;
    if gpu.join("current").is_dir() {
        prune_recovery_entries(&gpu, true, |name, _| {
            name.strip_prefix("previous-")?.parse::<u64>().ok().map(|_| String::new())
        });
    }
    Ok(())
}

#[test]
fn retention_keeps_two_completed_jobs_and_unfinished_work() {
    let root = tempfile::tempdir().unwrap();
    for i in 0..5 {
        let path = root.path().join(format!("job-{i}"));
        fs::create_dir(&path).unwrap();
        if i < 4 { fs::write(path.join("applied"), []).unwrap(); }
    }
    prune_recovery_entries(root.path(), true, |_, p| p.join("applied").is_file().then(String::new));
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 3);
    assert!(root.path().join("job-4").is_dir());
}

fn current(config: &AppConfig) -> Result<&crate::t_config::Library, String> {
    config.libraries.iter().find(|l| l.id == config.current_library_id)
        .ok_or_else(|| "The existing photo catalogue is not registered. Restore a catalogue backup from Settings > Advanced.".into())
}

fn snapshot(source: &Path, target: &Path) -> Result<(), String> {
    let conn = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    conn.busy_timeout(Duration::from_secs(5))
        .map_err(|e| e.to_string())?;
    // A SQLite snapshot includes committed WAL pages; copying just the .db does not.
    conn.execute("VACUUM INTO ?1", [target.to_string_lossy().as_ref()])
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn validate(path: &Path) -> Result<(), String> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    let integrity: String = conn
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if integrity != "ok" {
        return Err(
            "The backup catalogue is damaged. The current catalogue has not been replaced.".into(),
        );
    }
    for table in ["albums", "afolders", "afiles", "persons", "faces"] {
        conn.prepare(&format!("SELECT id FROM {table} LIMIT 0"))
            .map_err(|_| format!("The backup is not a LapCasa catalogue (missing {table})."))?;
    }
    Ok(())
}

pub fn backup(dest_path: &str) -> Result<BackupResult, String> {
    let _guard = BackupGuard::acquire()?;
    let config = t_config::load_app_config()?;
    backup_on(&config, Path::new(dest_path))
}

fn backup_on(config: &AppConfig, destination: &Path) -> Result<BackupResult, String> {
    // The save dialog has already obtained overwrite confirmation. Refuse database destinations.
    if !destination
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        return Err("Choose a ZIP backup file.".into());
    }
    let lib = current(config)?;
    let db = PathBuf::from(get_library_db_path_from_config(config, &lib.id)?);
    if !db.is_file() {
        return Err("The photo catalogue is unavailable; no backup was created.".into());
    }
    let parent = destination
        .parent()
        .ok_or("Choose a backup file location")?;
    let temporary = parent.join(format!(".lapcasa-backup-{}", Uuid::new_v4()));
    fs::create_dir(&temporary).map_err(|e| e.to_string())?;
    let result = (|| {
        let snap = temporary.join("catalogue.db");
        snapshot(&db, &snap)?;
        let size = fs::metadata(&snap).map_err(|e| e.to_string())?.len();
        let file = fs::File::create(temporary.join("backup.zip")).map_err(|e| e.to_string())?;
        let mut zip = ZipWriter::new(file);
        let options =
            FileOptions::<'_, ()>::default().compression_method(zip::CompressionMethod::Deflated);
        let meta = serde_json::json!({"createdAt": chrono::Utc::now().timestamp(), "libraries": [{"name": lib.name, "dbSize": size}]});
        zip.start_file("backup-info.json", options)
            .map_err(|e| e.to_string())?;
        zip.write_all(
            serde_json::to_string_pretty(&meta)
                .map_err(|e| e.to_string())?
                .as_bytes(),
        )
        .map_err(|e| e.to_string())?;
        // Keep the legacy archive shape but omit inactive catalogues. Restore reads only its state.
        let mut saved = config.clone();
        saved.libraries = vec![lib.clone()];
        saved.external_app_paths.clear();
        saved.previous_storage_roots.clear();
        zip.start_file("app-config.json", options)
            .map_err(|e| e.to_string())?;
        zip.write_all(
            serde_json::to_string(&saved)
                .map_err(|e| e.to_string())?
                .as_bytes(),
        )
        .map_err(|e| e.to_string())?;
        zip.start_file(format!("{}.db", sanitize_filename(&lib.name)), options)
            .map_err(|e| e.to_string())?;
        std::io::copy(
            &mut fs::File::open(snap).map_err(|e| e.to_string())?,
            &mut zip,
        )
        .map_err(|e| e.to_string())?;
        zip.finish()
            .map_err(|e| e.to_string())?
            .sync_all()
            .map_err(|e| e.to_string())?;


        fs::rename(temporary.join("backup.zip"), destination).map_err(|e| e.to_string())?;
        Ok(BackupResult {
            file_path: destination.to_string_lossy().into_owned(),
            file_size: fs::metadata(destination).map_err(|e| e.to_string())?.len() as i64,
            library_count: 1,
            library_names: vec![lib.name.clone()],
        })
    })();
    let _ = fs::remove_dir_all(&temporary);
    result
}

#[derive(Serialize, Deserialize)]
struct PendingRestore {
    token: String,
    library_id: String,
    state: LibraryState,
}

#[derive(Serialize, Deserialize)]
struct RestoreJournal {
    moves: Vec<(PathBuf, PathBuf)>,
    replacement: PathBuf,
    had_database: bool,
}

fn recover_interrupted_restore(
    job: &Path,
    db: &Path,
    config: &mut AppConfig,
    save: &impl Fn(&AppConfig) -> Result<(), String>,
) -> Result<(), String> {
    let path = job.join("applying.json");
    if !path.is_file() || job.join("applied").is_file() {
        return Ok(());
    }
    let journal: RestoreJournal =
        serde_json::from_slice(&fs::read(&path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let old_db_moved = journal
        .moves
        .iter()
        .any(|(from, to)| from == db && to.exists());
    if (old_db_moved || !journal.had_database) && db.is_file() {
        if journal.replacement.exists() {
            return Err("Restore recovery files conflict; all files have been preserved.".into());
        }
        fs::rename(db, &journal.replacement).map_err(|e| e.to_string())?;
    }
    for (from, to) in journal.moves.iter().rev() {
        if to.exists() {
            if from.exists() {
                return Err(
                    "Restore recovery files conflict; all files have been preserved.".into(),
                );
            }
            fs::rename(to, from).map_err(|e| e.to_string())?;
        }
    }
    *config = serde_json::from_slice(
        &fs::read(job.join("before-config.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    save(config)?;
    if journal.replacement.exists() {
        fs::remove_file(&journal.replacement).map_err(|e| e.to_string())?;
    }
    fs::remove_file(path).map_err(|e| e.to_string())
}

fn pending_path(root: &Path) -> PathBuf {
    root.join("catalogue-restore.json")
}

pub fn stage_restore(backup_path: &str, entry_name: &str) -> Result<(), String> {
    let _guard = BackupGuard::acquire()?;
    let config = t_config::load_app_config()?;
    stage_restore_on(
        &t_config::get_app_data_dir()?,
        &config,
        Path::new(backup_path),
        entry_name,
    )
}

fn stage_restore_on(
    root: &Path,
    config: &AppConfig,
    backup: &Path,
    name: &str,
) -> Result<(), String> {
    current(config)?;
    if pending_path(root).exists() {
        return Err("A restore is already prepared. Close and reopen LapCasa to finish it.".into());
    }
    let meta = parse_backup_file(&backup.to_string_lossy())?;
    if meta.libraries.iter().filter(|l| l.name == name).count() != 1 {
        return Err("Choose exactly one catalogue from the backup.".into());
    }
    let member = format!("{}.db", sanitize_filename(name));
    let mut zip = ZipArchive::new(fs::File::open(backup).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if zip.file_names().filter(|n| *n == member).count() != 1 {
        return Err("The backup contains missing or ambiguous catalogue filenames.".into());
    }
    let token = Uuid::new_v4().to_string();
    let job = root.join("catalogue-restores").join(&token);
    fs::create_dir_all(&job).map_err(|e| e.to_string())?;
    let result = (|| {
        let staged = job.join("incoming.db");
        let mut output = fs::File::create(&staged).map_err(|e| e.to_string())?;
        std::io::copy(
            &mut zip.by_name(&member).map_err(|e| e.to_string())?,
            &mut output,
        )
        .map_err(|e| e.to_string())?;
        output.sync_all().map_err(|e| e.to_string())?;
        drop(output);
        validate(&staged)?;
        let state = if let Ok(mut entry) = zip.by_name("app-config.json") {
            let mut text = String::new();
            entry.read_to_string(&mut text).map_err(|e| e.to_string())?;
            let saved: AppConfig = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            saved
                .libraries
                .into_iter()
                .find(|l| l.name == name)
                .map(|l| l.state)
                .unwrap_or_default()
        } else {
            LibraryState::default()
        };
        let pending = PendingRestore {
            token,
            library_id: config.current_library_id.clone(),
            state,
        };
        let manifest = job.join("pending.json");
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&manifest)
            .map_err(|e| e.to_string())?;
        file.write_all(
            serde_json::to_string(&pending)
                .map_err(|e| e.to_string())?
                .as_bytes(),
        )
        .map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        fs::rename(manifest, pending_path(root)).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&job);
    }
    result
}

/// Runs before SQLite, native views and thumbnail caches are opened.
pub fn prepare_startup() {
    t_config::invalidate_db_path();
    if let Err(error) = prepare_startup_on() {
        eprintln!("Photo catalogue recovery: {error}");
        *STARTUP_ERROR.lock().unwrap_or_else(|e| e.into_inner()) = Some(error);
    }
}

fn save_restored_state(restored: &AppConfig) -> Result<(), String> {
    let library = current(restored)?;
    t_config::update_app_config(|latest| {
        latest.libraries.iter_mut().find(|l| l.id == library.id)
            .ok_or("Catalogue is not registered")?.state = library.state.clone();
        latest.catalogue_initialized = restored.catalogue_initialized;
        Ok(())
    })
}

fn prepare_startup_on() -> Result<(), String> {
    let root = t_config::get_app_data_dir()?;
    let mut config = t_config::load_app_config()?;
    current(&config)?;
    if pending_path(&root).is_file() {
        let pending: PendingRestore =
            serde_json::from_slice(&fs::read(pending_path(&root)).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        Uuid::parse_str(&pending.token).map_err(|e| e.to_string())?;
        if pending.library_id != config.current_library_id {
            return Err(
                "The restore was prepared for a different catalogue; nothing was changed.".into(),
            );
        }
        let job = root.join("catalogue-restores").join(&pending.token);
        let db = PathBuf::from(get_library_db_path_from_config(
            &config,
            &pending.library_id,
        )?);
        if !job.join("applied").is_file() {
            recover_interrupted_restore(&job, &db, &mut config, &save_restored_state)?;
            apply_restore(
                &root,
                &t_config::get_app_cache_dir()?,
                &job,
                &db,
                &mut config,
                pending.state,
                save_restored_state,
            )?;
        }
        fs::remove_file(pending_path(&root)).map_err(|e| e.to_string())?;
    }
    let db = PathBuf::from(get_library_db_path_from_config(
        &config,
        &config.current_library_id,
    )?);
    if config.catalogue_initialized && !db.is_file() {
        return Err("The existing photo catalogue is unavailable. Reconnect its drive or restore a backup from Settings > Advanced.".into());
    }
    if !db.is_file() && (config.current_library_id != "default" || config.libraries.len() != 1) {
        return Err(
            "The existing photo catalogue is missing; no empty replacement was created.".into(),
        );
    }
    if !config.catalogue_initialized && db.is_file() {
        config.catalogue_initialized = true;
        t_config::update_app_config(|latest| {
            latest.catalogue_initialized = true;
            Ok(())
        })?;
    }
    if config.libraries.len() > 1 {
        let report = root.join("legacy-catalogues-preserved.json");
        if !report.exists() {
            fs::write(report, serde_json::to_vec_pretty(&serde_json::json!({"active": config.current_library_id,
                "preserved": config.libraries.iter().filter(|l| l.id != config.current_library_id).map(|l|
                    serde_json::json!({"id": l.id, "name": l.name, "database": get_library_db_path_from_config(&config, &l.id).ok()})).collect::<Vec<_>>()
            })).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn apply_restore(
    root: &Path,
    cache_root: &Path,
    job: &Path,
    db: &Path,
    config: &mut AppConfig,
    state: LibraryState,
    save: impl Fn(&AppConfig) -> Result<(), String>,
) -> Result<(), String> {
    let incoming = job.join("incoming.db");
    validate(&incoming)?;
    let original = config.clone();
    // Safety snapshot is made at application time, including changes since Restore was selected.
    let had_database = db.is_file();
    if had_database && !job.join("before.db").exists() {
        if let Err(error) = snapshot(db, &job.join("before.db")) {
            if validate(db).is_ok() {
                return Err(error);
            }
            // A damaged catalogue still needs a lossless safety copy before recovery.
            fs::copy(db, job.join("before.db")).map_err(|e| e.to_string())?;
            let wal = db.with_extension("db-wal");
            if wal.is_file() {
                fs::copy(wal, job.join("before.db-wal")).map_err(|e| e.to_string())?;
            }
        } else {
            let conn = Connection::open(db).map_err(|e| e.to_string())?;
            let busy: i64 = conn
                .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))
                .map_err(|e| e.to_string())?;
            if busy != 0 {
                return Err(
                    "Another process is using the catalogue. Close it before restoring.".into(),
                );
            }
            let mode: String = conn
                .query_row("PRAGMA journal_mode=DELETE", [], |r| r.get(0))
                .map_err(|e| e.to_string())?;
            if mode != "delete" {
                return Err("The catalogue is still in use; restore was not applied.".into());
            }
        }
    }
    fs::write(
        job.join("before-config.json"),
        serde_json::to_vec_pretty(config).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let replacement = db.with_extension(format!("restore-{}.db", Uuid::new_v4()));
    fs::copy(&incoming, &replacement).map_err(|e| e.to_string())?;
    fs::OpenOptions::new()
        .write(true)
        .open(&replacement)
        .and_then(|f| f.sync_all())
        .map_err(|e| e.to_string())?;
    let mut journal = RestoreJournal {
        moves: Vec::new(),
        replacement: replacement.clone(),
        had_database,
    };
    let mut installed = false;
    let result = (|| {
        // Preserve caches for rollback. They must never be reused with restored photo IDs.
        for name in ["thumbs.redb", "slabs"] {
            let from = root.join(name);
            if from.exists() {
                journal.moves.push((from, job.join(name)));
            }
        }
        let loose = cache_root.join(&config.current_library_id);
        if loose.exists() {
            journal.moves.push((loose, job.join("loose-cache")));
        }
        // Keep SQLite's original files together so rollback never mixes WAL generations.
        for path in [
            db.to_path_buf(),
            db.with_extension("db-wal"),
            db.with_extension("db-shm"),
        ] {
            if path.exists() {
                // A custom catalogue can be on another drive; keep rename pairs on that drive.
                let to = path.with_extension(format!("restore-{}.previous", Uuid::new_v4()));
                journal.moves.push((path, to));
            }
        }
        let mut file = fs::File::create(job.join("applying.json")).map_err(|e| e.to_string())?;
        file.write_all(&serde_json::to_vec(&journal).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        for (from, to) in &journal.moves {
            fs::rename(from, to).map_err(|e| e.to_string())?;
        }
        fs::rename(&replacement, db).map_err(|e| e.to_string())?;
        installed = true;
        let id = config.current_library_id.clone();
        config
            .libraries
            .iter_mut()
            .find(|l| l.id == id)
            .ok_or("Catalogue is not registered")?
            .state = state;
        config.catalogue_initialized = true;
        save(config)?;
        let mut done = fs::File::create(job.join("applied.tmp")).map_err(|e| e.to_string())?;
        done.write_all(b"committed").map_err(|e| e.to_string())?;
        done.sync_all().map_err(|e| e.to_string())?;
        drop(done);
        fs::rename(job.join("applied.tmp"), job.join("applied")).map_err(|e| e.to_string())?;
        Ok(())
    })();
    if let Err(error) = result {
        if installed {
            fs::rename(db, &replacement).map_err(|e| {
                format!(
                    "Restore failed ({error}); replacement rollback failed: {e}. Safety copy: {}",
                    job.display()
                )
            })?;
        }
        for (from, to) in journal.moves.iter().rev() {
            if to.exists() {
                fs::rename(to, from).map_err(|e| {
                    format!(
                        "Restore failed ({error}); rollback failed: {e}. Safety copy: {}",
                        job.display()
                    )
                })?;
            }
        }
        *config = original;
        if save(config).is_ok() {
            let _ = fs::remove_file(job.join("applying.json"));
        }
        let _ = fs::remove_file(replacement);
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture {
        root: PathBuf,
        config: AppConfig,
    }
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!("lap122-{}", Uuid::new_v4()));
            fs::create_dir(&root).unwrap();
            let mut config = AppConfig::default();
            config.db_storage_dir = Some(root.to_string_lossy().into_owned());
            Self { root, config }
        }
        fn db(&self) -> PathBuf {
            self.root.join("default.db")
        }
        fn create(path: &Path, person: i64) -> Connection {
            let conn = Connection::open(path).unwrap();
            conn.execute_batch("CREATE TABLE albums(id INTEGER PRIMARY KEY); CREATE TABLE afolders(id INTEGER PRIMARY KEY); CREATE TABLE afiles(id INTEGER PRIMARY KEY, edits TEXT); CREATE TABLE persons(id INTEGER PRIMARY KEY, name TEXT); CREATE TABLE faces(id INTEGER PRIMARY KEY, person_id INTEGER);").unwrap();
            conn.execute("INSERT INTO persons VALUES (?1,'Named person')", [person])
                .unwrap();
            conn.execute("INSERT INTO faces VALUES (8,?1)", [person])
                .unwrap();
            conn.execute("INSERT INTO afiles VALUES (9,'crop-and-colour')", [])
                .unwrap();
            conn
        }
        fn job(&self) -> PathBuf {
            let p = self.root.join("job");
            fs::create_dir(&p).unwrap();
            p
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn catalogue_backup_includes_committed_wal_and_only_current_catalogue() {
        let mut f = Fixture::new();
        let c = Fixture::create(&f.db(), 7);
        c.execute_batch("PRAGMA journal_mode=WAL; INSERT INTO persons VALUES (11,'Added in WAL');")
            .unwrap();
        let mut extra = f.config.libraries[0].clone();
        extra.id = "legacy".into();
        extra.name = "Other catalogue".into();
        f.config.libraries.push(extra);
        let path = f.root.join("backup.zip");
        let result = backup_on(&f.config, &path).unwrap();
        assert_eq!(result.library_count, 1);
        assert_eq!(
            parse_backup_file(&path.to_string_lossy())
                .unwrap()
                .libraries
                .len(),
            1
        );
        stage_restore_on(&f.root, &f.config, &path, "Default Library").unwrap();
        let pending: PendingRestore =
            serde_json::from_slice(&fs::read(pending_path(&f.root)).unwrap()).unwrap();
        assert_eq!(pending.library_id, "default");
        let restored = Connection::open(
            f.root
                .join("catalogue-restores")
                .join(pending.token)
                .join("incoming.db"),
        )
        .unwrap();
        assert_eq!(
            restored
                .query_row("SELECT count(*) FROM persons", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            2
        );
        assert!(stage_restore_on(&f.root, &f.config, &path, "Default Library").is_err());
        drop(restored);
        drop(c);
    }

    #[test]
    fn catalogue_restore_preserves_identity_privacy_and_legacy_entries() {
        let mut f = Fixture::new();
        drop(Fixture::create(&f.db(), 7));
        let job = f.job();
        drop(Fixture::create(&job.join("incoming.db"), 20));
        fs::write(f.root.join("thumbs.redb"), b"old thumbnails").unwrap();
        fs::create_dir(f.root.join("slabs")).unwrap();
        fs::write(f.root.join("slabs/test.bin"), b"old faces").unwrap();
        let mut extra = f.config.libraries[0].clone();
        extra.id = "legacy".into();
        f.config.libraries.push(extra);
        fs::write(f.root.join("legacy.db"), b"untouched legacy database").unwrap();
        let config_before = f.config.clone();
        apply_restore(
            &f.root,
            &f.root,
            &job,
            &f.db(),
            &mut f.config,
            LibraryState::default(),
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(
            f.config.current_library_id,
            config_before.current_library_id
        );
        assert_eq!(f.config.db_storage_dir, config_before.db_storage_dir);
        assert_eq!(
            f.config.ai_scene_detection_enabled,
            config_before.ai_scene_detection_enabled
        );
        assert_eq!(f.config.libraries.len(), 2);
        assert_eq!(
            fs::read(f.root.join("legacy.db")).unwrap(),
            b"untouched legacy database"
        );
        let c = Connection::open(f.db()).unwrap();
        assert_eq!(
            c.query_row("SELECT person_id FROM faces", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            20
        );
        let saved = Connection::open(job.join("before.db")).unwrap();
        assert_eq!(
            saved
                .query_row("SELECT person_id FROM faces", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            7
        );
        assert!(!f.root.join("thumbs.redb").exists());
        assert_eq!(fs::read(job.join("slabs/test.bin")).unwrap(), b"old faces");
    }

    #[test]
    fn catalogue_restore_failure_rolls_back_database_people_edits_and_caches() {
        let mut f = Fixture::new();
        drop(Fixture::create(&f.db(), 7));
        let job = f.job();
        drop(Fixture::create(&job.join("incoming.db"), 20));
        fs::write(f.root.join("thumbs.redb"), b"original thumbnail cache").unwrap();
        let before = serde_json::to_value(&f.config).unwrap();
        let result = apply_restore(
            &f.root,
            &f.root,
            &job,
            &f.db(),
            &mut f.config,
            LibraryState::default(),
            |_| Err("config write denied".into()),
        );
        assert!(result.unwrap_err().contains("config write denied"));
        assert_eq!(serde_json::to_value(&f.config).unwrap(), before);
        let c = Connection::open(f.db()).unwrap();
        assert_eq!(
            c.query_row("SELECT person_id FROM faces", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            7
        );
        assert_eq!(
            c.query_row("SELECT edits FROM afiles", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "crop-and-colour"
        );
        assert_eq!(
            fs::read(f.root.join("thumbs.redb")).unwrap(),
            b"original thumbnail cache"
        );
        assert!(job.join("incoming.db").exists());
    }

    #[test]
    fn catalogue_restore_rejects_damage_before_replacing_anything() {
        let mut f = Fixture::new();
        drop(Fixture::create(&f.db(), 7));
        let job = f.job();
        fs::write(job.join("incoming.db"), b"not SQLite").unwrap();
        let before = fs::read(f.db()).unwrap();
        assert!(apply_restore(
            &f.root,
            &f.root,
            &job,
            &f.db(),
            &mut f.config,
            LibraryState::default(),
            |_| Ok(())
        )
        .is_err());
        assert_eq!(fs::read(f.db()).unwrap(), before);
        fs::remove_file(f.db()).unwrap();
        assert!(backup_on(&f.config, &f.root.join("missing.zip")).is_err());
        assert!(!f.db().exists());
    }

    #[test]
    fn catalogue_restart_recovers_an_interrupted_restore_before_opening_photos() {
        for replaced in [false, true] {
            let mut f = Fixture::new();
            drop(Fixture::create(&f.db(), 7));
            let job = f.job();
            drop(Fixture::create(&job.join("incoming.db"), 20));
            let old = f.root.join("previous.db");
            let replacement = f.root.join("replacement.db");
            let cache = f.root.join("thumbs.redb");
            fs::write(job.join("thumbs.redb"), b"saved faces").unwrap();
            if replaced {
                fs::rename(f.db(), &old).unwrap();
                fs::copy(job.join("incoming.db"), f.db()).unwrap();
            }
            let original = serde_json::to_value(&f.config).unwrap();
            fs::write(
                job.join("before-config.json"),
                serde_json::to_vec(&f.config).unwrap(),
            )
            .unwrap();
            let journal = RestoreJournal {
                moves: vec![(cache.clone(), job.join("thumbs.redb")), (f.db(), old)],
                replacement,
                had_database: true,
            };
            fs::write(
                job.join("applying.json"),
                serde_json::to_vec(&journal).unwrap(),
            )
            .unwrap();
            recover_interrupted_restore(&job, &f.db(), &mut f.config, &|_| Ok(())).unwrap();
            assert_eq!(serde_json::to_value(&f.config).unwrap(), original);
            let c = Connection::open(f.db()).unwrap();
            assert_eq!(
                c.query_row("SELECT person_id FROM faces", [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                7
            );
            assert_eq!(fs::read(cache).unwrap(), b"saved faces");
            assert!(!job.join("applying.json").exists());
        }
    }

    #[test]
    fn catalogue_restore_can_recover_a_damaged_current_database_without_losing_its_bytes() {
        let mut f = Fixture::new();
        fs::write(f.db(), b"damaged original catalogue").unwrap();
        let job = f.job();
        drop(Fixture::create(&job.join("incoming.db"), 20));
        apply_restore(
            &f.root,
            &f.root,
            &job,
            &f.db(),
            &mut f.config,
            LibraryState::default(),
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(
            fs::read(job.join("before.db")).unwrap(),
            b"damaged original catalogue"
        );
        let c = Connection::open(f.db()).unwrap();
        assert_eq!(
            c.query_row("SELECT person_id FROM faces", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            20
        );
    }
}
