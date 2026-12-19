//! Derive a closed set of sequence edits from the immutable import. No
//! device path or record value is accepted from the editable pattern itself.
use crate::{device::TONVERK, tonverk_import::Preview, DeviceId, Pattern, PatternRef, Session};
use digi_protocol::tonverk_project::Snapshot;
mod sequence;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Debug, serde::Serialize)]
pub struct Change {
    pub key: String,
    pub before: Option<Vec<u8>>,
    pub after: Option<Vec<u8>>,
}

#[derive(Debug)]
pub struct ProjectPlan {
    project: String,
    source: Arc<Snapshot>,
    changes: BTreeMap<String, Change>,
    structural: BTreeSet<u32>,
    patterns: Vec<(PatternRef, u32, usize)>,
}

#[derive(Clone, Copy)]
enum Target {
    Notes,
    SinglePlayerTrig,
}

impl ProjectPlan {
    pub fn project(&self) -> &str {
        &self.project
    }
    pub fn source(&self) -> &Snapshot {
        &self.source
    }
    pub fn changes(&self) -> &BTreeMap<String, Change> {
        &self.changes
    }
    pub fn patterns(&self) -> &[(PatternRef, u32, usize)] {
        &self.patterns
    }

    /// One source per export. A DRS slot can differ from its native pattern ID.
    pub fn new(session: &Session, device: DeviceId, slots: &[PatternRef]) -> Result<Self, String> {
        Self::build(session, device, slots, Target::Notes)
    }

    /// Opt in to one measured held-TRIG edit. Never infer this intent from
    /// an ordinary note edit, even when the current group has only one note.
    pub fn single_player_trig(
        session: &Session,
        device: DeviceId,
        slot: PatternRef,
    ) -> Result<Self, String> {
        let plan = Self::build(session, device, &[slot], Target::SinglePlayerTrig)?;
        if plan.changes.len() != 1 {
            return Err("Select one isolated Single Player trig.".into());
        }
        Ok(plan)
    }

    fn build(
        session: &Session,
        device: DeviceId,
        slots: &[PatternRef],
        target: Target,
    ) -> Result<Self, String> {
        let device = session
            .device(device)
            .filter(|d| d.model == &TONVERK)
            .ok_or("Choose a Tonverk.")?;
        let pattern = |slot: &PatternRef| {
            device
                .pattern(slot.slot())
                .filter(|_| slot.index < 16)
                .ok_or_else(|| format!("{} is unavailable.", slot.label()))
        };
        let first = pattern(slots.first().ok_or("Select imported patterns.")?)?;
        let origin = first
            .tonverk_origin
            .as_ref()
            .ok_or("Import a saved Tonverk project first.")?;
        let source = session
            .tonverk_sources
            .get(&origin.snapshot_id)
            .ok_or("Missing source records.")?
            .clone();
        let preview = Preview::new(&origin.project, source.clone())?;
        let mut plan = Self {
            project: origin.project.clone(),
            source,
            changes: BTreeMap::new(),
            structural: BTreeSet::new(),
            patterns: vec![],
        };
        let mut selected = BTreeSet::new();
        for slot in slots {
            let edited = pattern(slot)?;
            let id = edited
                .tonverk_origin
                .as_ref()
                .ok_or("Choose only imported patterns.")?
                .pattern_id;
            if !selected.insert(id) {
                return Err("Two slots target the same native pattern.".into());
            }
            let row = preview
                .patterns()
                .get(&id)
                .filter(|p| p.eligible)
                .ok_or("Missing source pattern.")?;
            if edited.tonverk_origin != row.pattern.tonverk_origin {
                return Err("Choose patterns from one saved project.".into());
            }
            let before = plan.changes.len();
            plan.diff(&row.pattern, edited, target)
                .map_err(|e| format!("{} · {e}", slot.label()))?;
            let count = plan.changes.len() - before;
            if count > 0 {
                plan.patterns.push((*slot, id, count));
            }
        }
        if plan.changes.is_empty() {
            return Err("No edited notes in these patterns.".into());
        }
        Ok(plan)
    }

    fn diff(&mut self, original: &Pattern, edited: &Pattern, target: Target) -> Result<(), String> {
        let mut normalized = edited.clone();
        for (i, base) in original.tracks().iter().enumerate() {
            let track = normalized.track_mut(i).ok_or("Missing track.")?;
            // Studio-only routing, audition and visibility never reach the device.
            track.out_port.clone_from(&base.out_port);
            track.channel = base.channel;
            track.mute = base.mute;
            track.solo = base.solo;
            track.ghost_hidden = base.ghost_hidden;
            self.sequence(base, track, target)
                .map_err(|e| format!("T{} · {e}", i + 1))?;
            track.notes.clone_from(&base.notes);
            if let (Some(old), Some(new)) = (
                base.children(),
                track
                    .tonverk
                    .as_deref_mut()
                    .and_then(|tv| tv.children_mut()),
            ) {
                for (a, b) in old.iter().zip(new) {
                    let b = Arc::make_mut(b);
                    b.mute = a.mute;
                    b.solo = a.solo;
                    b.notes.clone_from(&a.notes);
                }
            }
        }
        if normalized != *original {
            return Err("Track, pattern or automation changes are unsupported.".into());
        }
        Ok(())
    }

    fn change(&mut self, key: String, after: Option<Vec<u8>>) -> Result<(), String> {
        let before = self.source.records().get(&key).cloned();
        if before == after {
            return Ok(());
        }
        if self
            .changes
            .insert(key.clone(), Change { key, before, after })
            .is_some()
        {
            return Err("Multiple edits target one native record.".into());
        }
        Ok(())
    }

    /// Compare the complete key set, including opaque records and skipped patterns.
    pub fn verify(&self, output: &Snapshot) -> Result<(), String> {
        let mut count = self.source.records().len();
        for (key, c) in &self.changes {
            count += usize::from(c.before.is_none());
            count -= usize::from(c.after.is_none());
            if output.records().get(key) != c.after.as_ref() {
                return Err(format!("Project verification failed at {key}"));
            }
        }
        if count != output.records().len() {
            return Err("Project record count changed.".into());
        }
        for (k, v) in self.source.records() {
            if !self.changes.contains_key(k) && output.records().get(k) != Some(v) {
                return Err(format!("Project verification failed at {k}"));
            }
        }
        for &id in &self.structural {
            output.checked_sequence(id)?;
        }
        Ok(())
    }
}

// Only use values whose display has been measured. Preserve untouched raw
// bytes, including the alternate encodings for the same displayed value.
fn measured_velocity(velocity: u8, key: &str, before: &[u8]) -> Result<u8, String> {
    Ok(match velocity {
        1 => 2,
        63 => 126,
        // Only Decode 35 → 36 demonstrated the alternate 64 encoding.
        64 if key == "/project/data/sequences/00000/data/events/0000000045"
            && before == [2, 2, 0, 1, 67, 1, 177, 1, 10, 176, 9] =>
        {
            128
        }
        64 => 129,
        65 => 131,
        66 => 133,
        72 => 145,
        86 => 172,
        87 => 175,
        88 => 177,
        100 => 201,
        127 => 255,
        _ => {
            return Err(format!(
            "VEL {velocity} is unverified. Supported values are 1, 63–66, 72, 86–88, 100 and 127."
        ))
        }
    })
}
