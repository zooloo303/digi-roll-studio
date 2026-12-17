//! Offline SFZ mapping pilot. Reject mappings we cannot represent unambiguously.
//! No filesystem access, preprocessing, or best-effort repairs.
use crate::tonverk_instrument::{Instrument, InstrumentKind, KeyZone, SampleSlot, VelocityLayer};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize)]
pub struct Region {
    pub line: usize,
    pub sample: String,
    pub low: u8,
    pub high: u8,
    pub root: u8,
    pub end: Option<u64>,
}

#[derive(Default, Debug, Serialize)]
pub struct Mapping {
    pub regions: Vec<Region>,
    pub omitted: BTreeMap<String, BTreeSet<String>>,
    pub blockers: BTreeSet<String>,
}

type Fields = BTreeMap<String, String>;

fn note(value: &str) -> Result<u8, String> {
    let bad = || format!("Invalid MIDI note {value}");
    if let Ok(n) = value.parse::<u8>() {
        return (n <= 127).then_some(n).ok_or_else(bad);
    }
    let mut chars = value.chars();
    let semitone = match chars.next().map(|c| c.to_ascii_uppercase()) {
        Some('C') => 0,
        Some('D') => 2,
        Some('E') => 4,
        Some('F') => 5,
        Some('G') => 7,
        Some('A') => 9,
        Some('B') => 11,
        _ => return Err(bad()),
    };
    let tail = chars.as_str();
    let (accidental, octave) = if let Some(rest) = tail.strip_prefix('#') {
        (1, rest)
    } else if let Some(rest) = tail.strip_prefix('b') {
        (-1, rest)
    } else {
        (0, tail)
    };
    let octave = octave.parse::<i8>().map_err(|_| bad())?;
    let n = (i16::from(octave) + 1) * 12 + semitone + accidental;
    (0..=127).contains(&n).then_some(n as u8).ok_or_else(bad)
}

fn region(fields: &Fields, line: usize, prefix: &str) -> Result<Region, String> {
    let get = |key: &str| fields.get(key).ok_or_else(|| format!("Missing {key}"));
    let root = note(get("pitch_keycenter")?)?;
    let low = note(get("lokey")?)?;
    let high = note(get("hikey")?)?;
    if !(low..=high).contains(&root) {
        return Err(format!("Root {root} outside {low}..{high}"));
    }
    let end = fields
        .get("end")
        .map(|s| s.parse().map_err(|_| "Invalid end"))
        .transpose()?;
    let sample = get("sample")?.replace('\\', "/");
    if [prefix, &sample]
        .iter()
        .any(|path| path.starts_with('/') || path.contains(':'))
    {
        return Err("Expected a relative sample path".into());
    }
    Ok(Region {
        line,
        sample: format!("{prefix}{sample}"),
        low,
        high,
        root,
        end,
    })
}

