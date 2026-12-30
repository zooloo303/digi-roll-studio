//! Inspection and offline encoding of extracted Tonverk ProjectV19 records.
//!
//! Evidence: the OS 1.5.1 capture described in TONVERK-PROJECT-IMPORT-NOTES.md.
//! This is an observed subset, not a native database reader or editable DRS
//! import. Compact event semantics and pattern/machine associations are still
//! candidates. Unknown bytes remain in Snapshot; no hardware writer exists.

mod instrument;

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_SNAPSHOT_BYTES: usize = 64 * 1024 * 1024;
// A populated eight-bank project can exceed 250k small records. Keep the
// separate byte budget as well as a bound on per-record allocation overhead.
const MAX_RECORDS: usize = 500_000;
const MAX_VALUE_BYTES: usize = 4 * 1024 * 1024;
const BASE: &str = "/project/data";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawRecord {
    pub key: String,
    pub value_hex: String,
}

/// Immutable raw records. Inspection never changes or replaces these bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    records: BTreeMap<String, Vec<u8>>,
}

// Format 3 embeds the same lossless record array as the offline bridge.
// Reopening a session must pass the same key, hex and size checks.
impl Serialize for Snapshot {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.records.iter().map(|(key, bytes)| {
            const HEX: &[u8] = b"0123456789abcdef";
            let mut value_hex = String::with_capacity(bytes.len() * 2);
            for &b in bytes {
                value_hex.push(HEX[(b >> 4) as usize] as char);
                value_hex.push(HEX[(b & 15) as usize] as char);
            }
            RawRecord {
                key: key.clone(),
                value_hex,
            }
        }))
    }
}

