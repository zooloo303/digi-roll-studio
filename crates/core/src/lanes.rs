//! Pattern-scoped addressing. A Tonverk Subtracks parent owns one clock,
//! route and supertrack. The eight child sequences contain no copies of them.
//! Native coordinates are provenance, never the editable note's identity.

use crate::{
    device::TONVERK, DeviceId, DeviceModel, ModelError, Note, PLockLane, PatternRef, Session,
    Track, TrackScale,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const CHILDREN: usize = 8;
pub use digi_protocol::tonverk_instrument::DRUM_PITCHES as TRIGGER_PITCHES;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LaneKind {
    Main,
    Subtrack(u8),
    Supertrack,
}

/// All indices are zero-based. Resolution never follows the current scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LaneAddress {
    pub device: DeviceId,
    pub pattern: PatternRef,
    pub parent: usize,
    pub lane: LaneKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SequenceSource {
    /// Stable across moves and copies, even between two native projects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_id: Option<String>,
    pub sequence_id: u32,
    pub length_ticks: u32,
    pub default_note: Option<u8>,
    pub default_velocity_raw: Option<u8>,
    pub default_duration_ticks: Option<u32>,
    /// No interpretation of other playback ratios.
    pub speed: Option<ObservedSpeed>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ObservedSpeed {
    One,
    Half,
}

/// Immutable facts from the original save. Multiple copies can cite the same
/// event. Group and event overrides are independent, even on one tick.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EventSource {
    /// Stable across moves and copies, even between two native projects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_id: Option<String>,
    pub sequence_id: u32,
    pub event_id: u32,
    pub schedule_ticks: u32,
    pub group: Option<u32>,
    pub event_modifier_id: Option<u32>,
    pub group_modifier: Option<GroupModifier>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GroupModifier {
    pub id: u32,
    pub pan_raw: Option<f32>,
    pub duration_raw: Option<f32>,
    pub velocity_raw: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoteSource {
    pub event: EventSource,
    pub explicit_pitch: Option<u8>,
    pub modifier_pitch_candidate: Option<u8>,
    pub velocity_raw: Option<u8>,
    pub duration_ticks: Option<u32>,
}

/// A yellow trig can exist without a parameter value. It never emits a note.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LockTrig {
    pub step: f64,
    pub source: Option<Arc<EventSource>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Subtrack {
    pub name: String,
    pub mute: bool,
    pub solo: bool,
    pub notes: Vec<Note>,
    pub plocks: Vec<PLockLane>,
    pub lock_trigs: Vec<LockTrig>,
}

impl Subtrack {
    pub fn has_sequence_data(&self) -> bool {
        !self.notes.is_empty() || !self.plocks.is_empty() || !self.lock_trigs.is_empty()
    }

    /// Clear the entire row, preserving its name, mute and solo.
    pub fn clear_sequence(&mut self) -> bool {
        let changed = self.has_sequence_data();
        self.notes.clear();
        self.plocks.clear();
        self.lock_trigs.clear();
        changed
    }
}

pub type Children = [Arc<Subtrack>; CHILDREN];

/// Mapping zero is valid. Only the current machine's mapping belongs here.
/// The session's standalone Kit Builder draft has no implied assignment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "kind",
    deny_unknown_fields
)]
pub enum TonverkMachine {
    Unknown {
        selector: Option<u32>,
    },
    SinglePlayer,
    MultiPlayer {
        mapping: Option<u32>,
    },
    Subtracks {
        mapping: Option<u32>,
        children: Children,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TonverkTrack {
    pub machine: TonverkMachine,
    pub kit_id: Option<u32>,
    pub source: Option<SequenceSource>,
    /// Main for pitched tracks, shared automation for Subtracks.
    pub lock_trigs: Vec<LockTrig>,
}

impl TonverkTrack {
    pub fn new(machine: TonverkMachine) -> Self {
        Self {
            machine,
            kit_id: None,
            source: None,
            lock_trigs: Vec::new(),
        }
    }

    pub fn subtracks(mapping: Option<u32>) -> Self {
        Self::new(TonverkMachine::Subtracks {
            mapping,
            children: std::array::from_fn(|i| {
                Arc::new(Subtrack {
                    name: format!("Subtrack {}", i + 1),
                    ..Default::default()
                })
            }),
        })
    }

    pub fn children(&self) -> Option<&Children> {
        match &self.machine {
            TonverkMachine::Subtracks { children, .. } => Some(children),
            _ => None,
        }
    }

    pub(crate) fn children_mut(&mut self) -> Option<&mut Children> {
        match &mut self.machine {
            TonverkMachine::Subtracks { children, .. } => Some(children),
            _ => None,
        }
    }

    pub(crate) fn reissue_ids(&mut self) {
        if let Some(children) = self.children_mut() {
            for child in children {
                for note in &mut Arc::make_mut(child).notes {
                    note.reissue_id();
                }
            }
        }
    }
}

impl Track {
    pub fn children(&self) -> Option<&Children> {
        self.tonverk.as_deref()?.children()
    }

    pub fn note_count(&self) -> usize {
        self.notes.len()
            + self
                .children()
                .into_iter()
                .flatten()
                .map(|c| c.notes.len())
                .sum::<usize>()
    }

    /// All note starts for track summaries. Playback needs the lane as well.
    pub fn all_notes(&self) -> impl Iterator<Item = &Note> {
        self.notes
            .iter()
            .chain(self.children().into_iter().flatten().flat_map(|c| &c.notes))
    }

    pub(crate) fn requires_v3(&self, include_late_notes: bool) -> bool {
        self.tonverk.is_some()
            || self.length_steps > crate::edit_ops::MAX_STEPS
            || self
                .plocks
                .iter()
                .any(|l| l.values.len() > crate::model::PLOCK_STEPS)
            || self.notes.iter().any(|n| {
                n.source.is_some()
                    || (include_late_notes && n.step >= f64::from(crate::edit_ops::MAX_STEPS))
            })
    }

    pub(crate) fn validate_lanes(
        &self,
        model: &DeviceModel,
        index: usize,
    ) -> Result<(), ModelError> {
        let invalid = |reason| ModelError::InvalidLane {
            track: index,
            reason,
        };
        // Older editors allowed 128-step studio loops and padded lanes even
        // for 64-step boxes. Keep those sessions readable without widening
        // their hardware limits or truncating a saved edit.
        let capacity = model.plock_capacity();
        if self.length_steps == 0 || usize::from(self.length_steps) > capacity {
            return Err(invalid("length exceeds the studio grid or is zero"));
        }
        if self.plocks.iter().any(|l| l.values.len() > capacity) {
            return Err(invalid("p-lock lane exceeds its capacity"));
        }
        if model.key != TONVERK.key || index >= model.note_tracks {
            if self.tonverk.is_some() || self.notes.iter().any(|n| n.source.is_some()) {
                return Err(invalid(
                    "Tonverk machine data requires a Tonverk audio parent",
                ));
            }
            return Ok(());
        }
        let valid_step = |s: f64| (0.0..f64::from(model.max_steps)).contains(&s);
        let valid_notes =
            |notes: &[Note]| notes.iter().all(|n| valid_step(n.step) && n.pitch <= 127);
        let valid_locks = |locks: &[LockTrig]| locks.iter().all(|t| valid_step(t.step));
        if !valid_notes(&self.notes)
            || self
                .tonverk
                .as_ref()
                .is_some_and(|t| !valid_locks(&t.lock_trigs))
        {
            return Err(invalid("invalid Tonverk position or pitch"));
        }
        if let Some(children) = self.children() {
            if !self.notes.is_empty() {
                return Err(invalid(
                    "a Subtracks supertrack cannot also contain main notes",
                ));
            }
            for c in children {
                if !valid_notes(&c.notes)
                    || !valid_locks(&c.lock_trigs)
                    || c.plocks.iter().any(|l| l.values.len() > capacity)
                {
                    return Err(invalid("invalid child note, lock trig or lane capacity"));
                }
            }
        }
        Ok(())
    }
}

/// The parent supplies timing and routing to every view. None for notes
/// denotes automation only, distinct from an empty, editable note lane.
pub struct Lane<'a> {
    pub parent: &'a Track,
    pub child: Option<&'a Subtrack>,
    pub max_steps: u16,
    pub trigger_pitch: Option<u8>,
    pub notes: Option<&'a [Note]>,
    pub plocks: &'a [PLockLane],
    pub lock_trigs: &'a [LockTrig],
}

impl Lane<'_> {
    /// Notes outside the editable loop are retained for later length changes.
    pub fn out_of_loop(&self) -> impl Iterator<Item = &Note> {
        self.notes
            .unwrap_or_default()
            .iter()
            .filter(|n| n.step >= f64::from(self.parent.length_steps))
    }
}

pub struct LaneMut<'a> {
    pub length_steps: u16,
    pub scale: TrackScale,
    pub max_steps: u16,
    pub notes: Option<&'a mut Vec<Note>>,
    pub plocks: &'a mut Vec<PLockLane>,
    pub lock_trigs: Option<&'a mut Vec<LockTrig>>,
}

