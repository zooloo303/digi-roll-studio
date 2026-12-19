//! Read the compact, portable manifest shared with the melodic review page.
//! All paths are relative to a separately chosen audio directory.
use serde::Deserialize;
use std::{
    collections::HashSet,
    fs::File,
    io::Read,
    path::{Component, Path, PathBuf},
};

pub(super) fn read<T: serde::de::DeserializeOwned>(path: &Path, max: u64) -> Result<T, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Select a regular JSON file.".into());
    }
    let mut buf = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    if buf.len() as u64 > max {
        return Err(format!(
            "{} exceeds the {} MiB limit",
            path.display(),
            max >> 20
        ));
    }
    serde_json::from_slice(&buf).map_err(|e| format!("{}: {e}", path.display()))
}

fn relative(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 4096
        && !path.contains(['\\', ':', '\0'])
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

#[derive(Deserialize, Debug, Clone)]
#[serde(from = "(String,u64,u32,u16,u16)")]
pub struct Asset {
    pub path: String,
    pub frames: u64,
    pub rate: u32,
    pub channels: u16,
    pub bits: u16,
}

impl From<(String, u64, u32, u16, u16)> for Asset {
    fn from((path, frames, rate, channels, bytes): (String, u64, u32, u16, u16)) -> Self {
        Self {
            path,
            frames,
            rate,
            channels,
            bits: bytes.saturating_mul(8),
        }
    }
}

impl Asset {
    pub fn resolve(&self, root: &Path) -> Result<PathBuf, String> {
        if !relative(&self.path) {
            return Err(format!("Invalid sample path {}", self.path));
        }
        let path = root
            .join(&self.path)
            .canonicalize()
            .map_err(|e| format!("{}: {e}", self.path))?;
        if !path.starts_with(root)
            || !path.is_file()
            || !path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("wav"))
        {
            return Err(format!(
                "Expected a WAV inside the selected audio folder: {}",
                self.path
            ));
        }
        Ok(path)
    }
}

#[derive(Deserialize)]
struct Assignment(
    usize,
    u8,
    u8,
    u8,
    u8,
    u8,
    u64,
    u64,
    u64,
    u64,
    u64,
    f64,
    f64,
    f64,
    u8,
    u32,
    u8,
);

#[derive(Deserialize)]
#[serde(untagged)]
enum Row {
    Audio([usize; 1]),
    Mapped(Assignment),
}

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(from = "Row")]
pub struct Zone {
    pub asset: usize,
    pub lo: u8,
    pub hi: u8,
    pub root: u8,
    pub lv: u8,
    pub hv: u8,
    pub start: u64,
    pub end: u64,
    pub loop_start: u64,
    pub loop_end: u64,
    pub crossfade: u64,
    pub tune: f64,
    pub pan: f64,
    pub db: f64,
    pub flags: u8,
    pub seq: u32,
    mapped: bool,
}
impl From<Row> for Zone {
    fn from(row: Row) -> Self {
        let mapped = matches!(row, Row::Mapped(_));
        let Assignment(
            asset,
            lo,
            hi,
            root,
            lv,
            hv,
            start,
            end,
            loop_start,
            loop_end,
            crossfade,
            tune,
            pan,
            db,
            flags,
            seq,
            _hold,
        ) = match row {
            Row::Mapped(a) => a,
            Row::Audio([asset]) => Assignment(
                asset, 60, 60, 60, 1, 127, 0, 0, 0, 0, 0, 0., 0., 0., 0, 0, 0,
            ),
        };
        Self {
            asset,
            lo,
            hi,
            root,
            lv,
            hv,
            start,
            end,
            loop_start,
            loop_end,
            crossfade,
            tune,
            pan,
            db,
            flags,
            seq,
            mapped,
        }
    }
}

type Examples = (usize, Vec<(String, u8, u8, u8, u8, u8)>);

/// Path, differing fields, assignment count and two sets of examples.
#[derive(Deserialize, Debug, Clone)]
pub struct Comparison(
    pub String,
    pub Vec<String>,
    pub usize,
    pub Examples,
    pub Examples,
);