impl<'de> Deserialize<'de> for Snapshot {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::from_records(Vec::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

/// Apply identical size and key checks while streaming a native database
/// or decoding saved JSON. Never collect an unbounded database iterator.
#[derive(Default)]
pub struct SnapshotBuilder {
    records: BTreeMap<String, Vec<u8>>,
    total: usize,
}

impl SnapshotBuilder {
    pub fn push(&mut self, key: &[u8], value: &[u8]) -> Result<(), String> {
        if value.len() > MAX_VALUE_BYTES || key.len() > 4096 {
            return Err("Oversized Tonverk key or value".into());
        }
        let key = std::str::from_utf8(key).map_err(|_| "Invalid snapshot key")?;
        self.insert(key.to_owned(), value.to_vec())
    }

    fn insert(&mut self, key: String, value: Vec<u8>) -> Result<(), String> {
        if self.records.len() >= MAX_RECORDS {
            return Err("Snapshot has too many records".into());
        }
        if !key.starts_with('/') || key.len() > 4096 || key.contains('\0') {
            return Err("Invalid snapshot key".into());
        }
        self.total += key.len() + value.len() * 2;
        if self.total > MAX_SNAPSHOT_BYTES {
            return Err("Snapshot exceeds 64 MiB".into());
        }
        if self.records.contains_key(&key) {
            return Err(format!("Duplicate key: {key}"));
        }
        self.records.insert(key, value);
        Ok(())
    }

    pub fn finish(self) -> Snapshot {
        Snapshot {
            records: self.records,
        }
    }
}

impl Snapshot {
    pub fn from_json(text: &str) -> Result<Self, String> {
        if text.len() > MAX_SNAPSHOT_BYTES {
            return Err("Snapshot exceeds 64 MiB".into());
        }
        let records: Vec<RawRecord> = serde_json::from_str(text).map_err(|e| e.to_string())?;
        Self::from_records(records)
    }

    pub fn from_records(records: Vec<RawRecord>) -> Result<Self, String> {
        if records.len() > MAX_RECORDS {
            return Err("Snapshot has too many records".into());
        }
        let mut out = SnapshotBuilder::default();
        for r in records {
            if r.value_hex.len() > MAX_VALUE_BYTES * 2 {
                return Err(format!("{}: record exceeds 4 MiB", r.key));
            }
            let value = decode_hex(&r.value_hex).map_err(|e| format!("{}: {e}", r.key))?;
            out.insert(r.key, value)?;
        }
        Ok(out.finish())
    }

    pub fn records(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.records
    }

    /// The master track selects the pattern that was active when saved.
    /// A01 → A02 → A03 was observed in captures 04, 05 and 11. Structural
    /// extracts can omit this record, so never default to the first pattern.
    pub fn saved_pattern_id(&self) -> Option<u32> {
        if self.records.get("/project/tag")?.as_slice() != b"ProjectV19"
            || self
                .records
                .get("/project/data/master_track/tag")?
                .as_slice()
                != b"MasterTrackV2"
        {
            return None;
        }
        let bytes = self
            .records
            .get("/project/data/master_track/data/pattern_id")?;
        let id = u16::from_le_bytes(bytes.as_slice().try_into().ok()?);
        (id < 128).then_some(u32::from(id))
    }

    /// Export the exact keys/value bytes, including unknown versions and fields.
    /// JSON whitespace, ordering and hex-letter case are not source semantics.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    pub fn inspect(&self) -> Inventory {
        let schema = self.text("/project/tag");
        let mut out = Inventory {
            record_count: self.records.len(),
            schema: schema.clone(),
            observed_v19_subset: schema.as_deref() == Some("ProjectV19"),
            patterns: Vec::new(),
            sequences: Vec::new(),
            kits: Vec::new(),
            samples: Vec::new(),
            mapping_ids: self.ids(&format!("{BASE}/sample_mappings"), 10),
            diagnostics: Vec::new(),
        };
        if !out.observed_v19_subset {
            out.warn(
                "/project/tag",
                "unsupported_schema",
                "Only the observed ProjectV19 subset is inspected; all raw records are retained",
            );
            return out;
        }
        let sequence_ids = self.ids(&format!("{BASE}/sequences"), 5);
        let kit_ids = self.ids(&format!("{BASE}/kits"), 5);
        for id in self.ids(&format!("{BASE}/patterns"), 5) {
            let p = format!("{BASE}/patterns/{id:05}");
            let mut pattern = PatternInfo {
                id,
                name: None,
                swing: None,
                length_ticks: None,
                kit_candidate: None,
                tracks: Vec::new(),
            };
            if self.tag_is(&p, "PatternV2", &mut out) {
                let meta = format!("{p}/data/metadata");
                if self.tag_is(&meta, "PatternMetadataV2", &mut out) {
                    pattern.name = self.text(&format!("{meta}/data/name"));
                    // ProjectV19 saves the displayed percentage directly (50 = 0x32,
                    // 60 = 0x3c), once for the whole pattern.
                    let key = format!("{meta}/data/swing");
                    if let Some(bytes) = self.records.get(&key) {
                        match bytes.as_slice() {
                            [percent @ 50..=80] => pattern.swing = Some(*percent),
                            _ => out.warn(
                                &key,
                                "invalid_swing",
                                "Expected one swing byte in 50–80%. Using 50% for playback.",
                            ),
                        }
                    }
                    pattern.length_ticks =
                        self.scalar_u32(&format!("{meta}/data/pattern_length"), &mut out);
                }
                // ProjectV19 uses the source slot, not the ordinal among
                // populated patterns (observed on A01–A03 and sparse A05).
                pattern.kit_candidate = (id < 128
                    && self
                        .records
                        .get(&format!("{BASE}/kits/{id:05}/tag"))
                        .map(Vec::as_slice)
                        == Some(b"KitV2"))
                .then_some(id);
                for track in self.ids(&format!("{p}/data/tracks"), 5) {
                    let key = format!("{p}/data/tracks/{track:05}");
                    let value = self.records.get(&key);
                    let track_data = value.and_then(|v| compact_track(v));
                    let candidate = track_data.map(|(id, _)| id);
                    if candidate.is_none() {
                        out.warn(
                            &key,
                            "opaque_track",
                            "Unrecognized compact track layout; sequence association unresolved",
                        );
                    } else if candidate.is_some_and(|id| !sequence_ids.contains(&u32::from(id))) {
                        out.warn(
                            &key,
                            "missing_sequence_candidate",
                            "Candidate sequence is not materialized; no empty sequence is invented",
                        );
                    }
                    pattern.tracks.push(PatternTrackInfo {
                        physical_index: track,
                        sequence_candidate: candidate,
                        speed_candidate: track_data.map(|(_, speed)| speed),
                        mute_on_import: track_data.is_some() && value.is_some_and(|v| v[4] == 1),
                    });
                }
            }
            out.patterns.push(pattern);
        }
        for id in sequence_ids {
            out.sequences.push(self.sequence(id, &mut out.diagnostics));
        }
        for id in kit_ids {
            let p = format!("{BASE}/kits/{id:05}");
            let mut kit = KitInfo {
                id,
                src_nodes: Vec::new(),
            };
            if self.tag_is(&p, "KitV2", &mut out) {
                for node in self.ids(&format!("{p}/data/presets"), 5) {
                    if !(104..=804).contains(&node) || node % 100 != 4 {
                        continue;
                    }
                    let np = format!("{p}/data/presets/{node:05}");
                    if !self.tag_is(&np, "NodePresetV3", &mut out) {
                        continue;
                    }
                    let selector =
                        self.scalar_f32(&format!("{np}/data/parameters/00000"), &mut out);
                    // Explicit selectors observed in controlled machine changes.
                    // Missing selectors never imply the default machine.
                    let machine_candidate = match selector {
                        Some(0.0) => Some(SrcMachineCandidate::SinglePlayer),
                        Some(1.0) => Some(SrcMachineCandidate::MultiPlayer),
                        Some(2.0) => Some(SrcMachineCandidate::Subtracks),
                        _ => None,
                    };
                    // Inactive machines can leave their previous mapping behind.
                    let mapping_parameter = match machine_candidate {
                        Some(SrcMachineCandidate::MultiPlayer) => Some(86),
                        Some(SrcMachineCandidate::Subtracks) => Some(168),
                        _ => None,
                    };
                    let mapping_candidate = mapping_parameter
                        .and_then(|id| {
                            self.scalar_f32(&format!("{np}/data/parameters/{id:05}"), &mut out)
                        })
                        .filter(|v| *v >= 0.0 && *v < u32::MAX as f32 && v.fract() == 0.0)
                        .map(|v| v as u32);
                    if mapping_candidate.is_some_and(|m| !out.mapping_ids.contains(&m)) {
                        out.warn(
                            &np,
                            "missing_mapping_candidate",
                            "Candidate mapping id is absent; association remains unresolved",
                        );
                    }
                    kit.src_nodes.push(SrcNodeInfo {
                        node_id: node,
                        physical_track_candidate: node / 100,
                        machine_selector_raw: selector,
                        machine_candidate,
                        subtracks_candidate: machine_candidate
                            == Some(SrcMachineCandidate::Subtracks),
                        mapping_candidate,
                    });
                }
            }
            out.kits.push(kit);
        }
        for id in self.ids(&format!("{BASE}/samples"), 10) {
            let key = format!("{BASE}/samples/{id:010}");
            let path = self
                .records
                .get(&key)
                .and_then(|v| compact_sample_path(v).ok());
            if path.is_none() {
                out.warn(
                    &key,
                    "opaque_sample",
                    "Unsupported sample record; no path resolved or opened",
                );
            }
            out.samples.push(SampleInfo { id, path });
        }
        out.warn("/project", "partial_decoder", "Partial capture-scoped inventory. Unknown modifiers and mapping bodies stay opaque. This inventory is not editable or playable");
        out
    }

    fn text(&self, key: &str) -> Option<String> {
        String::from_utf8(self.records.get(key)?.clone()).ok()
    }

    fn ids(&self, prefix: &str, width: usize) -> Vec<u32> {
        let prefix = format!("{prefix}/");
        self.records
            .range(prefix.clone()..)
            .take_while(|(k, _)| k.starts_with(&prefix))
            .filter_map(|(k, _)| {
                let part = k.strip_prefix(&prefix)?.split('/').next()?;
                if part.len() != width || !part.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                part.parse().ok()
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    fn tag_is(&self, prefix: &str, expected: &str, out: &mut Inventory) -> bool {
        let key = format!("{prefix}/tag");
        if self.records.get(&key).map(Vec::as_slice) == Some(expected.as_bytes()) {
            return true;
        }
        out.warn(
            &key,
            "unsupported_tag",
            &format!("Expected {expected}; object remains opaque"),
        );
        false
    }

    fn scalar_u32(&self, key: &str, out: &mut Inventory) -> Option<u32> {
        let value = self.records.get(key)?;
        let bytes: [u8; 4] = match value.as_slice().try_into() {
            Ok(v) => v,
            Err(_) => {
                out.warn(key, "invalid_scalar", "Expected a four-byte integer");
                return None;
            }
        };
        Some(u32::from_le_bytes(bytes))
    }

    fn scalar_f32(&self, key: &str, out: &mut Inventory) -> Option<f32> {
        let raw = self.scalar_u32(key, out)?;
        let value = f32::from_bits(raw);
        if !value.is_finite() {
            out.warn(
                key,
                "invalid_scalar",
                "Non-finite parameter retained as raw bytes",
            );
            return None;
        }
        Some(value)
    }

    /// Structural edits require a complete, unambiguous event/tick graph.
    /// Ordinary inspection remains lossless even when a graph fails this check.
    pub fn checked_sequence(&self, id: u32) -> Result<SequenceInfo, String> {
        let mut diagnostics = Vec::new();
        let seq = self.sequence(id, &mut diagnostics);
        if let Some(d) = diagnostics.first() {
            return Err(format!("{} at {}", d.message, d.key));
        }
        let root = format!("{BASE}/sequences/{id:05}/data/");
        for (name, count) in [
            ("events", seq.events.len()),
            ("ticks", seq.ticks.len()),
            ("event_modifiers", seq.event_modifier_ids.len()),
            ("group_modifiers", seq.group_modifier_ids.len()),
            ("pitch_modifiers", 0),
            ("tick_modifiers", 0),
        ] {
            let prefix = format!("{root}{name}/");
            let actual = self
                .records
                .range(prefix.clone()..)
                .take_while(|(k, _)| k.starts_with(&prefix))
                .count();
            if actual != count {
                return Err(format!("Unresolved sequence records in {name}"));
            }
        }
        Ok(seq)
    }

    fn sequence(&self, id: u32, diagnostics: &mut Vec<Diagnostic>) -> SequenceInfo {
        let p = format!("{BASE}/sequences/{id:05}");
        let mut seq = SequenceInfo {
            id,
            length_ticks: None,
            default_note: None,
            event_modifier_ids: Vec::new(),
            group_modifier_ids: Vec::new(),
            group_conditions: BTreeMap::new(),
            group_pan_candidates: Vec::new(),
            group_note_candidates: Vec::new(),
            default_velocity_raw: None,
            default_note_duration_ticks: None,
            events: Vec::new(),
            ticks: Vec::new(),
        };
        if self.text(&format!("{p}/tag")).as_deref() != Some("SequenceV3") {
            diagnostics.push(Diagnostic::new(
                &p,
                "unsupported_tag",
                "Expected SequenceV3; sequence remains opaque",
            ));
            return seq;
        }
        let len_key = format!("{p}/data/length");
        seq.length_ticks = self
            .records
            .get(&len_key)
            .and_then(|v| v.as_slice().try_into().ok())
            .map(u32::from_le_bytes);
        if seq.length_ticks.is_none() {
            diagnostics.push(Diagnostic::new(
                &len_key,
                "invalid_length",
                "Missing or invalid sequence length; no default substituted",
            ));
        }
        let note_key = format!("{p}/data/default_note");
        if let Some(value) = self.records.get(&note_key) {
            match value.as_slice() {
                [pitch] if *pitch <= 127 => seq.default_note = Some(*pitch),
                _ => diagnostics.push(Diagnostic::new(
                    &note_key,
                    "invalid_scalar",
                    "Expected a single note number in 0..=127",
                )),
            }
        }
        seq.event_modifier_ids = self.ids(&format!("{p}/data/event_modifiers"), 10);
        seq.group_modifier_ids = self.ids(&format!("{p}/data/group_modifiers"), 5);
        for &group in &seq.group_modifier_ids {
            let key = format!("{p}/data/group_modifiers/{group:05}");
            let Some(data) = self.records.get(&key) else {
                continue;
            };
            if let Some(condition) = trig_condition(data) {
                seq.group_conditions.insert(group, condition);
            }
            if let Some(raw_value) = single_pan_lock(data) {
                seq.group_pan_candidates
                    .push(GroupPanCandidate { group, raw_value });
            } else if let Some(modifier) = group_note_modifier(group, data) {
                seq.group_note_candidates.push(modifier);
            }
        }
        seq.default_velocity_raw = self
            .records
            .get(&format!("{p}/data/default_velocity"))
            .filter(|v| v.len() == 1)
            .map(|v| v[0]);
        seq.default_note_duration_ticks = self
            .records
            .get(&format!("{p}/data/default_note_duration"))
            .and_then(|v| v.as_slice().try_into().ok())
            .map(u32::from_le_bytes);
        for eid in self.ids(&format!("{p}/data/events"), 10) {
            let key = format!("{p}/data/events/{eid:010}");
            let decoded = self
                .records
                .get(&key)
                .ok_or("Missing compact event")
                .and_then(|v| compact_event(v));
            let candidate = match decoded {
                Ok(e) => Some(e),
                Err(e) => {
                    diagnostics.push(Diagnostic::new(&key, "opaque_event", e));
                    None
                }
            };
            let modifier = self
                .records
                .get(&format!("{p}/data/event_modifiers/{eid:010}"));
            let modifier_pitch_candidate = match candidate.as_ref().map(|c| &c.shape) {
                Some(EventShape::NoteCandidate {
                    explicit_pitch: None,
                    ..
                }) => modifier.and_then(|data| event_modifier_pitch(data)),
                _ => None,
            };
            seq.events.push(EventInfo {
                id: eid,
                candidate,
                modifier_pitch_candidate,
                condition: modifier.and_then(|data| trig_condition(data)),
            });
        }
        let events: BTreeMap<_, _> = seq.events.iter().map(|e| (e.id, e)).collect();
        let mut references = BTreeMap::<u32, usize>::new();
        for position in self.ids(&format!("{p}/data/ticks"), 10) {
            let key = format!("{p}/data/ticks/{position:010}");
            let decoded = self
                .records
                .get(&key)
                .ok_or("Missing compact tick")
                .and_then(|v| compact_tick(v));
            let ids = match decoded {
                Ok(ids) => Some(ids),
                Err(e) => {
                    diagnostics.push(Diagnostic::new(&key, "opaque_tick", e));
                    None
                }
            };
            if let Some(ids) = &ids {
                if !ids.is_empty() && seq.length_ticks.is_some_and(|length| position >= length) {
                    diagnostics.push(Diagnostic::new(&key, "outside_sequence_length", "Event position is at or beyond stored length; retained without wrapping or truncation"));
                }
                for id in ids {
                    *references.entry(*id).or_default() += 1;
                    match events.get(id) {
                        None => diagnostics.push(Diagnostic::new(&key, "missing_event", "Tick references an absent event")),
                        Some(event) if event.candidate.as_ref().is_some_and(|e| e.schedule_ticks != position) =>
                            diagnostics.push(Diagnostic::new(&key, "schedule_mismatch", "Event candidate schedule differs from tick key; both are preserved")),
                        _ => {}
                    }
                }
            }
            seq.ticks.push(TickInfo {
                position_ticks: position,
                event_ids: ids,
            });
        }
        for event in &seq.events {
            if references.get(&event.id) != Some(&1) {
                diagnostics.push(Diagnostic::new(
                    &format!("{p}/data/events/{:010}", event.id),
                    "event_reference_count",
                    "Event does not have exactly one decoded tick reference",
                ));
            }
        }
        seq
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Inventory {
    pub schema: Option<String>,
    pub observed_v19_subset: bool,
    pub record_count: usize,
    pub patterns: Vec<PatternInfo>,
    pub sequences: Vec<SequenceInfo>,
    pub kits: Vec<KitInfo>,
    pub samples: Vec<SampleInfo>,
    pub mapping_ids: Vec<u32>,
    pub diagnostics: Vec<Diagnostic>,
}
impl Inventory {
    fn warn(&mut self, key: &str, code: &str, message: &str) {
        self.diagnostics.push(Diagnostic::new(key, code, message));
    }
}
#[derive(Debug, Clone, Serialize)]
pub struct Diagnostic {
    pub key: String,
    pub code: String,
    pub message: String,
}
impl Diagnostic {
    fn new(key: &str, code: &str, message: &str) -> Self {
        Self {
            key: key.into(),
            code: code.into(),
            message: message.into(),
        }
    }
}
#[derive(Debug, Clone, Serialize)]
pub struct PatternInfo {
    pub id: u32,
    pub name: Option<String>,
    pub swing: Option<u8>,
    pub length_ticks: Option<u32>,
    pub kit_candidate: Option<u32>,
    pub tracks: Vec<PatternTrackInfo>,
}
#[derive(Debug, Clone, Serialize)]
pub struct PatternTrackInfo {
    pub physical_index: u32,
    pub sequence_candidate: Option<u16>,
    /// Per-track playback rate. Stored note positions remain in source ticks.
    pub speed_candidate: Option<f32>,
    /// A flagged track can still reference a complete sequence. Until its
    /// playback settings are verified, expose its notes with output muted.
    pub mute_on_import: bool,
}
#[derive(Debug, Clone, Serialize)]
pub struct KitInfo {
    pub id: u32,
    pub src_nodes: Vec<SrcNodeInfo>,
}
#[derive(Debug, Clone, Serialize)]
pub struct SrcNodeInfo {
    pub node_id: u32,
    pub physical_track_candidate: u32,
    pub machine_selector_raw: Option<f32>,
    pub machine_candidate: Option<SrcMachineCandidate>,
    pub subtracks_candidate: bool,
    pub mapping_candidate: Option<u32>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SrcMachineCandidate {
    SinglePlayer,
    MultiPlayer,
    Subtracks,
}
#[derive(Debug, Clone, Serialize)]
pub struct SampleInfo {
    pub id: u32,
    pub path: Option<String>,
}
#[derive(Debug, Clone, Serialize)]
pub struct SequenceInfo {
    pub id: u32,
    pub length_ticks: Option<u32>,
    /// Stored separately. An absent event pitch can also have modifiers.
    pub default_note: Option<u8>,
    /// Keys only. Presence does not imply a pitch override or an active lock.
    pub event_modifier_ids: Vec<u32>,
    pub group_modifier_ids: Vec<u32>,
    /// Pitched trigs refer to these by stored group ID, independent of timing.
    pub group_conditions: BTreeMap<u32, TrigCondition>,
    pub group_pan_candidates: Vec<GroupPanCandidate>,
    pub group_note_candidates: Vec<GroupNoteCandidate>,
    pub default_velocity_raw: Option<u8>,
    /// Stored default, separate from per-event overrides. No effective duration
    /// or special/infinite-value interpretation is inferred.
    pub default_note_duration_ticks: Option<u32>,
    pub events: Vec<EventInfo>,
    pub ticks: Vec<TickInfo>,
}
/// Only the single AMP PAN layout captured on track 8. No display conversion.
#[derive(Debug, Clone, Serialize)]
pub struct GroupPanCandidate {
    pub group: u32,
    pub raw_value: f32,
}
/// Group overrides are floats, distinct from event bytes and tick counts.
#[derive(Debug, Clone, Serialize)]
pub struct GroupNoteCandidate {
    pub group: u32,
    pub duration_raw: Option<f32>,
    pub velocity_raw: Option<f32>,
}
#[derive(Debug, Clone, Serialize)]
pub struct EventInfo {
    pub id: u32,
    pub candidate: Option<EventCandidate>,
    /// Observed on Chirp notes with absent explicit pitch. This never
    /// resolves conflicting sources or turns a lock-only event into a note.
    pub modifier_pitch_candidate: Option<u8>,
    /// Applies only to this event, even when siblings share the same tick.
    pub condition: Option<TrigCondition>,
}

/// Positive logic conditions require a true result, inverted ones require false.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrigCondition {
    Fill(bool),
    Previous(bool),
    Neighbour(bool),
    First(bool),
    Ratio { a: u8, b: u8, inverted: bool },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EventCandidate {
    pub shape: EventShape,
    pub group_candidate: Option<u32>,
    pub schedule_ticks: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EventShape {
    NoteCandidate {
        /// Explicit finite override observed at LEN 10 = 1,200 ticks (speed 1).
        /// None retains the absent override; it is not replaced with a default.
        duration_ticks: Option<u32>,
        explicit_pitch: Option<u8>,
        velocity_raw: Option<u8>,
    },
    LockOnlyCandidate,
}
#[derive(Debug, Clone, Serialize)]
pub struct TickInfo {
    pub position_ticks: u32,
    pub event_ids: Option<Vec<u32>>,
}

/// Display conversion is explicit, never part of decoding. Keep the source
/// ticks; 120 ticks/step is observed in the controlled V19 captures at speed 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GridPosition {
    pub step_index: u32,
    pub remainder_ticks: u32,
}
impl GridPosition {
    pub fn from_ticks(ticks: u32, ticks_per_step: u32) -> Result<Self, &'static str> {
        if ticks_per_step == 0 {
            return Err("Ticks per step must be positive");
        }
        Ok(Self {
            step_index: ticks / ticks_per_step,
            remainder_ticks: ticks % ticks_per_step,
        })
    }
}

fn decode_hex(text: &str) -> Result<Vec<u8>, &'static str> {
    if !text.len().is_multiple_of(2) {
        return Err("Odd hex length");
    }
    fn digit(b: u8) -> Result<u8, &'static str> {
        match b {
            b'0'..=b'9' => Ok(b - b'0'),
            b'a'..=b'f' => Ok(b - b'a' + 10),
            b'A'..=b'F' => Ok(b - b'A' + 10),
            _ => Err("Invalid hex digit"),
        }
    }
    text.as_bytes()
        .chunks_exact(2)
        .map(|p| Ok(digit(p[0])? * 16 + digit(p[1])?))
        .collect()
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}
impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Result<Self, &'static str> {
        if data.first() != Some(&2) {
            return Err("Unsupported compact record prefix");
        }
        Ok(Self { data, pos: 1 })
    }
    fn byte(&mut self) -> Result<u8, &'static str> {
        let byte = *self.data.get(self.pos).ok_or("Truncated compact record")?;
        self.pos += 1;
        Ok(byte)
    }
    fn uint(&mut self) -> Result<u32, &'static str> {
        let mut value = 0u32;
        for shift in (0..35).step_by(7) {
            let byte = self.byte()?;
            if shift == 28 && byte > 15 {
                return Err("Compact integer overflow");
            }
            value |= u32::from(byte & 127) << shift;
            if byte < 128 {
                if shift > 0 && byte == 0 {
                    return Err("Noncanonical compact integer");
                }
                return Ok(value);
            }
        }
        Err("Compact integer overflow")
    }
    fn optional<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<T, &'static str>,
    ) -> Result<Option<T>, &'static str> {
        match self.byte()? {
            0 => Ok(None),
            1 => f(self).map(Some),
            _ => Err("Unknown compact option"),
        }
    }
    fn finish(&self) -> Result<(), &'static str> {
        if self.pos == self.data.len() {
            Ok(())
        } else {
            Err("Unconsumed compact record bytes")
        }
    }
}

