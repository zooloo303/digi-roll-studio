//! Tonverk exposes storage separately from MIDI. Only probe volume roots and
//! named user folders. Never open a database on the volume or overwrite files.
mod panel;
#[cfg(test)]
pub(in crate::ui) mod project;
pub(super) use panel::DiskPanel;

use super::{tonverk_files, tonverk_multi, tonverk_project};
use digi_core::{tonverk_kit::KitDraft, tonverk_multi::MultiDraft};
use digi_protocol::tonverk_project::Snapshot;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::Arc,
};

const PROJECTS: &str = "User/Projects";
const DRUMS: &str = "User/Drum Sets";
const MULTI: &str = "User/Multi-sampled Instruments";

#[cfg(target_os = "macos")]
fn volumes() -> Vec<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let Ok(parent) = fs::metadata("/Volumes") else {
        return vec![];
    };
    fs::read_dir("/Volumes")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            entry
                .metadata()
                .is_ok_and(|m| m.is_dir() && m.dev() != parent.dev())
        })
        .map(|entry| entry.path())
        .collect()
}

#[cfg(windows)]
fn volumes() -> Vec<PathBuf> {
    // Skip unmapped letters and network drives.
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    // SAFETY: no arguments. GetDriveTypeW receives a terminated drive root.
    let drives = unsafe { GetLogicalDrives() };
    (b'A'..=b'Z')
        .filter(|c| drives & (1 << (c - b'A')) != 0)
        .filter(|&c| {
            let root = [u16::from(c), 58, 92, 0];
            matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3)
        })
        .map(|c| PathBuf::from(format!("{}:/", char::from(c))))
        .collect()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn volumes() -> Vec<PathBuf> {
    fs::read_to_string("/proc/self/mountinfo")
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.split_whitespace().nth(4))
        .filter(|root| {
            ["/media/", "/run/media/", "/mnt/"]
                .iter()
                .any(|p| root.starts_with(p))
        })
        .map(|root| PathBuf::from(root.replace(r"\040", " ").replace(r"\134", "\\")))
        .collect()
}

fn directory(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

#[cfg(unix)]
fn volume_id(root: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    Some(fs::metadata(root).ok()?.dev())
}

// A removable drive can be replaced at the same letter between two scans.
// Read the serial from the mounted filesystem, including for directory mounts.
#[cfg(windows)]
fn volume_id(root: &Path) -> Option<u64> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS,
    };

    let dir = File::options()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(root)
        .ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: dir owns the live handle and info is writable throughout the call.
    let ok = unsafe { GetFileInformationByHandle(dir.as_raw_handle(), &mut info) };
    (ok != 0 && info.dwVolumeSerialNumber != 0).then_some(u64::from(info.dwVolumeSerialNumber))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Card {
    root: PathBuf,
    volume_id: u64,
}

impl Card {
    pub(super) fn discover() -> Vec<Self> {
        let mut cards: Vec<_> = volumes().into_iter().filter_map(Self::detect).collect();
        cards.sort_by(|a, b| a.root.cmp(&b.root));
        cards
    }

    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    pub(super) fn detect(root: PathBuf) -> Option<Self> {
        // A volume name alone is ambiguous, and a card can be renamed.
        if !directory(&root)
            || !["User", PROJECTS, DRUMS, MULTI]
                .iter()
                .all(|p| directory(&root.join(p)))
        {
            return None;
        }
        Some(Self {
            volume_id: volume_id(&root)?,
            root,
        })
    }

    pub(super) fn check(&self) -> Result<(), String> {
        if Self::detect(self.root.clone()).as_ref() != Some(self) {
            return Err("Tonverk disk disconnected or changed. Reconnect and try again.".into());
        }
        Ok(())
    }

    pub(super) fn projects(&self) -> Result<Vec<String>, String> {
        self.check()?;
        let mut names = Vec::new();
        for entry in fs::read_dir(self.root.join(PROJECTS)).map_err(error)? {
            let entry = entry.map_err(error)?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if !name.starts_with('.')
                && entry.file_type().map_err(error)?.is_dir()
                && fs::symlink_metadata(entry.path().join("CURRENT")).is_ok_and(|m| m.is_file())
            {
                names.push(name);
            }
        }
        names.sort();
        Ok(names)
    }

    fn copy_project(&self, name: &str, destination: &Path) -> Result<(), String> {
        if !self.projects()?.iter().any(|p| p == name) {
            return Err("This saved project is no longer available.".into());
        }
        let source = self.root.join(PROJECTS).join(name);
        let files = project_files(&source)?;
        for (filename, size) in &files {
            copy_verified(&source.join(filename), &destination.join(filename), *size)?;
        }
        self.check()?;
        if project_files(&source)? != files {
            return Err("The project changed during import. Please retry.".into());
        }
        Ok(())
    }

