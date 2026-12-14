//! Model acceptance. Only the explicitly selected event facts below come from
//! the native fixture. The mixed desk and all editor operations are synthetic.
use digi_core::{
    device::{SYNTAKT, TONVERK},
    edit_ops::{duplicate_last_bar_up_to, ClipNote, PLockShift},
    lanes::{
        EventSource, GroupModifier, LockTrig, NoteSource, ObservedSpeed, SequenceSource,
        TRIGGER_PITCHES,
    },
    paste_track, Content, Device, DeviceId, History, LaneAddress,
    LaneKind::*,
    Note, PLockLane, PatternRef, Project, ProjectError, Session, TonverkMachine, TonverkTrack,
    Track, TrackClip, TrackScale, A4, DN2, DT2,
};
use digi_protocol::tonverk_project::{EventShape, Snapshot};
use std::sync::Arc;

const STEPS: [usize; 4] = [127, 128, 254, 255];

fn address(device: DeviceId, parent: usize, lane: digi_core::LaneKind) -> LaneAddress {
    LaneAddress {
        device,
        pattern: PatternRef::new(0, 0),
        parent,
        lane,
    }
}

fn parent(s: &mut Session, i: usize) -> &mut Track {
    s.devices[0].pattern_mut(0).unwrap().track_mut(i).unwrap()
}

fn locks(value: u16) -> PLockLane {
    let mut lane = PLockLane::new(None, Some(38), Some("TV".into()), false, vec![]).unwrap();
    for step in STEPS {
        lane.values[step] = Some(value);
    }
    lane
}

fn mixed() -> (Session, DeviceId) {
    let mut s = Session::default();
    let id = s.add_device(Device::new("Tonverk", &TONVERK, 2));
    for i in [0, 7, 3] {
        let t = parent(&mut s, i);
        t.length_steps = 256;
        let mut tv = if i == 3 {
            TonverkTrack::new(TonverkMachine::SinglePlayer)
        } else {
            TonverkTrack::subtracks(Some(i as u32))
        };
        tv.kit_id = Some(1);
        t.tonverk = Some(Box::new(tv));
        t.plocks.push(locks(i as u16));
        if i == 3 {
            t.scale = TrackScale::Half;
            for step in STEPS {
                t.notes.push(Note::new(step as f64, 67, 1.0, 90, 0.0));
            }
        } else {
            for child in 0..8 {
                let lane = s.lane_mut(address(id, i, Subtrack(child))).unwrap();
                lane.plocks.push(locks(20 + u16::from(child)));
                let notes = lane.notes.unwrap();
                for step in STEPS {
                    notes.push(Note::new(step as f64, 60, 2.0, child + 1 + i as u8, 0.0));
                }
                lane.lock_trigs.unwrap().push(LockTrig {
                    step: 254.0,
                    source: None,
                });
            }
        }
    }
    (s, id)
}

fn reopen(s: &Session) -> Session {
    let p = Project::new(s.clone());
    assert_eq!(p.format, 3);
    let json = p.to_json_pretty().unwrap();
    let back = Project::from_json(&json).unwrap();
    assert_eq!(back, p);
    assert_eq!(back.to_json_pretty().unwrap(), json);
    back.session
}

