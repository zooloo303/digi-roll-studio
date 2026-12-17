//! Diff one parent sequence across all its lanes. Studio IDs and vector order
//! can change on import. Only the native source identifies a surviving event.
use super::{measured_velocity, ProjectPlan};
use crate::{lanes::TRIGGER_PITCHES, Note, TonverkMachine, Track};
use digi_protocol::tonverk_project::{encode_note, encode_tick, EventShape, SequenceInfo};
use std::collections::{BTreeMap, BTreeSet};

fn ticks(value: f64) -> Result<u32, String> {
    let n = (value * 120.).round();
    if !(1.0..=30720.).contains(&n) || (n / 120. - value).abs() > 1e-10 {
        return Err("Length must be an exact number of Tonverk ticks.".into());
    }
    Ok(n as u32)
}

fn position(n: &Note, length: u32) -> Result<(u32, u32), String> {
    let at = n.step + n.micro;
    let tick = (at * 120.).round();
    if n.step.fract() != 0.
        || n.step < 0.
        || n.step * 120. >= f64::from(length)
        || !(0.0..f64::from(length)).contains(&tick)
        || (tick / 120. - at).abs() > 1e-10
        || !(-0.5..=0.5).contains(&n.micro)
        || n.micro == -0.5
    {
        return Err("Use a step inside the loop and exact tick timing.".into());
    }
    Ok((n.step as u32, tick as u32))
}

impl ProjectPlan {
    pub(super) fn sequence(&mut self, base: &Track, track: &Track) -> Result<(), String> {
        let mut original = BTreeMap::new();
        for n in base.all_notes() {
            let src = n.source.as_ref().ok_or("Missing native source.")?;
            original.insert(src.event.event_id, n);
        }
        let mut edits = Vec::new();
        let mut added = Vec::new();
        for n in track.all_notes() {
            let Some(src) = &n.source else {
                added.push(n);
                continue;
            };
            let old = original
                .remove(&src.event.event_id)
                .ok_or("Duplicate or foreign native event.")?;
            if old.source != n.source {
                return Err("Modified native source.".into());
            }
            let mut normalized = n.clone();
            normalized.id = old.id;
            if *old != normalized {
                edits.push((old, Some(n)));
            }
        }
        if let Some(rows) = track.children() {
            if !track.notes.is_empty()
                || rows
                    .iter()
                    .zip(TRIGGER_PITCHES)
                    .any(|(row, p)| row.notes.iter().any(|n| n.pitch != p))
            {
                return Err("Use the trigger pitch of each drum row.".into());
            }
        }
        if edits.is_empty() && original.is_empty() && added.is_empty() {
            return Ok(());
        }
        let tv = base.tonverk.as_ref().ok_or("Missing native track.")?;
        if matches!(tv.machine, TonverkMachine::Unknown { .. }) {
            return Err("Unrecognized machine.".into());
        }
        let source = tv.source.as_ref().ok_or("Missing native sequence.")?;
        let id = source.sequence_id;
        let root = format!("/project/data/sequences/{id:05}/data");
        let key = |event: u32| format!("{root}/events/{event:010}");
        let structural = !original.is_empty()
            || !added.is_empty()
            || edits.iter().any(|(old, n)| {
                n.is_some_and(|n| {
                    n.step != old.step || n.micro != old.micro || n.pitch != old.pitch
                })
            });
        let mut graph = if structural {
            self.structural.insert(id);
            Some(Graph::new(self.source.checked_sequence(id)?, base)?)
        } else {
            None
        };
        for old in original.into_values() {
            if added
                .iter()
                .any(|n| n.step == old.step && n.pitch == old.pitch)
            {
                return Err("Ambiguous replacement of a note without its source.".into());
            }
            edits.push((old, None));
        }
        for (old, new) in edits {
            let src = old.source.as_ref().unwrap();
            let e = &src.event;
            if src.explicit_pitch != Some(old.pitch) || e.event_modifier_id.is_some() {
                return Err("Implicit pitch or event modifier on this note.".into());
            }
            let key = key(e.event_id);
            let Some(n) = new else {
                if e.group_modifier.is_some() || e.group != Some(old.step as u32) {
                    return Err("Cannot delete a modified or ambiguous group.".into());
                }
                graph
                    .as_mut()
                    .unwrap()
                    .remove(e.schedule_ticks, e.event_id, false)?;
                self.change(key, None)?;
                continue;
            };
            validate_trig(n)?;
            let moved = old.step != n.step || old.micro != n.micro;
            let (group, tick) = if moved {
                let (group, tick) = position(n, source.length_ticks)?;
                if e.group != Some(old.step as u32) {
                    return Err("Unresolved source group.".into());
                }
                (Some(group), tick)
            } else {
                (e.group, e.schedule_ticks)
            };
            // Capture 18 → 19 moves a note within the same PAN group. Do
            // not relocate the lock, change expression or detach its owner.
            if e.group_modifier.is_some()
                && !(moved
                    && group == e.group
                    && n.pitch == old.pitch
                    && n.len == old.len
                    && n.velocity == old.velocity)
            {
                return Err("Cannot edit a group modifier.".into());
            }
            if let Some(g) = &mut graph {
                if moved || old.pitch != n.pitch {
                    if moved {
                        g.remove(e.schedule_ticks, e.event_id, true)?;
                    }
                    g.place(
                        e.event_id,
                        group,
                        tick,
                        n.pitch,
                        moved,
                        e.group_modifier.is_some(),
                    )?;
                }
            }
            let velocity = if n.velocity == old.velocity {
                src.velocity_raw
            } else {
                Some(measured_velocity(
                    n.velocity,
                    &key,
                    &self.source.records()[&key],
                )?)
            };
            let duration = if n.len == old.len {
                src.duration_ticks
            } else {
                Some(ticks(n.len)?)
            };
            self.change(
                key,
                Some(encode_note(n.pitch, duration, velocity, group, tick)?),
            )?;
        }
        if let Some(mut g) = graph {
            for n in added {
                validate_trig(n)?;
                let (group, tick) = position(n, source.length_ticks)?;
                let event = g.allocate()?;
                g.place(event, Some(group), tick, n.pitch, true, false)?;
                let duration = ticks(n.len)?;
                let velocity = measured_velocity(n.velocity, "", &[])?;
                let bytes = encode_note(
                    n.pitch,
                    (source.default_duration_ticks != Some(duration)).then_some(duration),
                    (source.default_velocity_raw != Some(velocity)).then_some(velocity),
                    Some(group),
                    tick,
                )?;
                self.change(key(event), Some(bytes))?;
            }
            g.finish(self, &root)?;
        }
        Ok(())
    }
}

