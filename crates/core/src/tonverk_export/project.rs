//! Derive a closed set of event replacements from the immutable import. No
//! device path or record value is accepted from the editable pattern itself.
use crate::{
    device::TONVERK, tonverk_import::Preview, DeviceId, Note, Pattern, PatternRef, Session,
    TonverkMachine,
};
use digi_protocol::tonverk_project::{edit_note, Snapshot};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Debug, serde::Serialize)]
pub struct Change {
    pub key: String,
    pub before: Vec<u8>,
    pub after: Vec<u8>,
}

#[derive(Debug)]
pub struct ProjectPlan {
    project: String,
    source: Arc<Snapshot>,
    changes: BTreeMap<String, Change>,
    patterns: Vec<(PatternRef, u32, usize)>,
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
            plan.diff(&row.pattern, edited)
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

    fn diff(&mut self, original: &Pattern, edited: &Pattern) -> Result<(), String> {
        let mut normalized = edited.clone();
        for (i, base) in original.tracks().iter().enumerate() {
            let track = normalized.track_mut(i).ok_or("Missing track.")?;
            // Studio-only routing, audition and visibility never reach the device.
            track.out_port.clone_from(&base.out_port);
            track.channel = base.channel;
            track.mute = base.mute;
            track.solo = base.solo;
            track.ghost_hidden = base.ghost_hidden;
            let pitched = base.tonverk.as_ref().is_some_and(|tv| {
                matches!(
                    tv.machine,
                    TonverkMachine::SinglePlayer | TonverkMachine::MultiPlayer { .. }
                )
            });
            self.lane(&base.notes, &mut track.notes, pitched, false)
                .map_err(|e| format!("T{} · {e}", i + 1))?;
            if let (Some(old), Some(new)) = (
                base.children(),
                track
                    .tonverk
                    .as_deref_mut()
                    .and_then(|tv| tv.children_mut()),
            ) {
                for (j, (a, b)) in old.iter().zip(new).enumerate() {
                    let b = Arc::make_mut(b);
                    b.mute = a.mute;
                    b.solo = a.solo;
                    self.lane(&a.notes, &mut b.notes, false, true)
                        .map_err(|e| format!("T{} S{} · {e}", i + 1, j + 1))?;
                }
            }
        }
        if normalized != *original {
            return Err("Track, pattern or automation changes are unsupported.".into());
        }
        Ok(())
    }

    fn lane(
        &mut self,
        base: &[Note],
        edited: &mut [Note],
        pitched: bool,
        child: bool,
    ) -> Result<(), String> {
        if base.len() != edited.len() {
            return Err("Added or deleted notes are unsupported.".into());
        }
        for (a, b) in base.iter().zip(edited) {
            b.id = a.id;
            if a == b {
                continue;
            }
            let src = a.source.as_ref().ok_or("Missing note source.")?;
            let event = &src.event;
            if a.source != b.source
                || src.explicit_pitch != Some(a.pitch)
                || event.event_modifier_id.is_some()
                || event.group_modifier.is_some()
                || !(pitched || child)
            {
                return Err(
                    "Unknown machine, modified source or native modifiers on this note.".into(),
                );
            }
            if child && b.pitch != a.pitch {
                return Err("Moving between subtracks is unsupported.".into());
            }
            let key = format!(
                "/project/data/sequences/{:05}/data/events/{:010}",
                event.sequence_id, event.event_id
            );
            let before = self
                .source
                .records()
                .get(&key)
                .ok_or("Missing source event.")?
                .clone();
            let velocity = if b.velocity == a.velocity {
                src.velocity_raw
            } else {
                Some(measured_velocity(b.velocity, &key, &before)?)
            };
            let duration = if b.len == a.len {
                src.duration_ticks
            } else {
                let ticks = (b.len * 120.).round();
                if !(1.0..=30720.).contains(&ticks) || (ticks / 120. - b.len).abs() > 1e-10 {
                    return Err("Length must be an exact number of Tonverk ticks.".into());
                }
                Some(ticks as u32)
            };
            let after = edit_note(&before, b.pitch, duration, velocity)?;
            b.len = a.len;
            b.pitch = a.pitch;
            b.velocity = a.velocity;
            if a != b {
                return Err("Timing, conditions and trigger changes are unsupported.".into());
            }
            if before == after
                || self
                    .changes
                    .insert(key.clone(), Change { key, before, after })
                    .is_some()
            {
                return Err("Ambiguous note replacement.".into());
            }
        }
        Ok(())
    }

    /// Compare the complete key set, including opaque records and skipped patterns.
    pub fn verify(&self, output: &Snapshot) -> Result<(), String> {
        if self.source.records().len() != output.records().len() {
            return Err("Project record count changed.".into());
        }
        for (k, v) in self.source.records() {
            let expected = self.changes.get(k).map_or(v, |c| &c.after);
            if output.records().get(k) != Some(expected) {
                return Err(format!("Project verification failed at {k}"));
            }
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
