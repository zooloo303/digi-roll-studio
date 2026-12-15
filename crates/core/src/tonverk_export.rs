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

pub struct VelocityTrial {
    original: Session,
    address: LaneAddress,
    index: usize,
}

impl VelocityTrial {
    pub fn import(snapshot: Arc<Snapshot>) -> Result<Self, String> {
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
        let address = LaneAddress {
            device,
            pattern: PatternRef::new(0, 0),
            parent: 0,
            lane: LaneKind::Subtrack(2),
        };
        let notes = original
            .lane(address)
            .and_then(|l| l.notes)
            .ok_or("Missing A01 T1 Subtrack 3")?;
        let mut matches = notes.iter().enumerate().filter(|(_, n)| n.step == 12.0);
        let (index, note) = matches.next().ok_or("Missing S3 step 13")?;
        if matches.next().is_some() {
            return Err("Ambiguous S3 step 13".into());
        }
        let source = note.source.as_ref().ok_or("Missing native event")?;
        let event = &source.event;
        if (
            event.sequence_id,
            event.event_id,
            event.schedule_ticks,
            event.group,
        ) != (0, 33, 1440, Some(12))
            || event.event_modifier_id.is_some()
            || event.group_modifier.is_some()
            || source.explicit_pitch != Some(64)
            || source.duration_ticks.is_some()
            || note.micro != 0.0
            || note.pitch != 64
            || !matches!(
                (source.velocity_raw, note.velocity),
                (Some(175), 87) | (Some(129), 64) | (Some(126), 63)
            )
        {
            return Err("Unsupported A01 T1 S3 step 13 source or modifiers".into());
        }
        Ok(Self {
            original,
            address,
            index,
        })
    }

    pub fn original(&self) -> &Session {
        &self.original
    }

    pub fn target(&self) -> &Note {
        // The address and index were resolved against this immutable session.
        &self.original.lane(self.address).unwrap().notes.unwrap()[self.index]
    }

    pub fn edited(&self, velocity: u8) -> Session {
        let mut next = self.original.clone();
        next.subtrack_mut(self.address).unwrap().notes[self.index].velocity = velocity;
        next
    }

    pub fn plan(&self, edited: &Session) -> Result<Option<VelocityEdit>, String> {
        if edited == &self.original {
            return Ok(None);
        }
        // Undo only the measured field on a copy. This also rejects moved or
        // duplicated notes, changed provenance and unrelated session edits.
        let mut normalized = edited.clone();
        let note = normalized
            .subtrack_mut(self.address)
            .and_then(|lane| lane.notes.get_mut(self.index))
            .ok_or("Target note was removed")?;
        let to = note.velocity;
        note.velocity = self.target().velocity;
        // Only the measured encodings for this trig. Other trigs can store
        // different bytes for the same displayed velocity.
        let raw_after = match (note.velocity, to) {
            (87, 63) => 126,
            (87, 64) => 129,
            _ => return Err("Only A01 T1 S3 step 13 VEL 87 to 63 or 64 is supported".into()),
        };
        if normalized != self.original {
            return Err("Changes outside the target velocity are unsupported".into());
        }
        let source = self.target().source.as_ref().unwrap();
        Ok(Some(VelocityEdit {
            sequence: source.event.sequence_id,
            event: source.event.event_id,
            tick: source.event.schedule_ticks,
            from: self.target().velocity,
            to,
            raw_before: source.velocity_raw.unwrap(),
            raw_after,
        }))
    }
}