#[test]
fn clear_parent_is_one_edit_across_all_pages_and_keeps_the_kit_and_mix() {
    let (mut s, id) = mixed();
    let row = s.subtrack_mut(address(id, 7, Subtrack(3))).unwrap();
    row.name = "Clap".into();
    row.mute = true;
    row.solo = true;
    let t = parent(&mut s, 7);
    t.length_steps = 32; // All stored events are beyond this loop.
    t.out_port = Some("Drum bus".into());
    t.tonverk.as_mut().unwrap().lock_trigs.push(LockTrig {
        step: 12.0,
        source: None,
    });
    s.devices[0].patterns[1] = Arc::clone(&s.devices[0].patterns[0]);
    let before = s.clone();
    let mut h = History::default();
    h.begin(Content::of(&s));
    assert!(digi_core::edit_ops::clear_track(parent(&mut s, 7)));
    assert!(h.commit(&s));
    let cleared = reopen(&s);
    let t = parent(&mut s, 7);
    assert_eq!(t.note_count(), 0);
    assert!(t.plocks.is_empty());
    assert_eq!((t.length_steps, t.channel), (32, 7));
    assert_eq!(t.out_port.as_deref(), Some("Drum bus"));
    let tv = t.tonverk.as_ref().unwrap();
    assert_eq!(tv.kit_id, Some(1));
    assert!(tv.lock_trigs.is_empty());
    assert!(matches!(
        tv.machine,
        TonverkMachine::Subtracks {
            mapping: Some(7),
            ..
        }
    ));
    let rows = t.children().unwrap();
    assert!(rows.iter().all(|c| !c.has_sequence_data()));
    assert_eq!(rows[3].name, "Clap");
    assert!(rows[3].mute && rows[3].solo);
    assert!(!digi_core::edit_ops::clear_track(t));
    assert_eq!(s.devices[0].pattern(1), before.devices[0].pattern(1));
    for i in [0, 3] {
        assert_eq!(
            s.devices[0].pattern(0).unwrap().track(i),
            before.devices[0].pattern(0).unwrap().track(i)
        );
    }
    assert!(h.undo(&mut s));
    assert_eq!(s, before);
    assert!(h.redo(&mut s));
    assert_eq!(s, cleared);
}

#[test]
fn clear_one_row_preserves_siblings_and_shared_locks_and_handles_lock_only_rows() {
    let (mut s, id) = mixed();
    let a = address(id, 7, Subtrack(5));
    let row = s.subtrack_mut(a).unwrap();
    row.notes.clear();
    row.plocks.clear();
    let before = s.clone();
    let row = s.subtrack_mut(a).unwrap();
    assert!(row.clear_sequence());
    assert!(row.lock_trigs.is_empty());
    assert!(!row.clear_sequence());
    let old = before.lane(a).unwrap().parent;
    let new = s.lane(a).unwrap().parent;
    assert_eq!(old.plocks, new.plocks);
    for i in [0, 1, 2, 3, 4, 6, 7] {
        assert!(Arc::ptr_eq(
            &old.children().unwrap()[i],
            &new.children().unwrap()[i]
        ));
    }
}

#[test]
fn mixed_parents_are_scoped_by_slot_device_and_child_not_pitch() {
    let (s, id) = mixed();
    let mut s = reopen(&s);
    let a = address(id, 7, Subtrack(7));
    assert_eq!(s.lane_addresses(id, a.pattern).count(), 24); // 6 main, 2×(8 children + shared)
    assert_eq!(s.devices[0].pattern(0).unwrap().num_tracks(), 16);
    assert_eq!(s.lane(a).unwrap().trigger_pitch, Some(72));
    assert_eq!(s.lane(a).unwrap().notes.unwrap()[3].pitch, 60);
    assert!(s.lane(address(id, 7, Supertrack)).unwrap().notes.is_none());
    for invalid in [
        address(id, 7, Main),
        address(id, 7, Subtrack(8)),
        address(id, 3, Supertrack),
        address(id, 3, Subtrack(0)),
        address(id, 8, Main),
        LaneAddress {
            pattern: PatternRef::new(0, 1),
            ..a
        },
        LaneAddress {
            pattern: PatternRef::new(0, 16),
            ..a
        },
    ] {
        assert!(s.lane_mut(invalid).is_none());
    }
    let other = s.add_device(Device::new("second", &TONVERK, 1));
    assert!(s.lane(LaneAddress { device: other, ..a }).is_none());
    s.scenes[0].slots.insert(id, PatternRef::new(0, 1));
    let snapshot = s.clone();
    s.lane_mut(a).unwrap().notes.unwrap()[3].pitch = 43;
    assert_eq!(s.lane(a).unwrap().trigger_pitch, Some(72));
    assert_eq!(snapshot.lane(a).unwrap().notes.unwrap()[3].pitch, 60);
    assert!(s.current_pattern(id).unwrap().is_blank());
    let before = snapshot.lane(a).unwrap().parent.children().unwrap();
    let after = s.lane(a).unwrap().parent.children().unwrap();
    assert!(Arc::ptr_eq(&before[6], &after[6]));
    assert!(!Arc::ptr_eq(&before[7], &after[7]));
}

