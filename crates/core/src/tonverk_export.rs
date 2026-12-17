//! Offline P5 experiment. Keep the import immutable and compare the entire
//! edited session against it. No file access or general velocity encoder.
use crate::{
    device::TONVERK, tonverk_import::Preview, Device, LaneAddress, LaneKind, Note, PatternRef,
    Session,
};
use digi_protocol::tonverk_project::Snapshot;
use std::sync::Arc;

/// A measured transition in this trial. The native bridge separately
/// checks the physical capture, full snapshot and exact event encoding.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct VelocityEdit {
    pub sequence: u32,
    pub event: u32,
    pub tick: u32,
    pub from: u8,
    pub to: u8,
    pub raw_before: u8,
    pub raw_after: u8,
}

pub struct VelocityTrial<const N: usize = 1> {
    original: Session,
    positions: [Position; N],
}

struct Position {
    address: LaneAddress,
    index: usize,
}

#[derive(Clone, Copy)]
enum Target {
    S3Step13,
    S5Step3,
    S5Step11,
}

impl VelocityTrial {
    pub fn import(snapshot: Arc<Snapshot>) -> Result<Self, String> {
        Self::import_targets(snapshot, [Target::S3Step13])
    }

    pub fn import_s5_step11(snapshot: Arc<Snapshot>) -> Result<Self, String> {
        Self::import_targets(snapshot, [Target::S5Step11])
    }

    pub fn target(&self) -> &Note {
        self.targets()[0]
    }

    pub fn edited(&self, velocity: u8) -> Session {
        self.edited_batch([velocity])
    }

    pub fn plan(&self, edited: &Session) -> Result<Option<VelocityEdit>, String> {
        Ok(self.plan_batch(edited)?.pop())
    }
}

impl VelocityTrial<3> {
    pub fn import_multi(snapshot: Arc<Snapshot>) -> Result<Self, String> {
        Self::import_targets(
            snapshot,
            [Target::S3Step13, Target::S5Step3, Target::S5Step11],
        )
    }
}

impl<const N: usize> VelocityTrial<N> {
    fn import_targets(snapshot: Arc<Snapshot>, targets: [Target; N]) -> Result<Self, String> {
        let preview = Preview::new("P5", snapshot)?;
        if preview.coverage.retained_only != 0 {
            return Err("Unresolved or ambiguous native event references".into());
        }
        let mut original = Session::default();
        let device = original.add_device(Device::new("Offline", &TONVERK, 16));
        let mut slots = std::collections::BTreeMap::new();
        for &id in preview.patterns().keys() {
            if id > 2 {
                return Err("Only the measured A01–A03 associations are supported".into());
            }
            slots.insert(id, PatternRef::from_slot(id as usize));
        }
        preview.apply(&mut original, device, &slots)?;
        let positions = targets
            .map(|target| target.resolve(&original, device))
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| "Missing trial targets")?;
        Ok(Self {
            original,
            positions,
        })
    }

    pub fn original(&self) -> &Session {
        &self.original
    }

    pub fn targets(&self) -> [&Note; N] {
        self.positions
            .each_ref()
            .map(|p| &self.original.lane(p.address).unwrap().notes.unwrap()[p.index])
    }

    pub fn edited_batch(&self, velocities: [u8; N]) -> Session {
        let mut next = self.original.clone();
        for (p, velocity) in self.positions.iter().zip(velocities) {
            next.subtrack_mut(p.address).unwrap().notes[p.index].velocity = velocity;
        }
        next
    }

    /// Restore only the allowed velocities on one copy. Comparing the entire
    /// normalized session rejects provenance drift, moves and unrelated edits.
    pub fn plan_batch(&self, edited: &Session) -> Result<Vec<VelocityEdit>, String> {
        let mut normalized = edited.clone();
        let mut changes = Vec::new();
        for (p, original) in self.positions.iter().zip(self.targets()) {
            let note = normalized
                .subtrack_mut(p.address)
                .and_then(|lane| lane.notes.get_mut(p.index))
                .ok_or("Target note was removed")?;
            let to = note.velocity;
            if to == original.velocity {
                continue;
            }
            note.velocity = original.velocity;
            let source = original.source.as_ref().unwrap();
            // The same displayed value can map to different bytes on S5.
            let raw_after = match (source.event.event_id, original.velocity, to) {
                (33, 87, 63) => 126,
                (33 | 43, 87, 64) => 129,
                (45, 88, 64) => 128,
                _ => return Err("Unmeasured velocity edit for this event".into()),
            };
            changes.push(VelocityEdit {
                sequence: source.event.sequence_id,
                event: source.event.event_id,
                tick: source.event.schedule_ticks,
                from: original.velocity,
                to,
                raw_before: source.velocity_raw.unwrap(),
                raw_after,
            });
        }
        if normalized != self.original {
            return Err("Changes outside the target velocities are unsupported".into());
        }
        Ok(changes)
    }
}

impl Target {
    fn resolve(self, original: &Session, device: crate::DeviceId) -> Result<Position, String> {
        let (child, step, id, tick, pitch) = match self {
            Target::S3Step13 => (3, 13, 33, 1440, 64),
            Target::S5Step3 => (5, 3, 43, 240, 67),
            Target::S5Step11 => (5, 11, 45, 1200, 67),
        };
        let address = LaneAddress {
            device,
            pattern: PatternRef::new(0, 0),
            parent: 0,
            lane: LaneKind::Subtrack(child - 1),
        };
        let notes = original
            .lane(address)
            .and_then(|l| l.notes)
            .ok_or_else(|| format!("Missing A01 T1 Subtrack {child}"))?;
        let mut matches = notes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.step == f64::from(step - 1));
        let (index, note) = matches
            .next()
            .ok_or_else(|| format!("Missing S{child} step {step}"))?;
        if matches.next().is_some() {
            return Err(format!("Ambiguous S{child} step {step}"));
        }
        let source = note.source.as_ref().ok_or("Missing native event")?;
        let event = &source.event;
        if (
            event.sequence_id,
            event.event_id,
            event.schedule_ticks,
            event.group,
        ) != (0, id, tick, Some(step - 1))
            || event.event_modifier_id.is_some()
            || event.group_modifier.is_some()
            || source.explicit_pitch != Some(pitch)
            || source.duration_ticks.is_some()
            || note.micro != 0.0
            || note.pitch != pitch
            || !matches!(
                (self, source.velocity_raw, note.velocity),
                (Target::S3Step13, Some(175), 87)
                    | (Target::S3Step13, Some(129), 64)
                    | (Target::S3Step13, Some(126), 63)
                    | (Target::S5Step3, Some(174), 87)
                    | (Target::S5Step3, Some(129), 64)
                    | (Target::S5Step11, Some(177), 88)
                    | (Target::S5Step11, Some(128), 64)
            )
        {
            return Err(format!(
                "Unsupported A01 T1 S{child} step {step} source or modifiers"
            ));
        }
        Ok(Position { address, index })
    }
}
