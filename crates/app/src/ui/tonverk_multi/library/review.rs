//! Listening decisions use the same ID-keyed JSON as the standalone player.
use super::catalog::{self, Catalog};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub(super) const LABELS: [&str; 4] = ["Unreviewed", "Keep", "Revisit", "Skip"];

#[derive(Deserialize, Serialize, Clone, PartialEq, Eq)]
pub(super) struct Choice {
    pub mark: String,
    #[serde(default)]
    pub note: String,
}
impl Default for Choice {
    fn default() -> Self {
        Self {
            mark: LABELS[0].to_string(),
            note: String::new(),
        }
    }
}
pub(super) type Choices = BTreeMap<String, Choice>;

pub(super) fn mark<'a>(reviews: &'a Choices, id: &str) -> &'a str {
    reviews.get(id).map_or(LABELS[0], |c| c.mark.as_str())
}

#[derive(Default, Serialize, Deserialize, Clone)]
pub(super) struct Config {
    pub catalog: PathBuf,
    pub root: PathBuf,
}
fn config_dir() -> Result<PathBuf, String> {
    digi_protocol::backup_stash::app_data_dir()
        .map(|d| d.join("melodic-library"))
        .map_err(|e| e.to_string())
}
impl Config {
    pub fn load() -> Result<Self, String> {
        let mut config = Self::default();
        let path = config_dir()?.join("config.json");
        if path.try_exists().map_err(|e| e.to_string())? {
            config = catalog::read(&path, 1 << 20)?;
        }
        if let Some(p) = std::env::var_os("DRS_MELODIC_CATALOG") {
            config.catalog = p.into()
        }
        if let Some(p) = std::env::var_os("DRS_MELODIC_AUDIO_ROOT") {
            config.root = p.into()
        }
        Ok(config)
    }
    pub fn save(&self) -> Result<(), String> {
        save_json(&config_dir()?.join("config.json"), self)
    }
    pub fn review_file(&self) -> Result<PathBuf, String> {
        let hash = Sha256::digest(self.catalog.as_os_str().as_encoded_bytes());
        Ok(config_dir()?.join(format!("choices-{hash:x}.json")))
    }
}

fn atomic_write(path: &Path, data: &[u8]) -> Result<(), String> {
    let folder = path.parent().ok_or("Choose a file in a folder")?;
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let mut f = tempfile::NamedTempFile::new_in(folder).map_err(|e| e.to_string())?;
    f.write_all(data)
        .and_then(|_| f.persist(path).map(|_| ()).map_err(|e| e.error))
        .map_err(|e| format!("Could not save {}: {e}", path.display()))
}
pub(super) fn save_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    atomic_write(
        path,
        &serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?,
    )
}

pub(super) fn read_choices(path: &Path) -> Result<Choices, String> {
    let data: Choices = catalog::read(path, 16 << 20)?;
    if data
        .values()
        .any(|c| !LABELS.contains(&c.mark.as_str()) || c.note.chars().count() > 700)
    {
        return Err("Unknown review status or listening note over 700 characters.".into());
    }
    Ok(data)
}

pub(super) fn merge(
    existing: &mut Choices,
    mut incoming: Choices,
    catalog: &Catalog,
) -> Result<usize, String> {
    let available: HashSet<_> = catalog.items.iter().map(|i| i.id.as_str()).collect();
    incoming.retain(|key, _| available.contains(key.as_str()));
    let count = incoming.len();
    if count == 0 {
        return Err("No matching instruments in this review file.".into());
    }
    existing.append(&mut incoming);
    Ok(count)
}

fn field(s: &str) -> String {
    let guard = if s.trim_start().starts_with(['=', '+', '-', '@']) {
        "'"
    } else {
        ""
    };
    format!("\"{guard}{}\"", s.replace('"', "\"\""))
}
pub(super) fn csv(path: &Path, reviews: &Choices, catalog: &Catalog) -> Result<(), String> {
    let mut out =
        "\u{feff}Choice,Library,Category,Instrument,Status,Listening note,Source\r\n".to_string();
    for item in &catalog.items {
        if let Some(c) = reviews.get(&item.id) {
            let row = [
                &c.mark,
                &item.library,
                &item.category,
                &item.name,
                &item.status,
                &c.note,
                &item.path,
            ];
            out.push_str(&row.map(|s| field(s)).join(","));
            out.push_str("\r\n");
        }
    }
    atomic_write(path, out.as_bytes())
}
