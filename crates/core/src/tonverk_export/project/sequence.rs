//! Diff one parent sequence across all its lanes. Studio IDs and vector order
//! can change on import. Copies can share the same native source.
use super::{measured_velocity, ProjectPlan, Target};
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

fn same_position(a: &Note, b: &Note) -> bool {
    a.step == b.step && a.micro == b.micro && a.pitch == b.pitch
}

// Copy into keeps the original note pitch in Studio. Playback takes the
// trigger from the destination row. Resolve it only on the planner's clone.
fn drum_pitches(track: &mut Track) -> Result<(), String> {
    let Some(rows) = track
        .tonverk
        .as_deref_mut()
        .and_then(|tv| tv.children_mut())
    else {
        return Ok(());
    };
    if !track.notes.is_empty() {
        return Err("Unexpected notes on a drum parent.".into());
    }
    for (row, pitch) in rows.iter_mut().zip(TRIGGER_PITCHES) {
        for n in &mut std::sync::Arc::make_mut(row).notes {
            if n.pitch != pitch {
                if n.source.as_ref().and_then(|s| s.explicit_pitch) != Some(n.pitch) {
                    return Err("Use the trigger pitch of each drum row.".into());
                }
                n.pitch = pitch;
            }
        }
    }
    Ok(())
}

#[derive(Default)]
struct NoteDiff<'a> {
    // Original with its edited note, or None for a deletion.
    edits: Vec<(&'a Note, Option<&'a Note>)>,
    // New note with its original for a copy, or None for a fresh note.
    added: Vec<(&'a Note, Option<&'a Note>)>,
}

impl<'a> NoteDiff<'a> {
    fn copy(&mut self, old: &'a Note, n: &'a Note) -> Result<(), String> {
        let src = old.source.as_ref().unwrap();
        if src.explicit_pitch != Some(old.pitch)
            || src.event.event_modifier_id.is_some()
            || src.event.group_modifier.is_some()
            || src.event.group != Some(old.step as u32)
        {
            return Err("Cannot copy a modified or ambiguous event.".into());
        }
        self.added.push((n, Some(old)));
        Ok(())
    }

    fn between(base: &'a Track, track: &'a Track) -> Result<Self, String> {
        let mut diff = Self::default();
        let mut original = BTreeMap::new();
        for n in base.all_notes() {
            let src = n.source.as_ref().ok_or("Missing native source.")?;
            original.insert(src.event.event_id, (n, Vec::new()));
        }
        for n in track.all_notes() {
            let Some(src) = &n.source else {
                if n.tonverk_copy {
                    return Err("Missing copy source.".into());
                }
                diff.added.push((n, None));
                continue;
            };
            let (old, claims) = original
                .get_mut(&src.event.event_id)
                .ok_or("Foreign native event.")?;
            if old.source != n.source {
                return Err("Modified or foreign native source.".into());
            }
            if n.tonverk_copy {
                diff.copy(old, n)?;
            } else {
                claims.push(n);
            }
        }

        for (id, (old, mut claims)) in original {
            if claims.is_empty() {
                if diff
                    .added
                    .iter()
                    .any(|(n, src)| src.is_none() && n.step == old.step && n.pitch == old.pitch)
                {
                    return Err("Ambiguous replacement of a note without its source.".into());
                }
                diff.edits.push((old, None));
                continue;
            }
            // Older sessions did not mark copies. Never pick the first
            // editor ID or vector entry when multiple notes claim one ID.
            let n = if claims.len() == 1 {
                claims[0]
            } else {
                let index = claims
                    .iter()
                    .position(|n| same_position(n, old))
                    .ok_or_else(|| format!("Cannot identify the original of copied event {id}."))?;
                let survivor = claims.swap_remove(index);
                for copy in claims {
                    diff.copy(old, copy)?;
                }
                survivor
            };
            let mut normalized = n.clone();
            normalized.id = old.id;
            if *old != normalized {
                diff.edits.push((old, Some(n)));
            }
        }
        Ok(diff)
    }
}