#[test]
fn single_child_all_children_and_parent_copy_are_individually_undoable() {
    let (mut s, id) = mixed();
    let original = s.clone();
    let mut h = History::default();
    for (src, dst) in [(Subtrack(0), Subtrack(7)), (Supertrack, Supertrack)] {
        h.begin(Content::of(&s));
        s.copy_subtracks(address(id, 0, src), address(id, 7, dst))
            .unwrap();
        assert!(h.commit(&s));
        let copied = reopen(&s);
        let target = copied.lane(address(id, 7, Subtrack(7))).unwrap();
        let child = if src == Supertrack { 7 } else { 0 };
        let source = s.lane(address(id, 0, Subtrack(child))).unwrap();
        assert_eq!(target.notes.unwrap()[3].velocity, child + 1);
        assert_ne!(source.notes.unwrap()[3].id, target.notes.unwrap()[3].id);
        assert_eq!(target.trigger_pitch, Some(72));
        assert_eq!(target.plocks, source.plocks);
        assert_eq!(target.parent.plocks[0].values[255], Some(7));
        assert_eq!(target.parent.channel, 7);
        assert_eq!(
            s.lane(address(id, 7, Subtrack(1))).unwrap().notes.unwrap()[0].velocity,
            if src == Supertrack { 2 } else { 9 }
        );
        assert!(h.undo(&mut s));
        assert_eq!(s, original);
        assert!(h.redo(&mut s));
        assert_eq!(s, copied);
        assert!(h.undo(&mut s));
    }
    for i in [0, 3] {
        let clip = TrackClip::copy_from(parent(&mut s, i), "TV");
        h.begin(Content::of(&s));
        let report = paste_track(&clip, parent(&mut s, 1), "TV", 256);
        assert_eq!(report.notes_pasted, if i == 0 { 32 } else { 4 });
        assert!(report.warnings.is_empty());
        assert!(h.commit(&s));
        let mut back = reopen(&s);
        let dest = parent(&mut back, 1);
        assert_eq!(dest.channel, 1);
        assert_eq!(dest.plocks[0].values[255], Some(i as u16));
        if i == 0 {
            assert!(matches!(
                dest.tonverk.as_ref().unwrap().machine,
                TonverkMachine::Subtracks {
                    mapping: Some(0),
                    ..
                }
            ));
            assert_ne!(
                dest.children().unwrap()[0].notes[0].id,
                parent(&mut s, i).children().unwrap()[0].notes[0].id
            );
        }
        assert!(h.undo(&mut s));
        assert_eq!(s, original);
    }
}

#[test]
fn captured_shared_tick_keeps_distinct_source_ids_and_overrides() {
    let inv = Snapshot::from_json(include_str!(
        "../../../protocol/tests/fixtures/tonverk-os151-controlled/31-child-velocity.json"
    ))
    .unwrap()
    .inspect();
    let seq = &inv.sequences[0];
    let (mut s, id) = mixed();
    for (child, event, display) in [(0, 8, 1), (3, 17, 127)] {
        let e = seq.events.iter().find(|e| e.id == event).unwrap();
        let c = e.candidate.as_ref().unwrap();
        let EventShape::NoteCandidate {
            explicit_pitch,
            velocity_raw,
            duration_ticks,
        } = c.shape
        else {
            panic!()
        };
        let note = &mut s
            .lane_mut(address(id, 7, Subtrack(child)))
            .unwrap()
            .notes
            .unwrap()[1];
        note.pitch = explicit_pitch.unwrap();
        note.velocity = display;
        note.source = Some(Arc::new(NoteSource {
            event: EventSource {
                snapshot_id: None,
                sequence_id: seq.id,
                event_id: e.id,
                schedule_ticks: c.schedule_ticks,
                group: c.group_candidate,
                event_modifier_id: None,
                group_modifier: None,
            },
            explicit_pitch,
            velocity_raw,
            duration_ticks,
            modifier_pitch_candidate: e.modifier_pitch_candidate,
        }));
    }
    parent(&mut s, 7).length_steps = 128;
    s.copy_subtracks(address(id, 7, Supertrack), address(id, 0, Supertrack))
        .unwrap();
    let back = reopen(&s);
    for (child, event, raw) in [(0, 8, 2), (3, 17, 255)] {
        let n = &back
            .lane(address(id, 0, Subtrack(child)))
            .unwrap()
            .notes
            .unwrap()[1];
        let src = n.source.as_ref().unwrap();
        assert_eq!(src.event.event_id, event);
        assert_eq!(src.event.schedule_ticks, 15360);
        assert_eq!(src.event.group, Some(128));
        assert_eq!(src.velocity_raw, Some(raw));
        assert_eq!(src.explicit_pitch, Some(TRIGGER_PITCHES[child as usize]));
        assert_eq!(n.step, 128.0);
    }
}

