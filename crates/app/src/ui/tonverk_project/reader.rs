//! The desktop app re-executes itself for native reads. A database failure
//! cannot take down the sequencer. Library callers (tests and examples) have
//! no Studio main, so they use the same verified read directly.
use crate::ui::tonverk_disk::{copy_sized, file_hash, project_files};
use digi_protocol::tonverk_project::{Snapshot, SnapshotBuilder, MAX_SNAPSHOT_BYTES};
use rocksdb::{DBRecoveryMode, Options, ReadOptions, DB};
use std::{
    ffi::OsString,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{self, Command},
    sync::OnceLock,
};

const READ: &str = "--tonverk-snapshot";
const CHECK: &str = "--check-tonverk-reader";
static STUDIO: OnceLock<io::Result<PathBuf>> = OnceLock::new();

/// Run before UI startup. The worker accepts only a source path and returns
/// the validated snapshot on stdout. It has no write or destination argument.
pub fn initialize_reader() {
    STUDIO.get_or_init(std::env::current_exe);
    let mut args = std::env::args_os().skip(1);
    let action = args.next();
    let result = match action.as_deref().and_then(|s| s.to_str()) {
        Some(READ) => match (args.next(), args.next()) {
            (Some(path), None) => extract(Path::new(&path)).and_then(|json| {
                io::stdout()
                    .lock()
                    .write_all(json.as_bytes())
                    .map_err(message)
            }),
            _ => Err("Expected one copied Tonverk project folder.".into()),
        },
        Some(CHECK) => self_check(),
        _ => return,
    };
    if let Err(error) = result {
        eprintln!("{error}");
        process::exit(1);
    }
    process::exit(0);
}

fn message(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub(super) fn read_folder(source: &Path) -> Result<String, String> {
    let Some(exe) = STUDIO.get() else {
        return extract(source);
    };
    let output = Command::new(exe.as_ref().map_err(message)?)
        .arg(READ)
        .arg(source)
        .output()
        .map_err(|e| format!("Could not start the built-in Tonverk reader. {e}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(if detail.trim().is_empty() {
            "The Tonverk reader stopped. Try a fresh copy of the saved project.".into()
        } else {
            detail.trim().to_owned()
        });
    }
    String::from_utf8(output.stdout).map_err(message)
}

fn local_copy(path: &Path) -> Result<PathBuf, String> {
    if !fs::symlink_metadata(path).map_err(message)?.is_dir() {
        return Err("Choose a copied Tonverk project folder.".into());
    }
    let path = path.canonicalize().map_err(message)?;
    if path.iter().any(|part| part.eq_ignore_ascii_case(".system"))
        || ["/Volumes", "/media", "/mnt", "/run/media"]
            .iter()
            .any(|p| path.starts_with(p))
    {
        return Err(
            "Select From Tonverk for a mounted disk or choose a local project copy.".into(),
        );
    }
    let scratch = std::env::temp_dir().canonicalize().map_err(message)?;
    if scratch.starts_with(&path) {
        return Err("Temporary storage must be outside the project folder.".into());
    }
    Ok(path)
}

type Inventory = Vec<(OsString, u64, [u8; 32])>;

fn inventory(path: &Path) -> Result<Inventory, String> {
    project_files(path)?
        .into_iter()
        .map(|(file, size)| {
            let hash = file_hash(&path.join(&file), size)?;
            Ok((file, size, hash))
        })
        .collect()
}

fn manifest_name(source: &Path) -> Result<String, String> {
    const INVALID: &str = "CURRENT does not name a valid MANIFEST. The project was left unchanged. If using USB Disk Mode, safely eject the disk and reconnect. If it still fails, try a fresh copy from an SD card reader.";
    let current = source.join("CURRENT");
    if !fs::symlink_metadata(&current).is_ok_and(|m| m.is_file() && m.len() <= 256) {
        return Err("Not a complete Tonverk project. Missing or invalid CURRENT.".into());
    }
    // A bad USB read can return the same binary bytes on every pass, even
    // when the copy hashes match. Never guess a manifest from the listing.
    let mut bytes = Vec::new();
    fs::File::open(current)
        .and_then(|file| file.take(257).read_to_end(&mut bytes))
        .map_err(|e| format!("Could not read CURRENT. {e}"))?;
    let manifest = std::str::from_utf8(&bytes).map_err(|_| INVALID)?;
    let id = manifest
        .trim()
        .strip_prefix("MANIFEST-")
        .unwrap_or_default();
    if id.is_empty() || !id.bytes().all(|c| c.is_ascii_digit()) || manifest.len() > 256 {
        return Err(INVALID.into());
    }
    Ok(manifest.trim().to_owned())
}

fn extract(source: &Path) -> Result<String, String> {
    let source = local_copy(source)?;
    let manifest = manifest_name(&source)?;
    let files = inventory(&source)?;
    if !files.iter().any(|(n, _, _)| n == manifest.as_str())
        || !files
            .iter()
            .any(|(n, _, _)| Path::new(n).extension().is_some_and(|e| e == "sst"))
    {
        return Err("The saved project is missing its MANIFEST or SST files.".into());
    }

    let temp = tempfile::Builder::new()
        .prefix("drs-tonverk-read-")
        .tempdir()
        .map_err(message)?;
    let private = temp.path();
    for (name, size, _) in &files {
        copy_sized(&source.join(name), &private.join(name), *size)?;
    }
    if inventory(private)? != files || manifest_name(private)? != manifest {
        return Err("The project changed while copying. Please retry.".into());
    }
    let snapshot = read_private(private)?;
    if inventory(private)? != files || inventory(&source)? != files {
        return Err("Project files changed during inspection. Please retry.".into());
    }
    let text = snapshot.to_json()?;
    if text.len() > MAX_SNAPSHOT_BYTES {
        return Err("Snapshot exceeds 64 MiB".into());
    }
    Ok(text)
}