fn compact_tick(data: &[u8]) -> Result<Vec<u32>, &'static str> {
    let mut c = Cursor::new(data)?;
    let count = c.uint()? as usize;
    if count > data.len().saturating_sub(c.pos) {
        return Err("Tick count exceeds available bytes");
    }
    let ids = (0..count).map(|_| c.uint()).collect::<Result<_, _>>()?;
    c.finish()?;
    Ok(ids)
}

// ProjectV19 / SequenceV3. DRS-COND and DRS-COND-2 steps 2–14 establish
// the discriminants. All simple variants end in an inversion flag. FILL
// uses a serialized Lsb0 field instead, with two observed values.
fn condition_fields(data: &[u8]) -> Option<(TrigCondition, &[u8])> {
    let rest = data.strip_prefix(&[2, 0, 1])?;
    let (condition, tail) = match rest {
        [0, a, b, inverted @ 0..=1, 0, 0, tail @ ..]
            if (2..=8).contains(b) && (1..=*b).contains(a) =>
        {
            (
                TrigCondition::Ratio {
                    a: *a,
                    b: *b,
                    inverted: *inverted == 1,
                },
                tail,
            )
        }
        [1, inverted @ 0..=1, 0, 0, tail @ ..] => (TrigCondition::First(*inverted == 0), tail),
        [2, rest @ ..] => {
            let bits = rest.strip_prefix(b"\x13bitvec::order::Lsb0\x20\x00\x20")?;
            let (mask, tail) = bits.split_first_chunk::<4>()?;
            let active = match u32::from_le_bytes(*mask) {
                0x0001 => true,
                0x0101 => false,
                _ => return None,
            };
            (TrigCondition::Fill(active), tail)
        }
        [3, inverted @ 0..=1, 0, 0, tail @ ..] => (TrigCondition::Neighbour(*inverted == 0), tail),
        [4, inverted @ 0..=1, 0, 0, tail @ ..] => (TrigCondition::Previous(*inverted == 0), tail),
        _ => return None,
    };
    Some((condition, tail))
}