    pub(super) fn snapshot(&self, name: &str) -> Result<Snapshot, String> {
        let temp = tempfile::tempdir().map_err(error)?;
        self.copy_project(name, temp.path())?;
        // Only the verified local copy goes to the reader process.
        tonverk_project::read_snapshot(temp.path()).map_err(|e| format!("{name} — {e}"))
    }
}

fn error(e: io::Error) -> String {
    e.to_string()
}

pub(super) fn project_files(dir: &Path) -> Result<Vec<(std::ffi::OsString, u64)>, String> {
    if !directory(dir) {
        return Err("Expected a saved project directory.".into());
    }
    let mut total = 0u64;
    let mut files = vec![];
    for entry in fs::read_dir(dir).map_err(error)? {
        let entry = entry.map_err(error)?;
        let meta = entry.metadata().map_err(error)?;
        if !meta.is_file() {
            return Err("A project must contain only regular files.".into());
        }
        total = total.saturating_add(meta.len());
        if files.len() >= 4096 || total > 512 << 20 {
            return Err("Project exceeds 4096 files or 512 MiB.".into());
        }
        files.push((entry.file_name(), meta.len()));
    }
    files.sort();
    Ok(files)
}

pub(super) fn file_hash(path: &Path, size: u64) -> Result<[u8; 32], String> {
    let mut digest = Sha256::new();
    let mut file = File::open(path).map_err(error)?.take(size + 1);
    if io::copy(&mut file, &mut digest).map_err(error)? != size {
        return Err(format!("Size changed for {}", path.display()));
    }
    Ok(digest.finalize().into())
}

/// For a private database copy, the caller compares the entire inventory
/// before opening and again after closing. Other transfers use copy_verified.
pub(super) fn copy_sized(from: &Path, to: &Path, size: u64) -> Result<(), String> {
    let mut input = File::open(from).map_err(error)?.take(size + 1);
    let mut output = File::create_new(to).map_err(error)?;
    if io::copy(&mut input, &mut output).map_err(error)? != size {
        return Err(format!("File changed while copying {}", from.display()));
    }
    output.sync_all().map_err(error)
}

pub(super) fn copy_verified(from: &Path, to: &Path, size: u64) -> Result<(), String> {
    copy_sized(from, to, size)?;
    if file_hash(from, size)? != file_hash(to, size)? {
        return Err(format!("Readback failed for {}", to.display()));
    }
    Ok(())
}

fn validate_folder(folder: &str) -> Result<(), String> {
    if folder.is_empty()
        || folder.len() > 64
        || folder.trim() != folder
        || folder.starts_with('.')
        || folder.ends_with('.')
        || folder.chars().any(char::is_control)
        || folder.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
    {
        return Err("Use a short folder name without separators or reserved characters.".into());
    }
    Ok(())
}

#[derive(Clone)]
pub(super) enum Export {
    Kit(Arc<KitDraft>),
    Multi(Arc<MultiDraft>),
}

impl Export {
    fn name(&self) -> &str {
        match self {
            Self::Kit(d) => &d.instrument.name,
            Self::Multi(d) => &d.instrument.name,
        }
    }

    fn destination(&self, card: &Card, folder: &str) -> Result<PathBuf, String> {
        validate_folder(folder)?;
        let library = match self {
            Self::Kit(_) => DRUMS,
            Self::Multi(_) => MULTI,
        };
        Ok(card.root.join(library).join(folder))
    }

    fn send(&self, card: &Card, folder: &str) -> Result<PathBuf, String> {
        let dest = self.destination(card, folder)?;
        card.check()?;
        let temp = tempfile::tempdir().map_err(error)?;
        let stage = temp.path().join("bundle");
        let extension = match self {
            Self::Kit(draft) => {
                tonverk_files::export_bundle(draft, &stage)?;
                "eldrum"
            }
            Self::Multi(draft) => {
                tonverk_multi::export_instrument(draft, &stage)?;
                "elmulti"
            }
        };
        let mut files = Vec::new();
        for entry in fs::read_dir(&stage).map_err(error)? {
            let path = entry.map_err(error)?.path();
            if path
                .extension()
                .is_some_and(|ext| ext == "wav" || ext == extension)
            {
                files.push(path);
            }
        }
        // Publish the native mapping last. Never upload DRS drafts or reports.
        files.sort_by_key(|p| p.extension().is_some_and(|ext| ext == extension));
        card.check()?;
        fs::create_dir(&dest)
            .map_err(|e| format!("Choose a new folder. {} ({e})", dest.display()))?;
        for path in files {
            card.check()?;
            let target = dest.join(path.file_name().unwrap());
            let len = fs::metadata(&path).map_err(error)?.len();
            copy_verified(&path, &target, len)
                .map_err(|e| format!("Incomplete export to {}. {e}", dest.display()))?;
        }
        card.check()?;
        Ok(dest)
    }
}

#[cfg(test)]
mod tests;