#[derive(Deserialize, Debug, Clone)]
pub struct Item {
    #[serde(default)]
    pub alt: Option<Comparison>,
    #[serde(default)]
    pub omit: std::collections::BTreeMap<String, serde::de::IgnoredAny>,
    pub id: String,
    #[serde(rename = "n")]
    pub name: String,
    #[serde(rename = "l")]
    pub library: String,
    #[serde(rename = "c")]
    pub category: String,
    #[serde(rename = "t")]
    pub group: String,
    #[serde(rename = "f")]
    pub format: String,
    #[serde(rename = "p")]
    pub path: String,
    #[serde(rename = "s")]
    pub status: String,
    #[serde(default)]
    pub why: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub error: String,
    pub mb: u64,
    pub samples: usize,
    #[serde(rename = "z")]
    pub zones: Vec<Zone>,
    #[serde(skip)]
    pub(super) search: String,
}

#[derive(Deserialize)]
pub(super) struct Catalog {
    #[serde(rename = "a")]
    pub assets: Vec<Asset>,
    pub items: Vec<Item>,
}
pub(super) fn normalize(s: &str) -> String {
    s.to_lowercase().replace('_', " ")
}
impl Catalog {
    pub fn load(path: &Path) -> Result<Self, String> {
        let mut catalog: Catalog = read(path, 32 << 20)?;
        if catalog.items.is_empty()
            || catalog.items.len() > 50_000
            || catalog.assets.len() > 250_000
        {
            return Err("The catalog is empty or exceeds library limits.".into());
        }
        for a in &catalog.assets {
            if !relative(&a.path)
                || !a.path.to_ascii_lowercase().ends_with(".wav")
                || !(1..=100_000_000).contains(&a.frames)
                || !matches!(a.rate, 44100 | 48000)
                || !matches!(a.channels, 1 | 2)
                || !matches!(a.bits, 16 | 24)
            {
                return Err(format!("Invalid source metadata for {}", a.path));
            }
        }
        let mut ids = HashSet::new();
        for item in &mut catalog.items {
            if !relative(&item.path)
                || item.name.trim().is_empty()
                || item.id.is_empty()
                || item.id.len() > 128
                || !ids.insert(item.id.clone())
                || item.zones.is_empty()
                || item.zones.len() > 4096
                || item.mb > 1 << 40
                || !matches!(item.format.as_str(), "WAV" | "SFZ" | "EXS" | "ADG")
                || !matches!(item.status.as_str(), "Ready" | "Review" | "Blocked")
            {
                return Err(format!("Invalid or duplicate catalog entry {}", item.name));
            }
            let mut used = HashSet::new();
            for z in &mut item.zones {
                let a = catalog
                    .assets
                    .get(z.asset)
                    .ok_or_else(|| format!("Missing WAV reference in {}", item.name))?;
                used.insert(z.asset);
                if !z.mapped {
                    z.end = a.frames
                }
                // Keep blocked patches inspectable while constraining preview reads.
                if z.end > a.frames && item.status == "Blocked" {
                    z.end = a.frames
                }
                if z.mapped == (item.format == "WAV")
                    || z.lo > z.hi
                    || z.hi > 127
                    || z.root > 127
                    || z.lv == 0
                    || z.lv > z.hv
                    || z.hv > 127
                    || z.start >= z.end
                    || z.end > a.frames
                    || z.tune.abs() > 12700.
                    || z.pan.abs() > 100.
                    || z.db.abs() > 144.
                    || (z.loop_end == 0 && z.loop_start != 0)
                    || (z.loop_end != 0
                        && !(z.start <= z.loop_start
                            && z.loop_start < z.loop_end
                            && z.loop_end <= z.end))
                {
                    return Err(format!(
                        "Invalid key, velocity or time range in {}",
                        item.name
                    ));
                }
            }
            if used.len() != item.samples {
                return Err(format!("WAV count mismatch in {}", item.name));
            }
            item.search = normalize(&format!(
                "{} {} {} {} {} {}",
                item.name,
                item.library,
                item.category,
                item.path,
                item.format,
                item.tags.join(" ")
            ));
        }
        catalog.items.sort_by(|a, b| {
            (&a.library, &a.category, &a.name).cmp(&(&b.library, &b.category, &b.name))
        });
        Ok(catalog)
    }
}