fn modifier_fields(data: &[u8]) -> Option<&[u8]> {
    data.strip_prefix(&[2, 0, 0, 0, 0])
        .or_else(|| condition_fields(data).map(|(_, rest)| rest))
}

fn trig_condition(data: &[u8]) -> Option<TrigCondition> {
    let (condition, fields) = condition_fields(data)?;
    // The seven slots between pitch and velocity are optional scalars.
    // A05 T1 S3 step 30 carries two of them alongside its 3:4 condition.
    // Consume their complete encodings without assigning playback meanings.
    let (duration, fields) = modifier_scalar(fields)?;
    let (pitch, mut fields) = modifier_scalar(fields)?;
    for _ in 0..7 {
        (_, fields) = modifier_scalar(fields)?;
    }
    let (velocity, locks) = modifier_scalar(fields)?;
    if duration.is_some_and(|d| d <= 0.0)
        || pitch.is_some_and(|p| !(0.0..=127.0).contains(&p) || p.fract() != 0.)
        || velocity.is_some_and(|v| !(0.0..=1.0).contains(&v))
    {
        return None;
    }
    validate_parameter_locks(locks)?;
    Some(condition)
}

// Parameter locks follow the optional note fields. Consume the bounded
// node/parameter lists without assigning meanings to the parameters. Never
// let an embedded float, pitch or partial lock become a trig condition.
fn validate_parameter_locks(data: &[u8]) -> Option<()> {
    let mut c = Cursor { data, pos: 0 };
    let nodes = c.uint().ok()?;
    if nodes > 128 {
        return None;
    }
    for _ in 0..nodes {
        c.uint().ok()?;
        let count = c.uint().ok()?;
        if !(1..=1024).contains(&count) {
            return None;
        }
        for _ in 0..count {
            c.uint().ok()?;
            let pitch = c.optional(Cursor::byte).ok()?;
            if pitch.is_some_and(|p| p > 127) || c.byte().ok()? != 0 {
                return None;
            }
            let value = f32::from_le_bytes(data.get(c.pos..c.pos + 4)?.try_into().ok()?);
            if !value.is_finite() {
                return None;
            }
            c.pos += 4;
        }
    }
    c.finish().ok()
}