fn database_error(e: rocksdb::Error) -> String {
    let detail = e.to_string();
    if detail.to_ascii_lowercase().contains("checksum") {
        "The saved project failed its checksum check. Safely eject the disk and try a fresh copy or an SD card reader. The project was left unchanged.".into()
    } else {
        format!("Could not read the saved Tonverk project. {detail}")
    }
}

fn read_private(path: &Path) -> Result<Snapshot, String> {
    let mut options = Options::default();
    options.create_if_missing(false);
    options.set_paranoid_checks(true);
    options.set_wal_recovery_mode(DBRecoveryMode::AbsoluteConsistency);
    // Saved projects can include a WAL. Include it in the read-only view.
    let db = DB::open_for_read_only(&options, path, false).map_err(database_error)?;
    let mut read = ReadOptions::default();
    read.set_verify_checksums(true);
    read.set_total_order_seek(true);
    let mut iter = db.raw_iterator_opt(read);
    let mut builder = SnapshotBuilder::default();
    iter.seek_to_first();
    while let Some((key, value)) = iter.item() {
        builder.push(key, value)?;
        iter.next();
    }
    iter.status().map_err(database_error)?;
    Ok(builder.finish())
}

// Packaging smoke test. The only writable database is freshly created in
// a random temporary directory. Never accept a path from the caller here.
fn self_check() -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(message)?;
    let path = temp.path().join("Tonverk test – Å");
    let payload = vec![0x31; 32 * 1024];
    {
        let mut options = Options::default();
        options.create_if_missing(true);
        options.set_error_if_exists(true);
        options.set_compression_type(rocksdb::DBCompressionType::Snappy);
        let db = DB::open(&options, &path).map_err(database_error)?;
        db.put("/project/tag", b"ProjectV19")
            .map_err(database_error)?;
        db.put("/test", &payload).map_err(database_error)?;
        db.flush().map_err(database_error)?;
    }
    let snapshot = super::read_snapshot(&path)?;
    if snapshot.records().len() != 2
        || snapshot.records().get("/test") != Some(&payload)
        || snapshot.records().get("/project/tag").map(Vec::as_slice) != Some(b"ProjectV19")
    {
        return Err("Built-in Tonverk reader returned incorrect records.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_system_nested_and_incomplete_projects() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let system = root.join(".system");
        fs::create_dir(&system).unwrap();
        assert!(extract(&system).unwrap_err().contains("local project"));
        assert!(extract(root).unwrap_err().contains("CURRENT"));
        fs::write(root.join("CURRENT"), "MANIFEST-../outside\n").unwrap();
        assert!(extract(root).unwrap_err().contains("MANIFEST"));
        fs::write(root.join("CURRENT"), "MANIFEST-123\n").unwrap();
        assert!(extract(root).unwrap_err().contains("regular files"));
        fs::remove_dir(system).unwrap();
        assert!(extract(root).unwrap_err().contains("missing"));
    }

    #[test]
    fn reads_wal_and_unknown_binary_values_without_changing_the_source() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("Saved");
        // Copy a stationary database while the writer is open so the last
        // record only exists in the log, as it can on a saved Tonverk card.
        let db = DB::open_default(tmp.path().join("Writer")).unwrap();
        db.put("/project/tag", b"ProjectV19").unwrap();
        db.flush().unwrap();
        db.put("/opaque", [0, 255, 0, 1]).unwrap();
        db.flush_wal(true).unwrap();
        fs::create_dir(&path).unwrap();
        for (file, size) in project_files(db.path()).unwrap() {
            // The open writer can hold an exclusive lock on Windows.
            if file != "LOCK" && file != "LOG" {
                copy_sized(&db.path().join(&file), &path.join(file), size).unwrap();
            }
        }
        let before = inventory(&path).unwrap();
        let snapshot = super::super::read_snapshot(&path).unwrap();
        assert_eq!(snapshot.records()["/opaque"], [0, 255, 0, 1]);
        assert_eq!(inventory(&path).unwrap(), before);
    }

    #[test]
    fn corrupted_table_fails_without_repairing_the_project() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path();
        {
            let db = DB::open_default(path).unwrap();
            db.put("/project/tag", b"ProjectV19").unwrap();
            db.flush().unwrap();
        }
        let (file, _) = project_files(path)
            .unwrap()
            .into_iter()
            .find(|(n, _)| n.to_string_lossy().ends_with(".sst"))
            .unwrap();
        let table = path.join(file);
        let mut data = fs::read(&table).unwrap();
        data[0] ^= 1;
        fs::write(&table, data).unwrap();
        let before = inventory(path).unwrap();
        assert!(extract(path).unwrap_err().contains("checksum"));
        assert_eq!(inventory(path).unwrap(), before);
    }
}