fn validate_trig(n: &Note) -> Result<(), String> {
    if n.prob.is_some() || n.fill.is_some() || n.cond.is_some() {
        return Err("Conditions and trigger changes are unsupported.".into());
    }
    Ok(())
}

/// Defer collision checks until all removals have been processed, allowing
/// swaps and simultaneous moves onto/off a shared tick.
struct Graph {
    ticks: BTreeMap<u32, Vec<u32>>,
    positions: BTreeMap<u32, (u32, u8)>,
    touched: BTreeSet<u32>,
    keep_empty: BTreeSet<u32>,
    protected: BTreeSet<u32>,
    next: Option<u32>,
}

impl Graph {
    fn new(seq: SequenceInfo, track: &Track) -> Result<Self, String> {
        let mut protected: BTreeSet<_> = seq.group_modifier_ids.into_iter().collect();
        let mut positions = BTreeMap::new();
        let mut last = seq.event_modifier_ids.into_iter().max();
        for event in seq.events {
            last = Some(last.map_or(event.id, |v| v.max(event.id)));
            let c = event.candidate.ok_or("Unresolved native event.")?;
            match c.shape {
                EventShape::NoteCandidate {
                    explicit_pitch: Some(p),
                    ..
                } => {
                    positions.insert(event.id, (c.schedule_ticks, p));
                }
                EventShape::LockOnlyCandidate => {
                    protected.insert(c.group_candidate.ok_or("Unknown lock group.")?);
                }
                _ => return Err("Resolve implicit pitches before moving notes.".into()),
            }
        }
        if positions.len() != track.all_notes().count() {
            return Err("Some source notes were not imported.".into());
        }
        let ticks = seq
            .ticks
            .into_iter()
            .map(|t| (t.position_ticks, t.event_ids.unwrap()))
            .collect();
        Ok(Self {
            ticks,
            positions,
            protected,
            touched: BTreeSet::new(),
            keep_empty: BTreeSet::new(),
            next: last.map_or(Some(0), |v| v.checked_add(1)),
        })
    }

    fn allocate(&mut self) -> Result<u32, String> {
        let id = self.next.ok_or("Event IDs exhausted.")?;
        self.next = id.checked_add(1);
        Ok(id)
    }

    fn remove(&mut self, tick: u32, id: u32, moving: bool) -> Result<(), String> {
        let ids = self.ticks.get_mut(&tick).ok_or("Missing original tick.")?;
        let index = ids
            .iter()
            .position(|&v| v == id)
            .ok_or("Missing tick reference.")?;
        ids.remove(index);
        self.positions.remove(&id);
        self.touched.insert(tick);
        if moving {
            self.keep_empty.insert(tick);
        }
        Ok(())
    }

    fn place(
        &mut self,
        id: u32,
        group: Option<u32>,
        tick: u32,
        pitch: u8,
        attach: bool,
        same_lock: bool,
    ) -> Result<(), String> {
        let group = group.ok_or("Unknown note group.")?;
        if !same_lock && self.protected.contains(&group) {
            return Err("Destination has a lock or group modifier.".into());
        }
        self.positions.insert(id, (tick, pitch));
        if attach {
            self.ticks.entry(tick).or_default().push(id);
            self.touched.insert(tick);
        }
        Ok(())
    }

    fn finish(self, plan: &mut ProjectPlan, root: &str) -> Result<(), String> {
        let mut occupied = BTreeSet::new();
        if self.positions.values().any(|&pos| !occupied.insert(pos)) {
            return Err("Two notes share the same pitch and tick.".into());
        }
        for tick in self.touched {
            let ids = &self.ticks[&tick];
            let value = if ids.is_empty() && !self.keep_empty.contains(&tick) {
                None
            } else {
                Some(encode_tick(ids)?)
            };
            plan.change(format!("{root}/ticks/{tick:010}"), value)?;
        }
        Ok(())
    }
}
