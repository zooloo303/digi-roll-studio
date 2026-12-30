//! ProjectV19 to editable studio patterns. A preview owns its input. No path,
//! port or active scene participates in conversion or destination resolution.
use crate::{
    device::TONVERK,
    lanes::{
        EventSource, GroupModifier, LockTrig, NoteSource, ObservedSpeed, SequenceSource,
        TRIGGER_PITCHES,
    },
    DeviceId, ModelError, Note, Pattern, PatternRef, Session, TonverkMachine, TonverkTrack, Track,
    TrackScale,
};
use digi_protocol::tonverk_project::{
    EventInfo, EventShape, Inventory, PatternInfo, PatternTrackInfo, SequenceInfo, Snapshot,
    SrcMachineCandidate, SrcNodeInfo, TrigCondition,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

pub type Sources = Arc<BTreeMap<String, Arc<Snapshot>>>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Origin {
    pub snapshot_id: String,
    pub project: String,
    pub pattern_id: u32,
    pub length_ticks: Option<u32>,
}

// Length-delimited logical records, independent of JSON presentation.
fn fingerprint(snapshot: &Snapshot) -> String {
    let mut hash = Sha256::new();
    for (key, bytes) in snapshot.records() {
        for field in [key.as_bytes(), bytes] {
            hash.update((field.len() as u64).to_le_bytes());
            hash.update(field);
        }
    }
    format!("{:x}", hash.finalize())
}

pub(crate) fn validate_sources(session: &Session) -> Result<(), ModelError> {
    let sources = &session.tonverk_sources;
    for (id, snapshot) in sources.iter() {
        if *id != fingerprint(snapshot) {
            return Err(ModelError::InvalidSnapshot(
                "Record checksum mismatch".into(),
            ));
        }
    }
    let check = |id: &str| {
        if sources.contains_key(id) {
            Ok(())
        } else {
            Err(ModelError::InvalidSnapshot(
                "Missing embedded records".into(),
            ))
        }
    };
    for device in &session.devices {
        for pattern in &device.patterns {
            if let Some(origin) = &pattern.tonverk_origin {
                if device.model != &TONVERK {
                    return Err(ModelError::InvalidSnapshot(
                        "Expected Tonverk destination".into(),
                    ));
                }
                check(&origin.snapshot_id)?;
            }
            if device.model != &TONVERK {
                continue;
            }
            for track in pattern.tracks() {
                for n in track.all_notes() {
                    if let Some(id) = n.source.as_ref().and_then(|s| s.event.snapshot_id.as_ref()) {
                        check(id)?;
                    }
                }
                if let Some(tv) = &track.tonverk {
                    if let Some(id) = tv.source.as_ref().and_then(|s| s.snapshot_id.as_ref()) {
                        check(id)?;
                    }
                    for trig in tv.lock_trigs.iter().chain(
                        tv.children()
                            .into_iter()
                            .flatten()
                            .flat_map(|c| &c.lock_trigs),
                    ) {
                        if let Some(id) = trig.source.as_ref().and_then(|s| s.snapshot_id.as_ref())
                        {
                            check(id)?;
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Coverage {
    pub pitched: usize,
    pub children: usize,
    /// Subsets of the imported notes, never extra events.
    pub fills: usize,
    pub conditions: usize,
    pub locks: usize,
    pub retained_only: usize,
    pub outside_loop: usize,
    pub velocity_placeholders: usize,
    pub duration_placeholders: usize,
}

impl Coverage {
    pub fn total(self) -> usize {
        self.pitched + self.children + self.locks + self.retained_only
    }
}

#[derive(Debug)]
pub struct PatternPreview {
    pub id: u32,
    pub pattern: Pattern,
    pub coverage: Coverage,
    pub diagnostics: Vec<String>,
    pub eligible: bool,
}

#[derive(Debug)]
pub struct Preview {
    snapshot: Arc<Snapshot>,
    id: String,
    patterns: BTreeMap<u32, PatternPreview>,
    pub diagnostics: Vec<String>,
    /// Includes orphaned sequences and every pattern before selection.
    pub coverage: Coverage,
    pub samples: usize,
    pub mappings: usize,
}

/// Includes the slot-specific name assigned by Device::new.
pub fn free_slots(device: &crate::Device) -> Vec<PatternRef> {
    if device.model != &TONVERK {
        return vec![];
    }
    // A new Studio box starts with one bank. Offer later banks without
    // allocating or modifying anything until the user confirms.
    device
        .untouched_slots()
        .chain(device.patterns.len()..device.model.project_slots)
        .take_while(|&i| i < device.model.project_slots)
        .map(PatternRef::from_slot)
        .collect()
}

// With default track settings Tonverk can save a trig without writing a
// PatternV2 object at all (H16 T1 was sequence 2032). Only infer a slot for
// an unclaimed, nonempty sequence with a matching KitV2 shell. Never patch
// a malformed or partially decoded pattern, or change the embedded records.
fn implicit_patterns(snapshot: &Snapshot, inv: &Inventory) -> BTreeMap<u32, PatternInfo> {
    let explicit: BTreeSet<_> = inv.patterns.iter().map(|p| p.id).collect();
    let claimed: BTreeSet<_> = inv
        .patterns
        .iter()
        .flat_map(|p| &p.tracks)
        .filter_map(|t| t.sequence_candidate.map(u32::from))
        .collect();
    let mut inferred = BTreeMap::new();
    for seq in &inv.sequences {
        let id = seq.id / TONVERK.num_tracks as u32;
        if id >= TONVERK.project_slots as u32
            || seq.events.is_empty()
            || explicit.contains(&id)
            || claimed.contains(&seq.id)
            || snapshot
                .records()
                .get(&format!("/project/data/kits/{id:05}/tag"))
                .map(Vec::as_slice)
                != Some(b"KitV2")
        {
            continue;
        }
        let pattern = inferred.entry(id).or_insert_with(|| PatternInfo {
            id,
            name: None,
            swing: None,
            length_ticks: None,
            kit_candidate: Some(id),
            tracks: Vec::new(),
        });
        pattern.tracks.push(PatternTrackInfo {
            physical_index: seq.id % TONVERK.num_tracks as u32,
            sequence_candidate: Some(seq.id as u16),
            speed_candidate: Some(1.0),
            mute_on_import: false,
        });
    }
    inferred
}

impl Preview {
    pub fn new(project: &str, snapshot: Arc<Snapshot>) -> Result<Self, String> {
        let inv = snapshot.inspect();
        if !inv.observed_v19_subset {
            return Err(format!(
                "Expected ProjectV19. Found {}.",
                inv.schema.as_deref().unwrap_or("no schema tag")
            ));
        }
        let inferred = implicit_patterns(&snapshot, &inv);
        if inv.patterns.is_empty() && inferred.is_empty() {
            return Err("No stored patterns in this project.".into());
        }
        // Bound allocations of full 16-track studio patterns independently
        // of the size limit on compact records.
        if inv.patterns.len() + inferred.len() > 256 {
            return Err(
                "More than 256 pattern objects. Cannot safely preview this project.".into(),
            );
        }
        let id = fingerprint(&snapshot);
        let mut diagnostics: Vec<_> = inv
            .diagnostics
            .iter()
            .filter(|d| d.code != "partial_decoder")
            .map(|d| format!("{} — {}", d.key, d.message))
            .collect();
        // Explicit references always win. Ambiguous aliases must not
        // multiply source events.
        let mut refs = BTreeMap::<u32, usize>::new();
        let sources = inv.patterns.iter().chain(inferred.values());
        for t in sources.clone().flat_map(|p| &p.tracks) {
            if let Some(seq) = t.sequence_candidate {
                *refs.entry(u32::from(seq)).or_default() += 1;
            }
        }
        let mut coverage = Coverage::default();
        let mut sequences = BTreeMap::new();
        let mut total = 0;
        for seq in &inv.sequences {
            total += seq.events.len();
            if refs.get(&seq.id) == Some(&1) {
                sequences.insert(seq.id, seq);
            } else {
                let count = refs.get(&seq.id).copied().unwrap_or_default();
                diagnostics.push(format!(
                    "Sequence {} has {count} track references. Kept all {} events in the source only.",
                    seq.id, seq.events.len()
                ));
                coverage.retained_only += seq.events.len();
            }
        }
        let mut patterns = BTreeMap::new();
        for p in sources {
            let origin = Origin {
                snapshot_id: id.clone(),
                project: project.into(),
                pattern_id: p.id,
                length_ticks: p.length_ticks,
            };
            let mut row = convert_pattern(&inv, p, origin, &sequences);
            if inferred.contains_key(&p.id) {
                row.diagnostics.insert(0, "No saved pattern settings. Track positions inferred from sequence IDs at default 1× speed. Check before playback.".into());
            }
            coverage.pitched += row.coverage.pitched;
            coverage.children += row.coverage.children;
            coverage.fills += row.coverage.fills;
            coverage.conditions += row.coverage.conditions;
            coverage.locks += row.coverage.locks;
            coverage.retained_only += row.coverage.retained_only;
            coverage.outside_loop += row.coverage.outside_loop;
            coverage.velocity_placeholders += row.coverage.velocity_placeholders;
            coverage.duration_placeholders += row.coverage.duration_placeholders;
            patterns.insert(p.id, row);
        }
        if coverage.total() != total {
            return Err("Event accounting failed. No patterns were applied.".into());
        }
        Ok(Self {
            snapshot,
            id,
            patterns,
            diagnostics,
            coverage,
            samples: inv.samples.len(),
            mappings: inv.mapping_ids.len(),
        })
    }

    pub fn patterns(&self) -> &BTreeMap<u32, PatternPreview> {
        &self.patterns
    }
    pub fn record_count(&self) -> usize {
        self.snapshot.records().len()
    }

    pub fn saved_pattern_id(&self) -> Option<u32> {
        self.snapshot
            .saved_pattern_id()
            .filter(|id| self.patterns.contains_key(id))
    }

    /// Require pristine slots, including names, routing, mutes and lengths.
    /// is_blank() alone would accept a carefully configured empty track.
    pub fn validate(
        &self,
        session: &Session,
        target: DeviceId,
        slots: &BTreeMap<u32, PatternRef>,
    ) -> Result<(), String> {
        let d = session
            .device(target)
            .filter(|d| d.model == &TONVERK)
            .ok_or("Choose a Tonverk device in this session.")?;
        if slots.is_empty() {
            return Err("Select at least one source pattern.".into());
        }
        let available = free_slots(d);
        let mut taken = BTreeSet::new();
        for (source, dest) in slots {
            if !self.patterns.get(source).is_some_and(|p| p.eligible) {
                return Err(format!(
                    "Pattern {source} has no supported track references."
                ));
            }
            if usize::from(dest.index) >= PatternRef::BANK_SIZE
                || dest.slot() >= d.model.project_slots
            {
                return Err("Destination slot is unavailable.".into());
            }
            if !taken.insert(dest.slot()) {
                return Err(format!("{} selected twice.", dest.label()));
            }
            if !available.contains(dest) {
                return Err(format!(
                    "{} has music or settings. Choose an untouched slot.",
                    dest.label()
                ));
            }
        }
        Ok(())
    }

    /// One atomic content edit. The app's ordinary history gesture brackets it.
    pub fn apply(
        &self,
        session: &mut Session,
        target: DeviceId,
        slots: &BTreeMap<u32, PatternRef>,
    ) -> Result<(), String> {
        self.validate(session, target, slots)?;
        let mut next = session.clone();
        Arc::make_mut(&mut next.tonverk_sources)
            .entry(self.id.clone())
            .or_insert_with(|| self.snapshot.clone());
        let d = next.device_mut(target).ok_or("Tonverk was removed.")?;
        let needed = slots.values().map(|s| s.slot() + 1).max().unwrap_or(0);
        if needed > d.patterns.len() {
            let size = needed
                .next_multiple_of(PatternRef::BANK_SIZE)
                .min(d.model.project_slots);
            d.patterns
                .extend((d.patterns.len()..size).map(|i| crate::Device::blank_slot(&TONVERK, i)));
        }
        for (source, dest) in slots {
            let mut pattern = self.patterns[source].pattern.clone();
            for i in 0..TONVERK.note_tracks {
                let track = pattern.track_mut(i).expect("physical audio track");
                for n in &mut track.notes {
                    n.reissue_id();
                }
                if let Some(tv) = &mut track.tonverk {
                    tv.reissue_ids();
                }
            }
            d.patterns[dest.slot()] = Arc::new(pattern);
        }
        next.validate().map_err(|e| e.to_string())?;
        *session = next;
        Ok(())
    }
}

fn machine(node: Option<&SrcNodeInfo>) -> TonverkTrack {
    let mapping = node.and_then(|n| n.mapping_candidate);
    match node.and_then(|n| n.machine_candidate) {
        Some(SrcMachineCandidate::SinglePlayer) => TonverkTrack::new(TonverkMachine::SinglePlayer),
        Some(SrcMachineCandidate::MultiPlayer) => {
            TonverkTrack::new(TonverkMachine::MultiPlayer { mapping })
        }
        Some(SrcMachineCandidate::Subtracks) => TonverkTrack::subtracks(mapping),
        None => TonverkTrack::new(TonverkMachine::Unknown {
            selector: node
                .and_then(|n| n.machine_selector_raw)
                .filter(|v| *v >= 0.0 && *v < u32::MAX as f32 && v.fract() == 0.0)
                .map(|v| v as u32),
        }),
    }
}

const TICKS: u32 = 120;

fn convert_pattern(
    inv: &Inventory,
    p: &PatternInfo,
    origin: Origin,
    sequences: &BTreeMap<u32, &SequenceInfo>,
) -> PatternPreview {
    let mut pattern = Pattern::for_model(&TONVERK);
    if let Some(swing) = p.swing {
        pattern.swing = swing;
    }
    let mut diagnostics = vec![];
    let mut coverage = Coverage::default();
    let mut eligible = false;
    pattern.name = p
        .name
        .clone()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| {
            if p.id < 128 {
                format!(
                    "{} · {}",
                    origin.project,
                    PatternRef::from_slot(p.id as usize).label()
                )
            } else {
                format!("{} · Pattern {}", origin.project, p.id)
            }
        });
    // Resolve the source kit before assigning a destination. A sparse A05
    // can use a different mapping from the same track in A01–A03.
    let kit = p
        .kit_candidate
        .and_then(|id| inv.kits.iter().find(|k| k.id == id));
    if kit.is_none() {
        diagnostics.push(
            "Pattern to kit link unverified. Explicit pitches stay on muted unknown tracks.".into(),
        );
    }
    if p.tracks.len() != TONVERK.num_tracks {
        diagnostics.push(format!(
            "Only {} physical track records found. Missing tracks have no imported data.",
            p.tracks.len()
        ));
    }
    for link in &p.tracks {
        let i = link.physical_index as usize;
        let label = format!("T{}", i + 1);
        let Some(seq) = link
            .sequence_candidate
            .and_then(|n| sequences.get(&u32::from(n)))
            .copied()
        else {
            diagnostics.push(format!("{label} has no unique decoded sequence."));
            continue;
        };
        let Some(track) = pattern.track_mut(i) else {
            diagnostics.push(format!(
                "{label} is outside the physical track range. Sequence {} stays in the source.",
                seq.id
            ));
            coverage.retained_only += seq.events.len();
            continue;
        };
        let Some(ticks) = seq
            .length_ticks
            .filter(|n| *n > 0 && *n % TICKS == 0 && *n <= u32::from(TONVERK.max_steps) * TICKS)
        else {
            diagnostics.push(format!(
                "{label} sequence {} has an unsupported length. Kept {} events in the source only.",
                seq.id,
                seq.events.len()
            ));
            coverage.retained_only += seq.events.len();
            continue;
        };
        let (scale, speed) = match link.speed_candidate {
            Some(1.0) => (TrackScale::One, ObservedSpeed::One),
            Some(0.5) => (TrackScale::Half, ObservedSpeed::Half),
            _ => {
                diagnostics.push(format!(
                    "{label} speed unresolved. Sequence {} stays in the source.",
                    seq.id
                ));
                coverage.retained_only += seq.events.len();
                continue;
            }
        };
        track.length_steps = (ticks / TICKS) as u16;
        track.scale = scale;
        if i >= TONVERK.note_tracks {
            if !seq.events.is_empty() {
                diagnostics.push(format!(
                    "{label} is a bus, send or mix track. Kept {} events from sequence {} in the source only.",
                    seq.events.len(), seq.id
                ));
                coverage.retained_only += seq.events.len();
            }
            continue;
        }
        eligible = true;
        let node = kit.and_then(|k| {
            k.src_nodes
                .iter()
                .find(|n| n.physical_track_candidate == link.physical_index + 1)
        });
        let mut tv = machine(node);
        if link.mute_on_import {
            track.mute = true;
            diagnostics.push(format!(
                "{label} imported muted. Check the saved track settings before unmuting."
            ));
        }
        tv.kit_id = kit.map(|k| k.id);
        tv.source = Some(SequenceSource {
            snapshot_id: Some(origin.snapshot_id.clone()),
            sequence_id: seq.id,
            length_ticks: ticks,
            default_note: seq.default_note,
            default_velocity_raw: seq.default_velocity_raw,
            default_duration_ticks: seq.default_note_duration_ticks,
            speed: Some(speed),
        });
        match tv.machine {
            TonverkMachine::Unknown { .. } => {
                track.mute = true;
                if !seq.events.is_empty() {
                    diagnostics.push(format!("{label} has no verified machine selector. Explicit notes are muted on the main lane. No child assignment inferred."));
                }
            }
            TonverkMachine::Subtracks { mapping: None, .. }
            | TonverkMachine::MultiPlayer { mapping: None } => {
                diagnostics.push(format!("{label} active instrument mapping is unresolved."))
            }
            _ => {}
        }
        let first_notice = diagnostics.len();
        convert_sequence(
            seq,
            track,
            &mut tv,
            &origin.snapshot_id,
            &mut coverage,
            &mut diagnostics,
        );
        // Show the affected physical rows before the per-event expression
        // notices. Sequence IDs are project-local and are not Subtrack numbers.
        if let Some(children) = tv.children() {
            let notices = children.iter().enumerate().filter_map(|(row, child)| {
                let modified = child.notes.iter().filter(|note| {
                    note.source.as_ref().is_some_and(|src| {
                        src.explicit_pitch.is_some() && src.event.event_modifier_id.is_some()
                            && note.cond.is_none() && note.fill.is_none()
                    })
                }).count();
                (modified > 0).then(|| format!(
                    "{label} S{} (MIDI {}) — DRS uses the stored pitch and skips event modifiers on {modified} of {} notes.",
                    row + 1, TRIGGER_PITCHES[row], child.notes.len()
                ))
            });
            diagnostics.splice(first_notice..first_notice, notices);
        }
        // A Subtracks event can survive a switch to Single Player intact
        // while the held TRIG page shows defaults (Pitch 72, A03 T8).
        // Keep the event data available independently of the panel reading.
        if matches!(
            tv.machine,
            TonverkMachine::SinglePlayer | TonverkMachine::MultiPlayer { .. }
        ) && track.notes.iter().any(|n| {
            n.source
                .as_ref()
                .is_some_and(|src| src.velocity_raw.is_some() || src.duration_ticks.is_some())
        }) {
            diagnostics.push(format!(
                "{label} has per-note velocity or length data. The held TRIG page may show different values. Playback on Tonverk is unverified."
            ));
        }
        track.tonverk = Some(Box::new(tv));
    }
    pattern.tonverk_origin = Some(origin);
    PatternPreview {
        id: p.id,
        pattern,
        coverage,
        diagnostics,
        eligible,
    }
}

// The Pitch V63 and L8 captures cover one on-grid note with no event modifier.
pub(crate) fn isolated_trig(seq: &SequenceInfo, src: &NoteSource) -> bool {
    let e = &src.event;
    e.event_modifier_id.is_none()
        && e.group
            .is_some_and(|g| g.checked_mul(TICKS) == Some(e.schedule_ticks))
        && seq.events.iter().all(|other| {
            other.id == e.event_id
                || other.candidate.as_ref().is_some_and(|c| {
                    c.group_candidate.is_some()
                        && c.group_candidate != e.group
                        && c.schedule_ticks != e.schedule_ticks
                })
        })
}

// ProjectV19 stores eight bits for a note velocity. The upper seven give
// the displayed value (128/129 both show 64, 174/175 both show 87).
// Preserve the original byte in the source. A zero MIDI velocity would
// mean note-off, so keep that case on the diagnostic path.
fn note_velocity(raw: u8) -> Option<u8> {
    let velocity = raw >> 1;
    (velocity != 0).then_some(velocity)
}

// Event and group overrides are separate layers. Only resolve conflicts
// for which we have a measured held TRIG display.
fn expression(
    seq: &SequenceInfo,
    src: &NoteSource,
    single_player: bool,
    coverage: &mut Coverage,
    warnings: &mut Vec<String>,
) -> (u8, f64) {
    let event = format!("Sequence {} event {}", seq.id, src.event.event_id);
    let group = src.event.group_modifier.as_ref();
    let group_velocity = group.and_then(|g| g.velocity_raw).map(f32::to_bits);
    let group_duration = group.and_then(|g| g.duration_raw);
    // The two saves retain the same event. L8 also changed the raw velocity
    // within VEL 63. A length-only Studio edit keeps the original float.
    if single_player
        && src.velocity_raw == Some(129)
        && src.duration_ticks == Some(1200)
        && matches!(
            (group_velocity, group_duration),
            (Some(0x3efcfcff), None) | (Some(0x3efcfcff | 0x3efeff01), Some(2.0))
        )
        && isolated_trig(seq, src)
    {
        let (label, length) = if group_duration.is_some() {
            ("held TRIG VEL 63 and LEN 8", 8.)
        } else {
            ("held TRIG VEL 63 and stored note length 10", 10.)
        };
        warnings.push(format!(
            "{event} uses {label} in Studio. The note retains velocity byte 129 and 1,200 ticks. Tonverk playback is unverified."
        ));
        return (63, length);
    }
    let velocity = match (src.velocity_raw, group_velocity) {
        (raw, None) => raw.or(seq.default_velocity_raw).and_then(note_velocity),
        (None, Some(0x3efeff01 | 0x3efcfcff)) => Some(63),
        (None, Some(0x3f008082)) => Some(64),
        _ => None,
    }
    .unwrap_or_else(|| {
        coverage.velocity_placeholders += 1;
        let reason = match (src.velocity_raw, group_velocity) {
            (Some(v), None) => format!("raw byte {v}"),
            (None, Some(bits)) => format!("group value {}", f32::from_bits(bits)),
            (Some(_), Some(_)) => "both group and event overrides".into(),
            (None, None) => "unknown default".into(),
        };
        warnings.push(format!(
            "{event} has unresolved velocity ({reason}). DRS uses 100 as a placeholder."
        ));
        100
    });
    let length = match (
        src.duration_ticks,
        group_duration,
        seq.default_note_duration_ticks,
    ) {
        (None, Some(2.5), _) => 10.0,
        (None, Some(16.0), _) => 64.0,
        (None, Some(32.0), _) => 128.0,
        // Finite values on the observed 120-tick grid. Do not turn an
        // unknown long/special value into the length of the editor.
        (Some(ticks @ 1..=30720), None, _) | (None, None, Some(ticks @ 1..=30720)) => {
            f64::from(ticks) / f64::from(TICKS)
        }
        (raw, group, _) => {
            coverage.duration_placeholders += 1;
            let reason = match (raw, group) {
                (Some(v), None) => format!("{v} stored ticks"),
                (None, Some(v)) => format!("group value {v}"),
                (Some(_), Some(_)) => "both group and event overrides".into(),
                (None, None) => "unknown default".into(),
            };
            warnings.push(format!(
                "{event} has unresolved duration ({reason}). DRS uses one step as a placeholder."
            ));
            1.0
        }
    };
    (velocity, length)
}

fn group_sources(seq: &SequenceInfo) -> BTreeMap<u32, GroupModifier> {
    let mut groups: BTreeMap<_, _> = seq
        .group_modifier_ids
        .iter()
        .map(|&id| {
            (
                id,
                GroupModifier {
                    id,
                    velocity_raw: None,
                    duration_raw: None,
                    pan_raw: None,
                },
            )
        })
        .collect();
    for g in &seq.group_note_candidates {
        if let Some(m) = groups.get_mut(&g.group) {
            m.duration_raw = g.duration_raw;
            m.velocity_raw = g.velocity_raw;
        }
    }
    for g in &seq.group_pan_candidates {
        if let Some(m) = groups.get_mut(&g.group) {
            m.pan_raw = Some(g.raw_value);
        }
    }
    groups
}

fn convert_sequence(
    seq: &SequenceInfo,
    track: &mut Track,
    tv: &mut TonverkTrack,
    snapshot_id: &str,
    coverage: &mut Coverage,
    warnings: &mut Vec<String>,
) {
    let mut references = BTreeMap::new();
    for tick in &seq.ticks {
        for &id in tick.event_ids.iter().flatten() {
            references
                .entry(id)
                .and_modify(|t| *t = None)
                .or_insert(Some(tick.position_ticks));
        }
    }
    let groups = group_sources(seq);
    for group in groups.values() {
        if seq.group_conditions.contains_key(&group.id) {
            if tv.children().is_some() {
                warnings.push(format!(
                    "Sequence {} group {} has a shared condition with unknown Subtrack scope. Preserved in the source only.",
                    seq.id, group.id
                ));
            }
            continue;
        }
        if group.velocity_raw.is_none() && group.duration_raw.is_none() && group.pan_raw.is_none() {
            warnings.push(format!(
                "Sequence {} group {} has opaque modifiers. Parameters kept in the source only.",
                seq.id, group.id
            ));
        }
    }
    if !seq.event_modifier_ids.is_empty() {
        warnings.push(format!(
            "Sequence {} retains {} event modifiers. DRS imports recognized trig conditions and child pitches. Other settings, including parameter locks, stay in the source.",
            seq.id, seq.event_modifier_ids.len()
        ));
    }
    for event in &seq.events {
        let Some(c) = &event.candidate else {
            warnings.push(format!(
                "Sequence {} E{} has an opaque event layout. Source only.",
                seq.id, event.id
            ));
            coverage.retained_only += 1;
            continue;
        };
        if c.schedule_ticks >= u32::from(track.length_steps) * TICKS {
            coverage.outside_loop += 1;
        }
        let result = if references.get(&event.id) != Some(&Some(c.schedule_ticks)) {
            Err("Missing, repeated or conflicting tick reference")
        } else if c.schedule_ticks >= u32::from(TONVERK.max_steps) * TICKS {
            Err("Beyond the 256-step editor")
        } else {
            let source = EventSource {
                snapshot_id: Some(snapshot_id.into()),
                sequence_id: seq.id,
                event_id: event.id,
                schedule_ticks: c.schedule_ticks,
                group: c.group_candidate,
                event_modifier_id: seq
                    .event_modifier_ids
                    .binary_search(&event.id)
                    .ok()
                    .map(|_| event.id),
                group_modifier: c.group_candidate.and_then(|id| groups.get(&id)).cloned(),
            };
            place(track, tv, seq, event, &c.shape, source, coverage, warnings)
        };
        if let Err(reason) = result {
            coverage.retained_only += 1;
            warnings.push(format!(
                "Sequence {} E{} at tick {} — {reason}. Source only.",
                seq.id, event.id, c.schedule_ticks
            ));
        }
    }
}

fn place(
    track: &mut Track,
    tv: &mut TonverkTrack,
    seq: &SequenceInfo,
    event: &EventInfo,
    shape: &EventShape,
    source: EventSource,
    coverage: &mut Coverage,
    warnings: &mut Vec<String>,
) -> Result<(), &'static str> {
    let ticks = source.schedule_ticks;
    let position = f64::from(ticks) / f64::from(TICKS);
    let EventShape::NoteCandidate {
        duration_ticks,
        explicit_pitch,
        velocity_raw,
    } = *shape
    else {
        if tv.children().is_some() {
            warnings.push(format!(
                "Sequence {} E{} lock trig kept on the parent. Its child scope is unresolved.",
                seq.id, event.id
            ));
        }
        tv.lock_trigs.push(LockTrig {
            step: position,
            source: Some(Arc::new(source)),
        });
        coverage.locks += 1;
        return Ok(());
    };
    let pitch = match (explicit_pitch, event.modifier_pitch_candidate) {
        (Some(p), _) => p,
        (None, Some(p)) if tv.children().is_some() && TRIGGER_PITCHES.contains(&p) => {
            warnings.push(format!(
                "Sequence {} event {} uses modifier pitch {p} for child placement. Audible overrides remain unverified.",
                seq.id, event.id
            ));
            p
        }
        _ => return Err("No verified pitch or child"),
    };
    if tv.children().is_none()
        && explicit_pitch.is_some()
        && source.event_modifier_id.is_some()
        && event.condition.is_none()
    {
        warnings.push(format!(
            "Sequence {} event {} shows stored pitch {pitch}. Its event modifier is preserved without assuming precedence.",
            seq.id, event.id
        ));
    }
    // Subtracks at the same tick share a group ID. Never copy an event's
    // condition to its siblings. Single Player saves use the group itself.
    let group_condition = if tv.children().is_none() {
        source
            .group
            .and_then(|id| seq.group_conditions.get(&id).copied())
    } else {
        None
    };
    let condition = match (event.condition, group_condition) {
        (Some(a), Some(b)) if a != b => {
            warnings.push(format!(
                "Sequence {} event {} has conflicting event and group conditions. Both stay in the source only.",
                seq.id, event.id
            ));
            None
        }
        (event, group) => event.or(group),
    };
    let single_player = matches!(tv.machine, TonverkMachine::SinglePlayer);
    let notes = if let Some(children) = tv.children_mut() {
        let lane = TRIGGER_PITCHES
            .iter()
            .position(|&p| p == pitch)
            .ok_or("Pitch outside the eight observed child triggers")?;
        coverage.children += 1;
        &mut Arc::make_mut(&mut children[lane]).notes
    } else {
        coverage.pitched += 1;
        &mut track.notes
    };
    let src = NoteSource {
        event: source,
        explicit_pitch,
        modifier_pitch_candidate: event.modifier_pitch_candidate,
        velocity_raw,
        duration_ticks,
    };
    let (vel, len) = expression(seq, &src, single_player, coverage, warnings);
    // Use a nearby grid point plus signed microtiming. Never round into a
    // different loop or beyond the editor. Group identity is independent.
    let next = ticks / TICKS + 1;
    let anchor = if ticks % TICKS > TICKS / 2
        && next != u32::from(track.length_steps)
        && next < u32::from(TONVERK.max_steps)
    {
        next
    } else {
        ticks / TICKS
    };
    let micro = (f64::from(ticks) - f64::from(anchor * TICKS)) / f64::from(TICKS);
    let mut note = Note::new(f64::from(anchor), pitch, len, vel, micro);
    if let Some(condition) = condition {
        match condition {
            TrigCondition::Fill(active) => note.fill = Some(active),
            TrigCondition::Previous(on) => note.cond = Some(if on { "PRE" } else { "!PRE" }.into()),
            TrigCondition::Neighbour(on) => {
                note.cond = Some(if on { "NEI" } else { "!NEI" }.into())
            }
            TrigCondition::First(on) => note.cond = Some(if on { "1ST" } else { "!1ST" }.into()),
            TrigCondition::Ratio { a, b, inverted } => {
                let prefix = if inverted { "!" } else { "" };
                note.cond = Some(format!("{prefix}{a}:{b}"));
            }
        }
        coverage.fills += usize::from(note.fill.is_some());
        coverage.conditions += usize::from(note.cond.is_some());
    }
    note.source = Some(Arc::new(src));
    notes.push(note);
    Ok(())
}