#[test]
fn note_provenance_and_lock_only_trigs_survive_out_of_loop_paste_and_edits() {
    let (mut s, id) = mixed();
    let track = parent(&mut s, 3);
    track.length_steps = 128;
    let tv = track.tonverk.as_mut().unwrap();
    tv.source = Some(SequenceSource {
        snapshot_id: None,
        sequence_id: 39,
        length_ticks: 30720,
        default_note: Some(62),
        default_duration_ticks: Some(480),
        default_velocity_raw: Some(201),
        speed: Some(ObservedSpeed::Half),
    });
    let event = EventSource {
        snapshot_id: None,
        sequence_id: 39,
        event_id: 20,
        schedule_ticks: 245,
        group: Some(2),
        event_modifier_id: Some(20),
        group_modifier: Some(GroupModifier {
            id: 2,
            pan_raw: Some(f32::from_bits(0x3f418306)),
            duration_raw: Some(2.5),
            velocity_raw: Some(0.5),
        }),
    };
    tv.lock_trigs.push(LockTrig {
        step: 255.0,
        source: Some(Arc::new(EventSource {
            snapshot_id: None,
            event_id: 21,
            group: Some(3),
            schedule_ticks: 360,
            group_modifier: None,
            event_modifier_id: None,
            sequence_id: 39,
        })),
    });
    let n = &mut track.notes[1];
    n.source = Some(Arc::new(NoteSource {
        event,
        explicit_pitch: None,
        modifier_pitch_candidate: Some(67),
        velocity_raw: None,
        duration_ticks: None,
    }));
    let copy = ClipNote::from(&*n).into_note();
    assert_ne!(n.id, copy.id);
    assert_eq!(n.source, copy.source);
    for _ in 0..5 {
        track.notes.push(Note::new(127.0, 62, 1.0, 90, 0.0));
    }
    let clip = TrackClip::copy_from(track, "TV");
    let report = paste_track(&clip, parent(&mut s, 4), "TV", 256);
    assert_eq!(report.notes_pasted, 9);
    let back = reopen(&s);
    let lane = back.lane(address(id, 4, Main)).unwrap();
    assert_eq!(lane.lock_trigs[0].step, 255.0);
    assert_eq!(lane.out_of_loop().count(), 3);
    assert_eq!(lane.notes.unwrap()[1].source, copy.source);
    assert_eq!(lane.parent.scale, TrackScale::Half);
}

