//! Independent pitched instrument in Kit Builder. Never store PCM in history.
use digi_protocol::tonverk_instrument::{Instrument, InstrumentKind, KeyZone, VelocityLayer};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MultiDraft {
    pub format: u32,
    pub instrument: Instrument,
    pub assets: BTreeMap<String, PathBuf>,
    /// Original SFZ intent follows a sample through reordering and root edits.
    #[serde(default)]
    pub sources: BTreeMap<String, SourceRegion>,
    #[serde(default)]
    pub omitted: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceRegion {
    pub root: u8,
    pub low: u8,
    pub high: u8,
    pub end: Option<u64>,
    pub sha256: String,
}

impl Default for MultiDraft {
    fn default() -> Self {
        Self {
            format: 1,
            instrument: Instrument::new("New instrument".into()),
            assets: BTreeMap::new(),
            sources: BTreeMap::new(),
            omitted: BTreeMap::new(),
        }
    }
}

impl MultiDraft {
    pub fn validate(&self) -> Result<(), String> {
        if self.format != 1 {
            return Err(format!("Unsupported multisample version {}", self.format));
        }
        self.instrument.validate(InstrumentKind::Multi, false)
    }
    pub fn index(&self, pitch: u8) -> Option<usize> {
        self.instrument
            .key_zones
            .iter()
            .position(|z| z.pitch == pitch)
    }
    /// A tie is displayed explicitly rather than inventing a device tie rule.
    pub fn nearest(&self, key: u8) -> Vec<u8> {
        let zones = &self.instrument.key_zones;
        let Some(distance) = zones.iter().map(|z| z.pitch.abs_diff(key)).min() else {
            return vec![];
        };
        zones
            .iter()
            .filter(|z| z.pitch.abs_diff(key) == distance)
            .map(|z| z.pitch)
            .collect()
    }
    pub fn add_zone(&mut self, pitch: u8) -> Result<(), String> {
        self.check_free(pitch)?;
        let mut zone = KeyZone::new(pitch);
        zone.velocity_layers.push(VelocityLayer::new(0.49411765));
        self.instrument.key_zones.push(zone);
        self.instrument.key_zones.sort_by_key(|z| z.pitch);
        Ok(())
    }
    fn check_free(&self, pitch: u8) -> Result<(), String> {
        if pitch > 127 || self.index(pitch).is_some() {
            return Err(format!(
                "MIDI {pitch} is unavailable. Choose an unused key."
            ));
        }
        Ok(())
    }
    pub fn move_zone(&mut self, old: u8, new: u8) -> Result<(), String> {
        let index = self.index(old).ok_or("Select a zone first")?;
        if old == new {
            return Ok(());
        }
        self.check_free(new)?;
        let zone = &mut self.instrument.key_zones[index];
        let center = zone.key_center + f64::from(new) - f64::from(old);
        if !(0.0..=127.0).contains(&center) {
            return Err("The new key centre would be outside MIDI range".into());
        }
        zone.pitch = new;
        zone.key_center = center;
        self.instrument.key_zones.sort_by_key(|z| z.pitch);
        Ok(())
    }
    pub fn add_asset(&mut self, path: PathBuf) -> String {
        super::tonverk_kit::add_asset(&mut self.assets, path)
    }
    pub fn prune(&mut self) {
        let used: BTreeSet<_> = self
            .instrument
            .key_zones
            .iter()
            .flat_map(|z| &z.velocity_layers)
            .flat_map(|l| &l.sample_slots)
            .map(|s| &s.sample)
            .collect();
        self.assets.retain(|k, _| used.contains(k));
        self.sources.retain(|k, _| used.contains(k));
    }
}
