//! Multi Player file operations. Only the caller chooses a library root and
//! destination. The native mapping is published last, after audio readback.
mod audio;
mod browse;
mod display;
mod editor;
mod library;
mod monitor;
use super::tonverk_files::{
    inspect_wave, read_document, read_wave, resolve_sample, validate_region, WaveInfo,
};
use digi_core::tonverk_multi::{MultiDraft, SourceRegion};
use digi_protocol::{
    tonverk_instrument::{Instrument, InstrumentKind},
    tonverk_sfz::{self, Mapping},
};
pub use editor::MultiPanel;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Cursor;
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

const SFZ_LIMIT: u64 = 4 << 20;
const SAMPLE_LIMIT: u64 = 16 << 20;

fn load(root: &Path, path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let source = path
        .canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if !source.starts_with(root) || !source.is_file() {
        return Err(format!(
            "Expected a file inside the library: {}",
            path.display()
        ));
    }
    let mut bytes = Vec::new();
    File::open(source)
        .and_then(|f| f.take(limit + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Err(format!("File exceeds {limit} bytes: {}", path.display()));
    }
    Ok(bytes)
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub struct Source {
    root: PathBuf,
    path: PathBuf,
    sha256: String,
    mapping: Mapping,
}

impl Source {
    pub fn open(library: &Path, sfz: &Path) -> Result<Self, String> {
        let root = library.canonicalize().map_err(|e| e.to_string())?;
        let path = sfz.canonicalize().map_err(|e| e.to_string())?;
        let bytes = load(&root, &path, SFZ_LIMIT)?;
        let mapping = tonverk_sfz::parse(std::str::from_utf8(&bytes).map_err(|e| e.to_string())?)?;
        Ok(Self {
            root,
            path,
            sha256: hash(&bytes),
            mapping,
        })
    }

    /// Syntactic inventory only. Reading samples is reserved for export.
    pub fn inventory(&self) -> Value {
        json!({"regions": self.mapping.regions.len(), "omitted": self.mapping.omitted,
               "unsupported": self.mapping.blockers, "mapping_error": self.mapping.instrument("Preview").err()})
    }

    pub fn draft(&self, name: &str) -> Result<MultiDraft, String> {
        let mut draft = MultiDraft {
            instrument: self.mapping.instrument(name)?,
            omitted: self.mapping.omitted.clone(),
            ..Default::default()
        };
        let parent = self.path.parent().ok_or("Missing SFZ parent")?;
        for (region, zone) in self.mapping.regions.iter().zip(&draft.instrument.key_zones) {
            let path = parent.join(&region.sample);
            let bytes = load(&self.root, &path, SAMPLE_LIMIT)?;
            let (info, _) = read_wave(&mut Cursor::new(&bytes), bytes.len() as u64, true)
                .map_err(|e| format!("{}: {e}", region.sample))?;
            if let Some(end) = region.end {
                if end != info.frames {
                    return Err(format!(
                        "Line {}, {}: SFZ end {end} differs from {} WAV frames",
                        region.line, region.sample, info.frames
                    ));
                }
            }
            let key = &zone.velocity_layers[0].sample_slots[0].sample;
            draft
                .assets
                .insert(key.clone(), path.canonicalize().map_err(|e| e.to_string())?);
            draft.sources.insert(
                key.clone(),
                SourceRegion {
                    root: region.root,
                    low: region.low,
                    high: region.high,
                    end: region.end,
                    sha256: hash(&bytes),
                },
            );
        }
        self.unchanged()?;
        Ok(draft)
    }
    fn unchanged(&self) -> Result<(), String> {
        if hash(&load(&self.root, &self.path, SFZ_LIMIT)?) != self.sha256 {
            return Err("SFZ changed during export".into());
        }
        Ok(())
    }
    pub fn export(&self, name: &str, destination: &Path) -> Result<Value, String> {
        write_bundle(&self.draft(name)?, destination, Some(self))
    }
}

/// Native paths and portable draft references must stay inside the selected folder.
pub fn import_instrument(path: &Path) -> Result<MultiDraft, String> {
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    let parent = path.parent().ok_or("Missing instrument folder")?;
    let text = read_document(&path)?;
    let mut draft = if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("elmulti"))
    {
        let instrument = Instrument::parse(&text, InstrumentKind::Multi)?;
        let mut draft = MultiDraft {
            instrument,
            ..Default::default()
        };
        for slot in draft
            .instrument
            .key_zones
            .iter()
            .flat_map(|z| &z.velocity_layers)
            .flat_map(|l| &l.sample_slots)
        {
            draft
                .assets
                .insert(slot.sample.clone(), PathBuf::from(&slot.sample));
        }
        draft
    } else if path.to_string_lossy().ends_with(".drs-multi.json") {
        serde_json::from_str::<MultiDraft>(&text).map_err(|e| e.to_string())?
    } else {
        return Err("Choose an .elmulti or .drs-multi.json file".into());
    };
    draft.validate()?;
    for value in draft.assets.values_mut() {
        *value = resolve_sample(parent, value.to_str().ok_or("Non-UTF8 sample path")?)?;
    }
    Ok(draft)
}

fn read_asset(path: &Path) -> Result<Vec<u8>, String> {
    let canonical = path
        .canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    load(
        canonical.parent().ok_or("Missing WAV folder")?,
        &canonical,
        SAMPLE_LIMIT,
    )
}

pub fn inspect_source(path: &Path) -> Result<WaveInfo, String> {
    let mut file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let len = file.metadata().map_err(|e| e.to_string())?.len();
    if len > SAMPLE_LIMIT {
        return Err("Source WAV exceeds 16 MiB".into());
    }
    read_wave(&mut file, len, true).map(|(info, _)| info)
}

pub fn diagnostics(draft: &MultiDraft) -> Vec<String> {
    let mut issues = Vec::new();
    if let Err(e) = draft.instrument.validate(InstrumentKind::Multi, true) {
        issues.push(e);
    }
    let mut checked = BTreeMap::new();
    for slot in draft
        .instrument
        .key_zones
        .iter()
        .flat_map(|z| &z.velocity_layers)
        .flat_map(|l| &l.sample_slots)
    {
        let result = checked.entry(&slot.sample).or_insert_with(|| {
            let path = draft
                .assets
                .get(&slot.sample)
                .ok_or("Missing WAV reference")?;
            let info = inspect_source(path)?;
            if let Some(region) = draft.sources.get(&slot.sample) {
                if hash(&read_asset(path)?) != region.sha256 {
                    return Err(
                        "WAV changed since import. Replace it or reimport the instrument."
                            .to_string(),
                    );
                }
            }
            Ok(info)
        });
        let check = match result {
            Ok(info) => check_region(slot, info),
            Err(e) => Err(e.clone()),
        };
        if let Err(e) = check {
            issues.push(format!("{}: {e}", slot.sample));
        }
    }
    issues
}

fn check_region(
    slot: &digi_protocol::tonverk_instrument::SampleSlot,
    info: &WaveInfo,
) -> Result<(), String> {
    if info.sample_rate != 48000 && !slot.extra.is_empty() {
        return Err("Use 48 kHz for slots with native trim, loop or additional settings".into());
    }
    validate_region(slot, info.frames)?;
    let point = |key: &str| slot.extra.get(key).and_then(|v| v.as_integer());
    let start = point("trim-start").unwrap_or(0);
    let end = point("trim-end").unwrap_or(info.frames as i64);
    if start >= end {
        return Err("Trim must contain audio".into());
    }
    if let (Some(a), Some(b)) = (point("loop-start"), point("loop-end")) {
        if a < start || b > end || a >= b || point("loop-crossfade").unwrap_or(0) > b - a {
            return Err("Check loop bounds and crossfade against the trimmed sample".into());
        }
    }
    Ok(())
}

pub fn export_instrument(draft: &MultiDraft, destination: &Path) -> Result<Value, String> {
    write_bundle(draft, destination, None)
}

/// The command-line pilot and editor use the same resampler and verified writer.
fn write_bundle(
    draft: &MultiDraft,
    destination: &Path,
    source: Option<&Source>,
) -> Result<Value, String> {
    draft.validate()?;
    draft.instrument.validate(InstrumentKind::Multi, true)?;
    let name = draft.instrument.name.trim();
    if name.len() > 64
        || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || name.chars().any(char::is_control)
        || name.ends_with('.')
    {
        return Err(
            "Choose a short instrument name without file separators or reserved characters".into(),
        );
    }
    fs::create_dir(destination).map_err(|e| format!("Choose a new output folder: {e}"))?;
    let mut created = Vec::new();
    let mut write = |filename: &str, bytes: &[u8]| -> Result<(), String> {
        let target = destination.join(filename);
        let mut file = File::create_new(&target).map_err(|e| e.to_string())?;
        created.push(target.clone());
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        if fs::read(&target).map_err(|e| e.to_string())? != bytes {
            return Err(format!("Readback failed: {filename}"));
        }
        Ok(())
    };
    let result = (|| {
        let mut portable = draft.clone();
        portable.assets.clear();
        portable.sources.clear();
        let mut files = BTreeMap::<String, (String, WaveInfo)>::new();
        let mut originals = Vec::new();
        let mut assets = Vec::new();
        let mut converted = 0;
        for (index, zone) in portable.instrument.key_zones.iter_mut().enumerate() {
            let mut number = 0;
            for slot in zone
                .velocity_layers
                .iter_mut()
                .flat_map(|l| &mut l.sample_slots)
            {
                let key = &slot.sample;
                if let Some((filename, info)) = files.get(key) {
                    check_region(slot, info)?;
                    slot.sample = filename.clone();
                    continue;
                }
                let path = draft
                    .assets
                    .get(key)
                    .ok_or_else(|| format!("Missing WAV: {key}"))?;
                let bytes = read_asset(path)?;
                let original_hash = hash(&bytes);
                let intent = draft.sources.get(key);
                if intent.is_some_and(|r| r.sha256 != original_hash) {
                    return Err(format!(
                        "Sample changed since import: {key}. Relink or reimport it."
                    ));
                }
                originals.push((path, original_hash.clone()));
                let (input, wav) = audio::prepare(bytes, intent.and_then(|r| r.end))
                    .map_err(|e| format!("{key}: {e}"))?;
                check_region(slot, &input).map_err(|e| format!("{key}: {e}"))?;
                if wav.len() as u64 > SAMPLE_LIMIT {
                    return Err(format!(
                        "{key}: converted WAV exceeds the 16 MiB re-import limit"
                    ));
                }
                number += 1;
                let filename = if number == 1 {
                    format!("Key-{:03}.wav", zone.pitch)
                } else {
                    format!("Key-{:03}-{number:03}.wav", zone.pitch)
                };
                write(&filename, &wav)?;
                let output = inspect_wave(&destination.join(&filename))?;
                let resampled = input.sample_rate != output.sample_rate;
                if resampled {
                    converted += 1;
                }
                if input.channels != output.channels
                    || output.frames
                        != (input.frames * 48000 + u64::from(input.sample_rate) / 2)
                            / u64::from(input.sample_rate)
                    || (resampled && output.bits != 24)
                {
                    return Err(format!(
                        "Audio dimensions changed unexpectedly for {filename}"
                    ));
                }
                let sha = hash(&wav);
                let region = if let Some(s) = source {
                    json!(s.mapping.regions[index])
                } else {
                    json!(intent)
                };
                assets.push(json!({"file": filename,"region":region,"source_sha256":original_hash,"input":input,"sha256":sha,"output":output,"resampled":resampled}));
                if let Some(r) = intent {
                    portable.sources.insert(
                        filename.clone(),
                        SourceRegion {
                            sha256: sha,
                            end: Some(output.frames),
                            ..r.clone()
                        },
                    );
                }
                portable
                    .assets
                    .insert(filename.clone(), filename.clone().into());
                files.insert(key.clone(), (filename.clone(), input));
                slot.sample = filename;
            }
        }
        for (path, expected) in originals {
            if hash(&read_asset(path)?) != expected {
                return Err(format!("Sample changed during export: {}", path.display()));
            }
        }
        if let Some(s) = source {
            s.unchanged()?;
        }
        let encoded = portable.instrument.encode(InstrumentKind::Multi)?;
        if Instrument::parse(&encoded, InstrumentKind::Multi)? != portable.instrument {
            return Err("Mapping changed during encoding".into());
        }
        let mut summary = json!({"name":name,"zones":portable.instrument.key_zones.len(),"converted":converted,"omitted":draft.omitted,"hardware_validated":false});
        if source.is_some() {
            summary["verified_midi_keys"] = json!(128);
            summary["selection_model"] = json!("unique nearest root");
        } else {
            let document = serde_json::to_vec_pretty(&portable).map_err(|e| e.to_string())?;
            if document.len() > SFZ_LIMIT as usize || encoded.len() > SFZ_LIMIT as usize {
                return Err("Instrument exceeds the 4 MiB import limit".into());
            }
            write(&format!("{name}.drs-multi.json"), &document)?;
        }
        let report = json!({"format":1,"summary":summary,"source_sha256":source.map(|s|&s.sha256),
            "mapping_sha256":hash(encoded.as_bytes()),"assets":assets,
            "conversion":"44.1 to 48 kHz, 128-tap Blackman sinc, nearest frame count, PCM24, no normalization. 48 kHz passed through."});
        write(
            "manifest.json",
            &serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
        )?;
        write(&format!("{name}.elmulti"), encoded.as_bytes())?;
        Ok(summary)
    })();
    if result.is_err() {
        for file in created {
            let _ = fs::remove_file(file);
        }
        let _ = fs::remove_dir(destination);
    }
    result
}