fn modifier_scalar(data: &[u8]) -> Option<(Option<f32>, &[u8])> {
    match data {
        [0, rest @ ..] => Some((None, rest)),
        [1, 0, 0, a, b, c, d, rest @ ..] => {
            let value = f32::from_le_bytes([*a, *b, *c, *d]);
            value.is_finite().then_some((Some(value), rest))
        }
        _ => None,
    }
}

fn event_modifier_pitch(data: &[u8]) -> Option<u8> {
    // Only the three-scalar shape seen in A02 sequence 18. A different
    // modifier layout on a lock trig also contains a pitch-like float.
    let rest = modifier_fields(data)?;
    let (Some(duration), rest) = modifier_scalar(rest)? else {
        return None;
    };
    let (Some(pitch), rest) = modifier_scalar(rest)? else {
        return None;
    };
    let (Some(velocity), tail) = modifier_scalar(rest.strip_prefix(&[0; 7])?)? else {
        return None;
    };
    (tail == [0]
        && duration > 0.0
        && (0.0..=1.0).contains(&velocity)
        && (0.0..=127.0).contains(&pitch)
        && pitch.fract() == 0.0)
        .then_some(pitch as u8)
}

fn group_note_modifier(group: u32, data: &[u8]) -> Option<GroupNoteCandidate> {
    // 22→23 adds the optional duration before the existing velocity.
    // Accept only observed tags and require full consumption, including the
    // empty parameter list. No search for floats inside unknown payloads.
    let rest = modifier_fields(data)?;
    let (duration_raw, rest) = modifier_scalar(rest)?;
    let rest = rest.strip_prefix(&[0; 8])?;
    let (velocity_raw, rest) = modifier_scalar(rest)?;
    if rest != [0]
        || (duration_raw.is_none() && velocity_raw.is_none())
        || duration_raw.is_some_and(|d| d <= 0.0)
        || velocity_raw.is_some_and(|v| !(0.0..=1.0).contains(&v))
    {
        return None;
    }
    Some(GroupNoteCandidate {
        group,
        duration_raw,
        velocity_raw,
    })
}

