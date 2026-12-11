//! Tonverk's text instrument mapping, independent of MIDI and project databases.
//! Schema reference: elmconv d2f515453a8670a65e8a5efafd639379023f2c50,
//! docs/ELMULTI_FORMAT_SPEC.md. Independently implemented; no converter code used.
//! Unknown fields and strategy strings survive semantic round trips. Comments
//! and formatting do not. Hardware acceptance is tracked in TONVERK-KIT-VALIDATION.md.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const DRUM_PITCHES: [u8; 8] = [60, 62, 64, 65, 67, 69, 71, 72];
pub type Extra = BTreeMap<String, toml::Value>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstrumentKind {
    Drum,
    Multi,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct Instrument {
    pub version: u32,
    pub name: String,
    #[serde(default)]
    pub key_zones: Vec<KeyZone>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct KeyZone {
    pub pitch: u8,
    pub key_center: f64,
    #[serde(default)]
    pub velocity_layers: Vec<VelocityLayer>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct VelocityLayer {
    /// Native normalized centre. Never quantized on import or untouched export.
    pub velocity: f64,
    pub strategy: String,
    #[serde(default)]
    pub sample_slots: Vec<SampleSlot>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SampleSlot {
    pub sample: String,
    /// Includes loop/trim fields. Assignment and reordering move the whole slot.
    #[serde(flatten)]
    pub extra: Extra,
}

impl SampleSlot {
    pub fn new(sample: String) -> Self {
        Self {
            sample,
            extra: Extra::new(),
        }
    }
}

impl VelocityLayer {
    pub fn new(velocity: f64) -> Self {
        Self {
            velocity,
            strategy: "Forward".into(),
            sample_slots: Vec::new(),
            extra: Extra::new(),
        }
    }
}

impl KeyZone {
    pub fn new(pitch: u8) -> Self {
        Self {
            pitch,
            key_center: f64::from(pitch),
            velocity_layers: Vec::new(),
            extra: Extra::new(),
        }
    }
}

impl Instrument {
    pub fn new(name: String) -> Self {
        Self {
            version: 0,
            name,
            key_zones: Vec::new(),
            extra: Extra::new(),
        }
    }

    pub fn parse(text: &str, kind: InstrumentKind) -> Result<Self, String> {
        let instrument: Self =
            toml::from_str(text).map_err(|e| format!("Invalid instrument TOML: {e}"))?;
        instrument.validate(kind, false)?;
        Ok(instrument)
    }

    pub fn encode(&self, kind: InstrumentKind) -> Result<String, String> {
        self.validate(kind, true)?;
        let header = match kind {
            InstrumentKind::Drum => "# ELEKTRON DRUM SET MAPPING FORMAT\n",
            InstrumentKind::Multi => "# ELEKTRON MULTI-SAMPLE MAPPING FORMAT\n",
        };
        Ok(format!(
            "{header}{}",
            toml::to_string(self).map_err(|e| e.to_string())?
        ))
    }

    /// Drafts may contain empty zones/layers; a native export must be playable.
    pub fn validate(&self, kind: InstrumentKind, exporting: bool) -> Result<(), String> {
        if self.version != 0 {
            return Err(format!(
                "Unsupported Tonverk mapping version {}",
                self.version
            ));
        }
        if exporting && (self.name.trim().is_empty() || self.key_zones.is_empty()) {
            return Err("Name the kit and assign at least one sample before exporting".into());
        }
        let mut pitches = BTreeSet::new();
        for zone in &self.key_zones {
            if zone.pitch > 127
                || !pitches.insert(zone.pitch)
                || (kind == InstrumentKind::Drum && !DRUM_PITCHES.contains(&zone.pitch))
            {
                return Err(format!(
                    "Unsupported or duplicate key zone pitch {}",
                    zone.pitch
                ));
            }
            if !zone.key_center.is_finite() || !(0.0..=127.0).contains(&zone.key_center) {
                return Err(format!("Invalid key centre for pitch {}", zone.pitch));
            }
            if exporting && zone.velocity_layers.is_empty() {
                return Err(format!(
                    "Pitch {} has no velocity layers; clear the slot or add samples",
                    zone.pitch
                ));
            }
            for (index, layer) in zone.velocity_layers.iter().enumerate() {
                if !layer.velocity.is_finite() || !(0.0..=1.0).contains(&layer.velocity) {
                    return Err(format!(
                        "Pitch {}, layer {}: velocity centre must be 0–1",
                        zone.pitch,
                        index + 1
                    ));
                }
                if exporting
                    && zone.velocity_layers[..index]
                        .iter()
                        .any(|l| l.velocity == layer.velocity)
                {
                    return Err(format!(
                        "Pitch {} has duplicate velocity centres",
                        zone.pitch
                    ));
                }
                if layer.strategy.is_empty() || (exporting && layer.sample_slots.is_empty()) {
                    return Err(format!(
                        "Pitch {}, layer {} needs a strategy and samples",
                        zone.pitch,
                        index + 1
                    ));
                }
                if layer.sample_slots.iter().any(|s| s.sample.is_empty()) {
                    return Err("An instrument sample path is empty".into());
                }
            }
        }
        Ok(())
    }
}

/// Nearest-centre display only. Return every tied layer rather than inventing
/// the hardware's unmeasured tie-breaking rule. Input is a MIDI note velocity.
pub fn nearest_layers(layers: &[VelocityLayer], velocity: u8) -> Vec<usize> {
    let v = f64::from(velocity) / 127.0;
    let distance = layers
        .iter()
        .map(|l| (l.velocity - v).abs())
        .fold(f64::INFINITY, f64::min);
    layers
        .iter()
        .enumerate()
        .filter_map(|(i, l)| (((l.velocity - v).abs() - distance).abs() < 1e-12).then_some(i))
        .collect()
}
