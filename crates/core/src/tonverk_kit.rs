//! Editable offline instrument document. Audio stays on disk, never in history.
use digi_protocol::tonverk_instrument::{Instrument, InstrumentKind, KeyZone, DRUM_PITCHES};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KitDraft {
    pub format: u32,
    pub instrument: Instrument,
    pub labels: [String; 8],
    /// Mapping reference → source WAV. Bundle documents use relative paths;
    /// the file layer resolves them against the document when opening it.
    pub assets: BTreeMap<String, PathBuf>,
    pub source_firmware: Option<String>,
}

impl Default for KitDraft {
    fn default() -> Self {
        Self {
            format: 1,
            instrument: Instrument::new("New Tonverk kit".into()),
            labels: std::array::from_fn(|i| format!("Subtrack {}", i + 1)),
            assets: BTreeMap::new(),
            source_firmware: None,
        }
    }
}

impl KitDraft {
    pub fn validate(&self) -> Result<(), String> {
        if self.format != 1 {
            return Err(format!("Unsupported kit draft version {}", self.format));
        }
        self.instrument.validate(InstrumentKind::Drum, false)
    }

    pub fn zone(&self, slot: usize) -> Option<&KeyZone> {
        let pitch = *DRUM_PITCHES.get(slot)?;
        self.instrument.key_zones.iter().find(|z| z.pitch == pitch)
    }

    pub fn zone_mut(&mut self, slot: usize) -> &mut KeyZone {
        let pitch = DRUM_PITCHES[slot];
        let index = self
            .instrument
            .key_zones
            .iter()
            .position(|z| z.pitch == pitch)
            .unwrap_or_else(|| {
                self.instrument.key_zones.push(KeyZone::new(pitch));
                self.instrument.key_zones.len() - 1
            });
        &mut self.instrument.key_zones[index]
    }

    /// Reuse a source, but never alias two different files with the same basename.
    pub fn add_asset(&mut self, path: PathBuf) -> String {
        add_asset(&mut self.assets, path)
    }
}

pub(super) fn add_asset(assets: &mut BTreeMap<String, PathBuf>, path: PathBuf) -> String {
    if let Some((key, _)) = assets.iter().find(|(_, source)| **source == path) {
        return key.clone();
    }
    let original = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut key = original.clone();
    let mut n = 1;
    while assets.contains_key(&key) {
        key = format!("{n}-{original}");
        n += 1;
    }
    assets.insert(key.clone(), path);
    key
}