fn single_pan_lock(data: &[u8]) -> Option<f32> {
    // 17 and 18 store identical group modifiers on a lock trig and a note.
    // Match the whole observed header, including the track-specific bytes.
    // Other parameter combinations, counts and targets stay opaque.
    let raw = data.strip_prefix(&[
        2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0xa4, 6, 1, 0x26, 0, 0,
    ])?;
    let value = f32::from_le_bytes(raw.try_into().ok()?);
    (0.0..=1.0).contains(&value).then_some(value)
}

fn compact_event(data: &[u8]) -> Result<EventCandidate, &'static str> {
    let mut c = Cursor::new(data)?;
    let shape = match c.byte()? {
        1 => EventShape::LockOnlyCandidate,
        2 => {
            // Controlled 07→08 changes only LEN: None becomes Some(1200).
            // The duration uses the same bounded canonical unsigned varint as
            // schedules. Unsupported option tags/tails still remain opaque.
            let duration_ticks = c.optional(Cursor::uint)?;
            let explicit_pitch = c.optional(Cursor::byte)?;
            if explicit_pitch.is_some_and(|p| p > 127) {
                return Err("Unsupported explicit pitch");
            }
            let velocity_raw = c.optional(Cursor::byte)?;
            EventShape::NoteCandidate {
                duration_ticks,
                explicit_pitch,
                velocity_raw,
            }
        }
        _ => return Err("Unsupported event variant"),
    };
    let group_candidate = c.optional(Cursor::uint)?;
    let schedule_ticks = c.uint()?;
    c.finish()?;
    Ok(EventCandidate {
        shape,
        group_candidate,
        schedule_ticks,
    })
}