/// Bare sample paths can include spaces. A new assignment starts at a word
/// containing '='. Quoted paths, macros and includes are outside this subset.
pub fn parse(text: &str) -> Result<Mapping, String> {
    if text.len() > 4 * 1024 * 1024 {
        return Err("SFZ exceeds 4 MiB".into());
    }
    let mut result = Mapping::default();
    let mut scopes: [Fields; 5] = Default::default();
    let mut depth = 0;
    let mut header_line = 0;
    let mut prefix = String::new();
    let mut assignments = BTreeSet::new();
    let mut path_bytes = 0;
    let mut finish = |fields: &Fields, line, prefix: &str| -> Result<(), String> {
        let region = region(fields, line, prefix).map_err(|e| format!("Line {line}: {e}"))?;
        path_bytes += region.sample.len();
        if result.regions.len() >= 4096 || path_bytes > 4 * 1024 * 1024 {
            return Err("SFZ region or path limit exceeded".into());
        }
        result.regions.push(region);
        Ok(())
    };
    for (index, raw) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = index + 1;
        if raw.len() > 16384 {
            return Err(format!("Line {line}: exceeds 16 KiB"));
        }
        let mut rest = raw.split("//").next().unwrap_or_default().trim();
        let error = |msg: &str| format!("Line {line}: {msg}");
        if rest.starts_with('#') || rest.contains(['$', '"', '\0']) || rest.contains("/*") {
            return Err(error(
                "Includes, macros, quoted values and block comments are unsupported",
            ));
        }
        while !rest.is_empty() {
            if let Some(header) = rest.strip_prefix('<') {
                let (name, tail) = header
                    .split_once('>')
                    .ok_or_else(|| error("Incomplete header"))?;
                if depth == 4 {
                    finish(&scopes[4], header_line, &prefix)?;
                }
                depth = match name {
                    "control" if header_line == 0 => 0,
                    "global" => 1,
                    "master" => 2,
                    "group" => 3,
                    "region" => 4,
                    _ => return Err(error(&format!("Unsupported or misplaced header <{name}>"))),
                };
                header_line = line;
                assignments.clear();
                for scope in &mut scopes[depth..] {
                    scope.clear();
                }
                if depth > 0 {
                    scopes[depth] = scopes[depth - 1].clone();
                }
                rest = tail.trim_start();
                continue;
            }
            let (name, tail) = rest
                .split_once('=')
                .ok_or_else(|| error("Expected opcode=value"))?;
            if header_line == 0
                || name.is_empty()
                || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                return Err(error("Malformed opcode or missing header"));
            }
            if !assignments.insert(name) {
                return Err(error(&format!("Duplicate {name}")));
            }
            let mut end = tail.find('<').unwrap_or(tail.len());
            if matches!(name, "sample" | "default_path") {
                if let Some(eq) = tail[..end].find('=') {
                    end = tail[..eq]
                        .rfind(char::is_whitespace)
                        .ok_or_else(|| error("Ambiguous path"))?;
                }
            } else if let Some(i) = tail[..end].find(char::is_whitespace) {
                end = i;
            }
            let value = tail[..end].trim();
            if value.is_empty() || value.contains(" #") {
                return Err(error("Empty or unsupported value"));
            }
            if value.contains('=') {
                return Err(error(&format!("Malformed {name} value {value}")));
            }
            rest = tail[end..].trim_start();
            if depth == 0 {
                if name != "default_path" {
                    return Err(error(&format!("Unsupported control {name}")));
                }
                prefix = format!("{}/", value.replace('\\', "/").trim_end_matches('/'));
                continue;
            }
            match name {
                "lokey" | "hikey" | "pitch_keycenter" | "sample" | "end" => {
                    scopes[depth].insert(name.to_owned(), value.to_owned());
                }
                "loop_mode" if value == "no_loop" => (),
                "volume" | "amp_veltrack" | "ampeg_decay" | "ampeg_release" | "bend_up"
                | "bend_down" | "pitchlfo_freq" => {
                    if !value.parse::<f64>().is_ok_and(f64::is_finite) {
                        return Err(error(&format!("Invalid {name}")));
                    }
                    result
                        .omitted
                        .entry(name.into())
                        .or_default()
                        .insert(value.into());
                }
                _ => {
                    result.blockers.insert(name.into());
                }
            }
        }
    }
    if depth == 4 {
        finish(&scopes[4], header_line, &prefix)?;
    }
    if result.regions.is_empty() {
        return Err("SFZ contains no regions".into());
    }
    result.regions.sort_by_key(|r| r.root);
    Ok(result)
}

impl Mapping {
    /// A tie could select a different sample on hardware. Require a unique
    /// nearest root and the exact same single source region for every key.
    pub fn instrument(&self, name: &str) -> Result<Instrument, String> {
        if !self.blockers.is_empty() {
            return Err(format!("Unsupported opcodes: {:?}", self.blockers));
        }
        for key in 0..=127u8 {
            let mut matches = self
                .regions
                .iter()
                .filter(|r| (r.low..=r.high).contains(&key));
            let Some(selected) = matches.next() else {
                return Err(format!("Gap at MIDI {key}"));
            };
            let distance = key.abs_diff(selected.root);
            if matches.next().is_some()
                || self.regions.iter().any(|other| {
                    other.root != selected.root && key.abs_diff(other.root) <= distance
                })
            {
                return Err(format!(
                    "Overlapping, tied or changed mapping at MIDI {key}"
                ));
            }
        }
        let mut instrument = Instrument::new(name.into());
        for r in &self.regions {
            let mut zone = KeyZone::new(r.root);
            // Single-layer centre seen in native Multi Player files.
            let mut layer = VelocityLayer::new(0.49411765);
            layer
                .sample_slots
                .push(SampleSlot::new(format!("Key-{:03}.wav", r.root)));
            zone.velocity_layers.push(layer);
            instrument.key_zones.push(zone);
        }
        instrument.validate(InstrumentKind::Multi, true)?;
        Ok(instrument)
    }
}