impl Session {
    fn lane_parent(&self, a: LaneAddress) -> Option<(&DeviceModel, &Track)> {
        let d = self.device(a.device)?;
        if a.pattern.index >= 16 || a.parent >= d.model.note_tracks {
            return None;
        }
        let t = d.pattern(a.pattern.slot())?.track(a.parent)?;
        if d.model.key != TONVERK.key && t.tonverk.is_some() {
            return None;
        }
        Some((d.model, t))
    }

    pub fn lane(&self, a: LaneAddress) -> Option<Lane<'_>> {
        let (model, parent) = self.lane_parent(a)?;
        let children = parent.children();
        let mut lane = Lane {
            parent,
            child: None,
            max_steps: model.max_steps,
            trigger_pitch: None,
            notes: None,
            plocks: &parent.plocks,
            lock_trigs: parent
                .tonverk
                .as_ref()
                .map_or(&[], |t| t.lock_trigs.as_slice()),
        };
        match a.lane {
            LaneKind::Main if children.is_none() => lane.notes = Some(&parent.notes),
            LaneKind::Supertrack if children.is_some() => {}
            LaneKind::Subtrack(i) => {
                let child = children?.get(usize::from(i))?;
                lane.child = Some(child);
                lane.trigger_pitch = Some(TRIGGER_PITCHES[usize::from(i)]);
                lane.notes = Some(&child.notes);
                lane.plocks = &child.plocks;
                lane.lock_trigs = &child.lock_trigs;
            }
            _ => return None,
        }
        Some(lane)
    }

    /// Change child labels and local mix state without detaching its siblings.
    pub fn subtrack_mut(&mut self, a: LaneAddress) -> Option<&mut Subtrack> {
        let LaneKind::Subtrack(i) = a.lane else {
            return None;
        };
        self.lane(a)?;
        let children = self
            .device_mut(a.device)?
            .pattern_mut(a.pattern.slot())?
            .track_mut(a.parent)?
            .tonverk
            .as_mut()?
            .children_mut()?;
        Some(Arc::make_mut(children.get_mut(usize::from(i))?))
    }

    pub fn lane_mut(&mut self, a: LaneAddress) -> Option<LaneMut<'_>> {
        let max_steps = self.lane(a)?.max_steps;
        let t = self
            .device_mut(a.device)?
            .pattern_mut(a.pattern.slot())?
            .track_mut(a.parent)?;
        let (notes, plocks, lock_trigs) = match a.lane {
            LaneKind::Subtrack(i) => {
                let c = Arc::make_mut(
                    t.tonverk
                        .as_mut()?
                        .children_mut()?
                        .get_mut(usize::from(i))?,
                );
                (Some(&mut c.notes), &mut c.plocks, Some(&mut c.lock_trigs))
            }
            _ => (
                (a.lane == LaneKind::Main).then_some(&mut t.notes),
                &mut t.plocks,
                t.tonverk.as_mut().map(|t| &mut t.lock_trigs),
            ),
        };
        Some(LaneMut {
            length_steps: t.length_steps,
            scale: t.scale,
            max_steps,
            notes,
            plocks,
            lock_trigs,
        })
    }

    pub fn lane_addresses(
        &self,
        device: DeviceId,
        pattern: PatternRef,
    ) -> impl Iterator<Item = LaneAddress> + '_ {
        let device_and_slot = self.device(device).and_then(|d| {
            if pattern.index >= 16 {
                return None;
            }
            Some((d.model, d.pattern(pattern.slot())?))
        });
        device_and_slot.into_iter().flat_map(move |(model, slot)| {
            slot.tracks()
                .iter()
                .take(model.note_tracks)
                .enumerate()
                .flat_map(move |(parent, track)| {
                    let nested = model == &TONVERK && track.children().is_some();
                    let a = LaneAddress {
                        device,
                        pattern,
                        parent,
                        lane: if nested {
                            LaneKind::Supertrack
                        } else {
                            LaneKind::Main
                        },
                    };
                    let count = if nested { CHILDREN } else { 0 };
                    std::iter::once(a).chain((0..count).map(move |i| LaneAddress {
                        lane: LaneKind::Subtrack(i as u8),
                        ..a
                    }))
                })
        })
    }

    /// Copy one child, or all eight when both addresses name supertracks.
    /// Validate both ends before editing. Destination labels, mutes, kit,
    /// routing, timebase and shared locks stay put. TrackClip copies a parent.
    pub fn copy_subtracks(
        &mut self,
        from: LaneAddress,
        to: LaneAddress,
    ) -> Result<(), &'static str> {
        let src = self.lane(from).ok_or("missing source lane")?;
        let dst = self.lane(to).ok_or("missing destination lane")?;
        if from == to {
            return Err("source and destination are identical");
        }
        let source = src
            .parent
            .children()
            .ok_or("expected a Subtracks source")?
            .clone();
        let (first_src, first_dst, count) = match (from.lane, to.lane) {
            (LaneKind::Subtrack(i), LaneKind::Subtrack(j)) => (usize::from(i), usize::from(j), 1),
            (LaneKind::Supertrack, LaneKind::Supertrack) if dst.parent.children().is_some() => {
                (0, 0, CHILDREN)
            }
            _ => return Err("choose matching Subtracks copy scopes"),
        };
        let children = self
            .device_mut(to.device)
            .and_then(|d| d.pattern_mut(to.pattern.slot()))
            .and_then(|p| p.track_mut(to.parent))
            .and_then(|t| t.tonverk.as_deref_mut())
            .and_then(TonverkTrack::children_mut)
            .ok_or("expected a Subtracks destination")?;
        for offset in 0..count {
            let src = &source[first_src + offset];
            let dst = Arc::make_mut(&mut children[first_dst + offset]);
            dst.notes.clone_from(&src.notes);
            for n in &mut dst.notes {
                n.reissue_id();
            }
            dst.plocks.clone_from(&src.plocks);
            dst.lock_trigs.clone_from(&src.lock_trigs);
        }
        Ok(())
    }
}