fn compact_sample_path(data: &[u8]) -> Result<String, &'static str> {
    let mut c = Cursor::new(data)?;
    let len = c.uint()? as usize;
    if len != data.len() - c.pos {
        return Err("Sample path length mismatch");
    }
    let path = std::str::from_utf8(&data[c.pos..]).map_err(|_| "Invalid sample path UTF-8")?;
    if path.is_empty() || path.contains('\0') {
        return Err("Invalid sample path");
    }
    // Merely a stored string: never resolves, opens or authorizes a filesystem path.
    Ok(path.into())
}

fn compact_track(data: &[u8]) -> Option<(u16, f32)> {
    // The trailing sequence reference is a compact integer. Its size
    // changes at 128 even though the pattern ID still fits in one byte.
    if data.len() < 66
        || data[..2] != [2, 1]
        || data[3] != 1
        || !matches!((data[4], data[63]), (0, 0) | (1, 0 | 127))
        || data[5] != 19
        || &data[6..25] != b"bitvec::order::Lsb0"
        || data[25..29] != [8, 0, 128, 2]
        || data[61] > 1
        || data[62] != 1
        || data[64] != 120
    {
        return None;
    }
    // 19→20 changes byte 2 alone. Do not extrapolate to other ratios.
    let speed = match data[2] {
        1 => 1.0,
        2 => 0.5,
        _ => return None,
    };
    let mut tail = Cursor { data, pos: 65 };
    let sequence = u16::try_from(tail.uint().ok()?).ok()?;
    tail.finish().ok()?;
    Some((sequence, speed))
}