impl ProjectPlan {
    pub(super) fn sequence(
        &mut self,
        base: &Track,
        track: &mut Track,
        target: Target,
    ) -> Result<(), String> {
        drum_pitches(track)?;
        let NoteDiff { edits, mut added } = NoteDiff::between(base, track)?;
        if edits.is_empty() && added.is_empty() {
            return Ok(());
        }
        let tv = base.tonverk.as_ref().ok_or("Missing native track.")?;
        if matches!(tv.machine, TonverkMachine::Unknown { .. }) {
            return Err("Unrecognized machine.".into());
        }
        let source = tv.source.as_ref().ok_or("Missing native sequence.")?;
        let id = source.sequence_id;
        let root = format!("/project/data/sequences/{id:05}/data");
        if matches!(target, Target::SinglePlayerTrig) {
            let [(old, Some(new))] = edits.as_slice() else {
                return Err("Expected one held trig edit.".into());
            };
            if !added.is_empty() || !matches!(tv.machine, TonverkMachine::SinglePlayer) {
                return Err("Expected one existing Single Player trig.".into());
            }
            return self.held_trig(id, old, new);
        }
        let key = |event: u32| format!("{root}/events/{event:010}");
        let structural = !added.is_empty()
            || edits
                .iter()
                .any(|(old, n)| n.is_none_or(|n| !same_position(old, n)));
        let mut graph = if structural {
            self.structural.insert(id);
            Some(Graph::new(self.source.checked_sequence(id)?, base)?)
        } else {
            None
        };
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
            // Assign IDs consistently even if the editor reordered a chord.
            added.sort_by(|(a, _), (b, _)| {
                (a.step + a.micro)
                    .total_cmp(&(b.step + b.micro))
                    .then(a.pitch.cmp(&b.pitch))
            });
            for (n, copied) in added {
                validate_trig(n)?;
                let (group, tick) = position(n, source.length_ticks)?;
                let event = g.allocate()?;
                g.place(event, Some(group), tick, n.pitch, true, false)?;
                // A copy may carry a different encoding of the same displayed
                // velocity. Keep the exact override when expression is unchanged.
                let duration = if let Some(old) = copied.filter(|old| old.len == n.len) {
                    old.source.as_ref().unwrap().duration_ticks
                } else {
                    let d = ticks(n.len)?;
                    (source.default_duration_ticks != Some(d)).then_some(d)
                };
                let velocity = if let Some(old) = copied.filter(|old| old.velocity == n.velocity) {
                    old.source.as_ref().unwrap().velocity_raw
                } else {
                    let v = measured_velocity(n.velocity, "", &[])?;
                    (source.default_velocity_raw != Some(v)).then_some(v)
                };
                let bytes = encode_note(n.pitch, duration, velocity, Some(group), tick)?;
                self.change(key(event), Some(bytes))?;
            }
            g.finish(self, &root)?;
        }
        Ok(())
    }

    // Pitch 72 R1 → V63 → L8. Keep the underlying per-note bytes untouched.
    fn held_trig(&mut self, id: u32, old: &Note, new: &Note) -> Result<(), String> {
        let src = old.source.as_ref().unwrap();
        let seq = self.source.checked_sequence(id)?;
        let group = src.event.group.ok_or("Missing trig group.")?;
        if src.explicit_pitch != Some(old.pitch)
            || !crate::tonverk_import::isolated_trig(&seq, src)
            || old.step != f64::from(group)
            || old.micro != 0.
            || !same_position(old, new)
        {
            return Err("Expected an isolated on-grid trig with unchanged pitch.".into());
        }
        validate_trig(new)?;
        let key = format!("/project/data/sequences/{id:05}/data/group_modifiers/{group:05}");
        if src.velocity_raw != Some(129) || src.duration_ticks != Some(1200) || new.velocity != 63 {
            return Err("Unmeasured held trig edit.".into());
        }
        let mut payload = vec![0; 14];
        payload[0] = 2;
        payload.extend([1, 0, 0]);
        payload.extend(0x3efcfcff_u32.to_le_bytes());
        payload.push(0);
        match self.source.records().get(&key) {
            None if old.len == new.len => {}
            Some(before) if before == &payload && new.len == 8. => {
                // Replace the absent duration with Some(2.0 quarter notes).
                // Keep the already verified VEL 63 bytes on a length-only edit.
                payload.splice(5..6, [1, 0, 0, 0, 0, 0, 0x40]);
            }
            _ => return Err("Unmeasured held trig edit.".into()),
        }
        self.change(key, Some(payload))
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