#[test]
fn migration_preserves_flat_tracks_drafts_and_device_limits() {
    for has_kit in [false, true] {
        let mut s = Session::default();
        let id = s.add_device(Device::new("T", &TONVERK, 1));
        if has_kit {
            s.tonverk_kit = Some(Arc::new(Default::default()));
        }
        let t = parent(&mut s, 0);
        t.notes.push(Note::new(1.0, 60, 2.0, 80, 0.0));
        let mut project = Project::new(s.clone());
        assert_eq!(project.format, if has_kit { 2 } else { 1 });
        let mut back = Project::from_json(&project.to_json().unwrap()).unwrap();
        assert_eq!(back.session, s);
        assert!(back.session.lane(address(id, 0, Subtrack(0))).is_none());
        let mut old = locks(31);
        old.values.truncate(128);
        parent(&mut back.session, 0).plocks.push(old);
        let migrated = Project::from_json(&back.to_json().unwrap()).unwrap();
        let values = &migrated.session.lane(address(id, 0, Main)).unwrap().plocks[0].values;
        assert_eq!(values.len(), 256);
        assert_eq!(values[127], Some(31));
        assert!(values[128..].iter().all(Option::is_none));
        assert_eq!(migrated.session.tonverk_kit, s.tonverk_kit);
        parent(&mut project.session, 0).length_steps = 256;
        let json = project.to_json().unwrap();
        assert_eq!(Project::from_json(&json).unwrap().format, 3);
        assert!(matches!(
            Project::from_json(&json.replace("\"format\":3", "\"format\":2")),
            Err(ProjectError::InvalidFormat { .. })
        ));
    }
    for (model, limit) in [(&A4, 64), (&SYNTAKT, 64), (&DT2, 128), (&DN2, 128)] {
        assert_eq!(model.max_steps, limit);
        let mut s = Session::default();
        s.add_device(Device::new("legacy", model, 1));
        parent(&mut s, 0).length_steps = 256;
        assert!(Project::new(s.clone()).to_json().is_err());
        parent(&mut s, 0).length_steps = limit;
        parent(&mut s, 0).tonverk = Some(Box::new(TonverkTrack::subtracks(None)));
        assert!(s.validate().is_err());
    }
}

#[test]
fn malformed_shapes_and_oversized_lanes_are_refused_without_truncation() {
    for (kind, size) in [("TV", 257), ("DT2", 129)] {
        assert!(
            PLockLane::new(None, Some(1), Some(kind.into()), false, vec![Some(1); size]).is_err()
        );
    }
    let (s, id) = mixed();
    let mut bad = serde_json::to_value(Project::new(s.clone())).unwrap();
    bad["session"]["devices"][0]["patterns"][0]["tracks"][0]["tonverk"]["machine"]["children"]
        .as_array_mut()
        .unwrap()
        .pop();
    assert!(Project::from_json(&bad.to_string()).is_err());
    let mut invalid = s.clone();
    parent(&mut invalid, 8).tonverk = Some(Box::new(TonverkTrack::subtracks(None)));
    assert!(invalid.validate().is_err());
    let mut invalid = s.clone();
    invalid
        .lane_mut(address(id, 0, Subtrack(3)))
        .unwrap()
        .plocks[0]
        .values
        .push(Some(12));
    assert!(invalid.validate().is_err());
    let mut invalid = s.clone();
    parent(&mut invalid, 0)
        .notes
        .push(Note::new(0.0, 60, 1.0, 100, 0.0));
    assert!(invalid.validate().is_err());
    let mut dest = Track::new(0, DT2.default_track_kind);
    let before = dest.clone();
    let clip = TrackClip::copy_from(s.lane(address(id, 0, Supertrack)).unwrap().parent, "TV");
    assert!(!paste_track(&clip, &mut dest, "DT2", 128)
        .warnings
        .is_empty());
    assert_eq!(dest, before);
}

#[test]
fn only_compatible_copy_scopes_can_change_a_parent() {
    let (mut s, id) = mixed();
    let original = s.clone();
    let from = address(id, 0, Subtrack(1));
    for target in [
        address(id, 7, Supertrack),
        address(id, 7, Subtrack(8)),
        address(id, 3, Main),
        from,
    ] {
        assert!(s.copy_subtracks(from, target).is_err());
        assert_eq!(s, original);
    }
    let clip = TrackClip::copy_from(parent(&mut s, 3), "TV");
    assert!(paste_track(&clip, parent(&mut s, 0), "TV", 256).refused);
    assert_eq!(s, original);
}