fn put_uint(out: &mut Vec<u8>, mut n: u32) {
    while n >= 128 {
        out.push((n as u8 & 127) | 128);
        n >>= 7;
    }
    out.push(n as u8);
}

/// Preserve the order of siblings sharing a tick. An empty list is valid.
pub fn encode_tick(ids: &[u32]) -> Result<Vec<u8>, &'static str> {
    let mut out = vec![2];
    put_uint(
        &mut out,
        ids.len()
            .try_into()
            .map_err(|_| "Too many tick references")?,
    );
    for &id in ids {
        put_uint(&mut out, id);
    }
    if compact_tick(&out)? != ids {
        return Err("Compact tick failed readback");
    }
    Ok(out)
}

/// Canonical ProjectV19 note with explicit pitch. Group and schedule are
/// independent, e.g. a microtimed note keeps its original step group.
pub fn encode_note(
    pitch: u8,
    duration: Option<u32>,
    velocity: Option<u8>,
    group: Option<u32>,
    schedule: u32,
) -> Result<Vec<u8>, &'static str> {
    if pitch > 127 || duration.is_some_and(|d| !(1..=30720).contains(&d)) {
        return Err("Unsupported note encoding or duration");
    }
    let mut encoded = vec![2, 2, u8::from(duration.is_some())];
    if let Some(n) = duration {
        put_uint(&mut encoded, n);
    }
    encoded.extend([1, pitch, u8::from(velocity.is_some())]);
    encoded.extend(velocity);
    encoded.push(u8::from(group.is_some()));
    if let Some(g) = group {
        put_uint(&mut encoded, g);
    }
    put_uint(&mut encoded, schedule);
    let after = compact_event(&encoded)?;
    if after.group_candidate != group
        || after.schedule_ticks != schedule
        || !matches!(after.shape, EventShape::NoteCandidate { duration_ticks, explicit_pitch, velocity_raw }
            if duration_ticks == duration && explicit_pitch == Some(pitch) && velocity_raw == velocity)
    {
        return Err("Compact note failed readback");
    }
    Ok(encoded)
}
