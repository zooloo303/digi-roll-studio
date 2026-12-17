//! Offline Multi Player pilot. Only the caller chooses a library root and
//! destination. The native mapping is published last, after audio readback.
mod audio;
use super::tonverk_files::inspect_wave;
use digi_protocol::{
    tonverk_instrument::{Instrument, InstrumentKind},
    tonverk_sfz::{self, Mapping},
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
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

    pub fn export(&self, name: &str, destination: &Path) -> Result<Value, String> {
        if name.trim().is_empty()
            || name.len() > 32
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b" -_".contains(&b))
        {
            return Err("Use 1–32 ASCII letters, numbers, spaces, hyphens or underscores".into());
        }
        let instrument = self.mapping.instrument(name)?;
        let encoded = instrument.encode(InstrumentKind::Multi)?;
        if Instrument::parse(&encoded, InstrumentKind::Multi)? != instrument {
            return Err("Mapping changed during encoding".into());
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
            let parent = self.path.parent().ok_or("Missing SFZ parent")?;
            let mut assets = Vec::new();
            let mut originals = Vec::new();
            let mut converted = 0;
            for (region, zone) in self.mapping.regions.iter().zip(&instrument.key_zones) {
                let path = parent.join(&region.sample);
                let bytes = load(&self.root, &path, SAMPLE_LIMIT)?;
                let source_hash = hash(&bytes);
                originals.push((path, source_hash.clone()));
                let (input, wav) = audio::prepare(bytes, region.end)
                    .map_err(|e| format!("Line {}, {}: {e}", region.line, region.sample))?;
                let filename = &zone.velocity_layers[0].sample_slots[0].sample;
                write(filename, &wav)?;
                let output = inspect_wave(&destination.join(filename))?;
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
                assets.push(json!({"file": filename, "region": region, "source_sha256":source_hash, "input":input,
                    "sha256":hash(&wav), "output":output, "resampled":resampled}));
            }
            for (path, expected) in originals {
                if hash(&load(&self.root, &path, SAMPLE_LIMIT)?) != expected {
                    return Err(format!("Sample changed during export: {}", path.display()));
                }
            }
            if hash(&load(&self.root, &self.path, SFZ_LIMIT)?) != self.sha256 {
                return Err("SFZ changed during export".into());
            }
            let summary = json!({"name":name,"zones":assets.len(),"converted":converted,"omitted":self.mapping.omitted,
                "verified_midi_keys":128,"selection_model":"unique nearest root", "hardware_validated":false});
            let report = json!({"format":1, "summary":summary, "source_sha256":self.sha256,
                "mapping_sha256":hash(encoded.as_bytes()), "assets":assets,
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
}