#[test]
fn late_flat_notes_and_non_drum_machine_settings_also_gate_the_format() {
    let mut s = Session::default();
    s.add_device(Device::new("TV", &TONVERK, 1));
    parent(&mut s, 0)
        .notes
        .push(Note::new(128.0, 64, 1.0, 90, 0.0));
    let json = Project::new(s.clone()).to_json().unwrap();
    let legacy = json.replacen(r#""format":3"#, r#""format":1"#, 1);
    assert_ne!(json, legacy);
    let migrated = Project::from_json(&legacy).unwrap();
    assert_eq!(migrated.session, s);
    assert_eq!(migrated.format, 3);
    parent(&mut s, 0).notes.clear();
    for machine in [
        TonverkMachine::MultiPlayer { mapping: Some(5) },
        TonverkMachine::Unknown { selector: Some(42) },
    ] {
        parent(&mut s, 0).tonverk = Some(Box::new(TonverkTrack::new(machine)));
        assert!(!s.devices[0].pattern(0).unwrap().is_blank());
        reopen(&s);
    }
}

#[test]
fn late_lock_moves_and_duplicate_bar_use_actual_capacity() {
    let (mut s, id) = mixed();
    let lane = s.lane_mut(address(id, 7, Subtrack(1))).unwrap();
    let notes = lane.notes.unwrap();
    lane.plocks[0].values[255] = None;
    let shift = PLockShift::capture_lanes(notes, lane.plocks, &[notes[2].id]);
    assert!(shift.apply_lanes(lane.plocks, 1.0));
    assert_eq!(lane.plocks[0].values[254], None);
    assert_eq!(lane.plocks[0].values[255], Some(21));
    let t = parent(&mut s, 3);
    t.length_steps = 240;
    t.notes = vec![Note::new(239.0, 70, 1.0, 90, 0.0)];
    t.plocks[0].values[239] = Some(72);
    t.plocks[0].values[255] = None;
    assert_eq!(duplicate_last_bar_up_to(t, 256), Some((15, 16)));
    assert_eq!(t.notes[1].step, 255.0);
    assert_eq!(t.plocks[0].values[255], Some(72));
    assert_eq!(duplicate_last_bar_up_to(t, 256), None);
}

#[test]
fn drum_bar_duplicates_all_lanes_and_shared_locks_in_one_edit() {
    let (mut s, id) = mixed();
    let shared = address(id, 7, Supertrack);
    let t = parent(&mut s, 7);
    t.length_steps = 240;
    t.scale = TrackScale::Half;
    t.plocks[0].values[240..].fill(None);
    t.plocks[0].values[239] = Some(17);
    t.tonverk.as_mut().unwrap().lock_trigs.push(LockTrig {
        step: 236.25,
        source: None,
    });
    for i in 0..8 {
        let c = s.subtrack_mut(address(id, 7, Subtrack(i))).unwrap();
        c.notes[2].step = 238.0;
        c.notes[3].step = 239.0;
        c.notes[3].micro = -5.0 / 120.0;
        c.mute = i == 2;
        c.lock_trigs[0].step = 237.0;
        c.plocks[0].values[240..].fill(None);
        c.plocks[0].values[239] = Some(31 + u16::from(i));
    }
    let original = s.clone();
    let mut history = History::default();
    history.begin(Content::of(&s));
    assert_eq!(
        duplicate_last_bar_up_to(parent(&mut s, 7), 256),
        Some((15, 16))
    );
    assert!(history.commit(&s));
    let copy = reopen(&s);
    let lane = copy.lane(shared).unwrap();
    assert_eq!(lane.parent.length_steps, 256);
    assert_eq!(lane.parent.scale, TrackScale::Half);
    assert_eq!(lane.plocks[0].values[255], Some(17));
    assert_eq!(lane.lock_trigs[1].step, 252.25);
    assert_eq!(lane.parent.note_count(), 48);
    for i in 0..8 {
        let c = copy
            .lane(address(id, 7, Subtrack(i)))
            .unwrap()
            .child
            .unwrap();
        assert_eq!(c.mute, i == 2);
        assert_eq!(c.plocks[0].values[255], Some(31 + u16::from(i)));
        assert_eq!(c.lock_trigs[1].step, 253.0);
        assert_eq!((c.notes[4].step, c.notes[5].step), (254.0, 255.0));
        assert_eq!(c.notes[5].len, 1.0);
        assert_eq!(c.notes[5].micro, -5.0 / 120.0);
        assert_ne!(c.notes[5].id, c.notes[3].id);
    }
    for i in [0, 3] {
        assert_eq!(
            copy.devices[0].pattern(0).unwrap().track(i),
            original.devices[0].pattern(0).unwrap().track(i)
        );
    }
    assert!(history.undo(&mut s));
    assert_eq!(s, original);
    assert!(history.redo(&mut s));
    assert_eq!(s, copy);
    assert_eq!(duplicate_last_bar_up_to(parent(&mut s, 7), 256), None);
}

#[test]
fn hidden_drum_events_block_the_entire_extension_before_any_lane_changes() {
    for kind in 0..4 {
        let mut s = Session::default();
        let id = s.add_device(Device::new("TV", &TONVERK, 1));
        let t = parent(&mut s, 0);
        t.length_steps = 128;
        t.tonverk = Some(Box::new(TonverkTrack::subtracks(None)));
        let c = s.subtrack_mut(address(id, 0, Subtrack(7))).unwrap();
        c.notes.push(Note::new(112.0, 72, 1.0, 70, 0.0));
        let lock = LockTrig {
            step: 128.0,
            source: None,
        };
        match kind {
            0 => c.notes.push(Note::new(128.0, 72, 1.0, 80, 0.0)),
            1 => c.lock_trigs.push(lock),
            2 => c.plocks.push(locks(21)),
            _ => parent(&mut s, 0)
                .tonverk
                .as_mut()
                .unwrap()
                .lock_trigs
                .push(lock),
        }
        let before = s.clone();
        assert_eq!(duplicate_last_bar_up_to(parent(&mut s, 0), 256), None);
        assert_eq!(s, before);
    }
}

#[test]
fn format_three_preserves_every_fractional_tick_within_a_step() {
    let (mut s, id) = mixed();
    let c = s.subtrack_mut(address(id, 7, Subtrack(7))).unwrap();
    for tick in -59..=59 {
        c.notes.push(Note::new(
            (tick + 128) as f64,
            72,
            1.0,
            100,
            f64::from(tick) / 120.0,
        ));
    }
    let project = Project::new(s);
    let restored = Project::from_json(&project.to_json().unwrap()).unwrap();
    let a = address(id, 7, Subtrack(7));
    for (n, old) in restored
        .session
        .lane(a)
        .unwrap()
        .notes
        .unwrap()
        .iter()
        .zip(project.session.lane(a).unwrap().notes.unwrap())
    {
        assert_eq!(n.micro, old.micro, "step {}", n.step);
    }
}

#[test]
fn old_flat_sessions_repair_ambiguous_note_ids_without_changing_the_other_boxes() {
    for format in [1, 2] {
        let mut session = Session::default();
        let tv = session.add_device(Device::new("TV", &TONVERK, 1));
        let t = parent(&mut session, 0);
        let first = Note::new(0.0, 60, 1.0, 80, -28.0 / 120.0);
        t.notes.push(first.clone());
        t.notes.push(Note {
            step: 127.0,
            pitch: 72,
            ..first.clone()
        });
        for model in [&A4, &SYNTAKT, &DT2, &DN2] {
            let mut d = Device::new(model.key, model, 1);
            let t = d.pattern_mut(0).unwrap().track_mut(0).unwrap();
            // Historical 128-step studio storage even on 64-step hardware.
            t.length_steps = 128;
            t.notes.push(Note::new(127.0, 62, 1.0, 70, 0.0));
            let mut lane =
                PLockLane::new(None, Some(38), Some(model.key.into()), false, vec![]).unwrap();
            lane.values[127] = Some(23);
            t.plocks.push(lane);
            session.add_device(d);
        }
        if format == 2 {
            session.tonverk_kit = Some(Arc::new(Default::default()));
        }
        let json = Project::new(session.clone()).to_json().unwrap();
        let mut migrated = Project::from_json(&json).unwrap();
        assert_eq!(migrated.format, format);
        let lane = migrated.session.lane(address(tv, 0, Main)).unwrap();
        let notes = lane.notes.unwrap();
        assert_eq!(notes[0], first);
        assert_ne!(notes[1].id, first.id);
        assert_eq!(
            notes[1],
            Note {
                id: notes[1].id,
                step: 127.0,
                pitch: 72,
                ..first
            }
        );
        assert!(lane.parent.tonverk.is_none());
        parent(&mut migrated.session, 1).tonverk = Some(Box::new(TonverkTrack::subtracks(Some(0))));
        let back = reopen(&migrated.session);
        assert_eq!(back.devices[1..], session.devices[1..]);
        assert_eq!(back.tonverk_kit, session.tonverk_kit);
    }
}
