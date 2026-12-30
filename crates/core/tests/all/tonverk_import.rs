//! The structural subsets omit mapping bodies and, in some cases, entire
//! presets. Keep those omissions visible. Mutations below are synthetic.
use digi_core::{
    device::{SYNTAKT, TONVERK},
    lanes::TRIGGER_PITCHES,
    tonverk_import::{free_slots, Preview},
    tonverk_kit::KitDraft,
    Device, LaneAddress, LaneKind, PatternRef, Project, Session, TonverkMachine, TrackScale, A4,
};
use digi_protocol::tonverk_project::{RawRecord, Snapshot};
use std::{collections::BTreeMap, sync::Arc};

const ORIGINAL: &str =
    include_str!("../../../protocol/tests/fixtures/tonverk-os151-project-v19-structure.json");
const LAST: &str = include_str!(
    "../../../protocol/tests/fixtures/tonverk-os151-controlled/31-child-velocity.json"
);
const BASELINE: &str =
    include_str!("../../../protocol/tests/fixtures/tonverk-os151-p2/32-baseline.json");
const LEN64: &str = include_str!("../../../protocol/tests/fixtures/tonverk-os151-p2/40-len64.json");

fn preview(text: &str) -> Preview {
    Preview::new("Capture", Arc::new(Snapshot::from_json(text).unwrap())).unwrap()
}

fn modified(text: &str, edits: impl FnOnce(&mut Vec<RawRecord>)) -> Preview {
    let mut rows = serde_json::from_str(text).unwrap();
    edits(&mut rows);
    Preview::new("Synthetic", Arc::new(Snapshot::from_records(rows).unwrap())).unwrap()
}

#[test]
fn every_structural_subset_is_accounted_for_including_empty_tracks() {
    let mut count = 0;
    for entry in std::fs::read_dir("../protocol/tests/fixtures/tonverk-os151-controlled").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) != Some("json")
            || path.ends_with("provenance.json")
        {
            continue;
        }
        let json = std::fs::read_to_string(&path).unwrap();
        let p = preview(&json);
        let events = json.matches("/data/events/").count();
        assert_eq!(p.coverage.total(), events, "{}", path.display());
        assert_eq!(p.coverage.retained_only, 0);
        assert!(p.patterns().values().all(|r| r.eligible));
        count += 1;
    }
    assert_eq!(count, 32);
}

#[test]
fn absent_or_invalid_swing_keeps_the_pattern_straight() {
    assert_eq!(preview(LAST).patterns()[&1].pattern.swing, 50);
    for hex in ["31", "51", "3c00", ""] {
        let p = modified(LAST, |rows| {
            rows.push(RawRecord {
                key: "/project/data/patterns/00001/data/metadata/data/swing".into(),
                value_hex: hex.into(),
            });
        });
        assert_eq!(p.patterns()[&1].pattern.swing, 50);
        assert!(p.diagnostics.iter().any(|d| d.contains("/data/swing")));
    }
}

#[test]
fn sparse_later_slots_use_the_matching_kit_and_keep_the_sequence_reference() {
    // Relocate the pattern and kit independently of the fixture's T8 sequence.
    // A missing kit must never borrow another slot's Subtracks selector.
    for (slot, kit, linked) in [
        (4, 4, true),
        (127, 127, true),
        (4, 1, false),
        (128, 128, false),
    ] {
        let p = modified(LAST, |rows| {
            for row in rows {
                row.key = row
                    .key
                    .replace("/patterns/00001/", &format!("/patterns/{slot:05}/"))
                    .replace("/kits/00001/", &format!("/kits/{kit:05}/"));
            }
        });
        let row = &p.patterns()[&slot];
        let track = row.pattern.track(7).unwrap();
        let tv = track.tonverk.as_ref().unwrap();
        assert_eq!(tv.source.as_ref().unwrap().sequence_id, 23);
        assert_eq!(tv.kit_id, linked.then_some(kit), "slot {slot}");
        if linked {
            assert!(matches!(
                tv.machine,
                TonverkMachine::Subtracks {
                    mapping: Some(0),
                    ..
                }
            ));
            assert!(track.notes.is_empty());
            assert_eq!(row.coverage.children, 22);
            assert!(track
                .children()
                .unwrap()
                .iter()
                .all(|c| !c.notes.is_empty()));
        } else {
            assert!(track.mute);
            assert!(track.children().is_none());
        }
    }
}

#[test]
fn late_steps_independent_overrides_and_mapping_zero_belong_to_the_right_parent() {
    let p = preview(LAST);
    let row = &p.patterns()[&1];
    assert_eq!(row.coverage.children, 22);
    assert_eq!(row.coverage.pitched, 0);
    assert!(p
        .diagnostics
        .iter()
        .any(|d| d.contains("mapping id is absent")));
    let track = row.pattern.track(7).unwrap();
    assert_eq!(track.length_steps, 256);
    assert_eq!(
        row.pattern.tonverk_origin.as_ref().unwrap().length_ticks,
        Some(3840)
    );
    let tv = track.tonverk.as_ref().unwrap();
    assert_eq!(tv.kit_id, Some(1));
    assert!(matches!(
        tv.machine,
        TonverkMachine::Subtracks {
            mapping: Some(0),
            ..
        }
    ));
    assert_eq!(tv.source.as_ref().unwrap().sequence_id, 23);
    let children = tv.children().unwrap();
    for (i, c) in children.iter().enumerate() {
        assert!(!c.notes.is_empty());
        assert!(c.notes.iter().all(|n| n.pitch == TRIGGER_PITCHES[i]));
    }
    for (child, step, id, raw, velocity) in [
        (0, 129, 8, 2, 1),
        (3, 129, 17, 255, 127),
        (6, 7, 20, 127, 63),
        (0, 1, 0, 129, 64),
    ] {
        let n = children[child]
            .notes
            .iter()
            .find(|n| n.step == f64::from(step - 1))
            .unwrap();
        let src = n.source.as_ref().unwrap();
        assert_eq!(src.event.event_id, id);
        assert_eq!(src.event.group, Some(step - 1));
        assert_eq!(src.velocity_raw, Some(raw));
        assert_eq!(n.velocity, velocity);
        assert_eq!(n.len, if id == 0 { 10.0 } else { 4.0 });
        assert_eq!(src.duration_ticks, (id == 0).then_some(1200));
    }
    for (child, step) in [(2, 128), (4, 255), (5, 256)] {
        assert_eq!(children[child].notes[0].step, f64::from(step - 1));
    }
}

#[test]
fn pitch_trial_keeps_raw_expression_and_flags_the_held_trig_discrepancy() {
    let p = preview(include_str!(
        "../../../protocol/tests/fixtures/tonverk-os151-controlled/13-pitch.json"
    ));
    let drums = &p.patterns()[&1];
    let single = &p.patterns()[&2];
    let drum = &drums.pattern.track(7).unwrap().children().unwrap()[0].notes[0];
    let pitched = &single.pattern.track(7).unwrap().notes[0];
    assert_eq!((drum.pitch, pitched.pitch), (60, 72));
    for n in [drum, pitched] {
        let src = n.source.as_ref().unwrap();
        assert_eq!(
            (src.velocity_raw, src.duration_ticks),
            (Some(129), Some(1200))
        );
        assert!(src.event.group_modifier.is_none());
    }
    let notice = |s: &String| s.starts_with("T8 ") && s.contains("held TRIG");
    assert!(single.diagnostics.iter().any(notice));
    assert!(!drums.diagnostics.iter().any(notice));
}

#[test]
fn pitched_machines_keep_group_parameters_and_stored_micro_separate() {
    for (file, machine, speed, velocity, len) in [
        (
            "19-microtiming",
            TonverkMachine::SinglePlayer,
            TrackScale::One,
            0,
            0.0,
        ),
        (
            "23-length128",
            TonverkMachine::SinglePlayer,
            TrackScale::Half,
            64,
            128.0,
        ),
        (
            "25-length10",
            TonverkMachine::SinglePlayer,
            TrackScale::Half,
            63,
            10.0,
        ),
        (
            "27-multi-player",
            TonverkMachine::MultiPlayer { mapping: Some(3) },
            TrackScale::Half,
            63,
            10.0,
        ),
        (
            "28-multi-change",
            TonverkMachine::MultiPlayer { mapping: Some(5) },
            TrackScale::Half,
            63,
            10.0,
        ),
    ] {
        let p = preview(
            &std::fs::read_to_string(format!(
                "../protocol/tests/fixtures/tonverk-os151-controlled/{file}.json"
            ))
            .unwrap(),
        );
        let t = p.patterns()[&2].pattern.track(7).unwrap();
        let tv = t.tonverk.as_ref().unwrap();
        assert_eq!(tv.machine, machine);
        assert_eq!(tv.kit_id, Some(2));
        assert_eq!(t.scale, speed);
        let n = &t.notes[20];
        assert_eq!((n.step, n.micro, n.pitch), (2.0, 5.0 / 120.0, 60));
        let src = &n.source.as_ref().unwrap().event;
        assert_eq!((src.schedule_ticks, src.group), (245, Some(2)));
        let pan = src.group_modifier.as_ref().unwrap().pan_raw.unwrap();
        assert_eq!(pan.to_bits(), 0x3f418306);
        assert_eq!(tv.lock_trigs.len(), 1);
        let lock = tv.lock_trigs[0].source.as_ref().unwrap();
        assert_eq!((lock.event_id, lock.group), (21, Some(3)));
        assert_eq!(lock.group_modifier.as_ref().unwrap().pan_raw, Some(pan));
        if velocity != 0 {
            let n = &t.notes[21];
            let src = n.source.as_ref().unwrap();
            assert_eq!((n.velocity, n.len), (velocity, len));
            assert_eq!((src.duration_ticks, src.velocity_raw), (None, None));
            assert_eq!(
                src.event.group_modifier.as_ref().unwrap().duration_raw,
                Some(len as f32 / 4.0)
            );
        }
    }
    let p = preview(include_str!(
        "../../../protocol/tests/fixtures/tonverk-os151-controlled/16-lock.json"
    ));
    let lock = &p.patterns()[&2]
        .pattern
        .track(7)
        .unwrap()
        .tonverk
        .as_ref()
        .unwrap()
        .lock_trigs[0];
    assert!(lock.source.as_ref().unwrap().group_modifier.is_none());
}

#[test]
fn unknown_machine_retains_boundary_and_does_not_turn_modifiers_into_notes() {
    let p = preview(ORIGINAL);
    assert_eq!(p.coverage.total(), 51);
    assert_eq!(p.coverage.retained_only, 3); // Chirp selector omitted in this subset.
    assert_eq!(p.coverage.locks, 2);
    let mut s = Session::default();
    let id = s.add_device(Device::new("TV", &TONVERK, 2));
    p.apply(&mut s, id, &BTreeMap::from([(0, PatternRef::new(0, 1))]))
        .unwrap();
    let s = Project::from_json(&Project::new(s).to_json().unwrap())
        .unwrap()
        .session;
    let lane = s
        .lane(LaneAddress {
            device: id,
            pattern: PatternRef::new(0, 1),
            parent: 1,
            lane: LaneKind::Main,
        })
        .unwrap();
    assert!(lane.parent.mute);
    assert!(matches!(
        lane.parent.tonverk.as_ref().unwrap().machine,
        TonverkMachine::Unknown { selector: None }
    ));
    assert_eq!(lane.parent.length_steps, 128);
    let n = lane.out_of_loop().next().unwrap();
    assert_eq!(n.step, 128.0);
    let src = &n.source.as_ref().unwrap().event;
    assert_eq!(src.schedule_ticks, 15360);
    assert_eq!(
        src.group_modifier.as_ref().unwrap().duration_raw,
        Some(16.0)
    );
    assert_eq!(n.len, 64.0);
    assert_eq!(p.coverage.duration_placeholders, 0);
    assert_eq!(
        s.tonverk_sources.values().next().unwrap().as_ref(),
        &Snapshot::from_json(ORIGINAL).unwrap()
    );
}

#[test]
fn held_velocities_keep_distinct_source_bytes_for_the_same_display_value() {
    let baseline = preview(BASELINE);
    let edited = preview(LEN64);
    for (capture, changed) in [(&baseline, false), (&edited, true)] {
        let children = capture.patterns()[&0]
            .pattern
            .track(0)
            .unwrap()
            .children()
            .unwrap();
        assert_eq!(capture.coverage.velocity_placeholders, 0);
        for (child, step, id, original, display, edited_raw) in [
            (3, 1, 27, 172, 86, 129),
            (3, 13, 33, 175, 87, 129),
            (5, 3, 43, 174, 87, 129),
            (5, 11, 45, 177, 88, 128),
            (8, 3, 83, 145, 72, 129),
        ] {
            let note = children[child - 1]
                .notes
                .iter()
                .find(|n| n.step == f64::from(step - 1))
                .unwrap();
            let src = note.source.as_ref().unwrap();
            assert_eq!(src.event.event_id, id);
            assert_eq!(
                src.velocity_raw,
                Some(if changed { edited_raw } else { original })
            );
            assert_eq!(note.velocity, if changed { 64 } else { display });
        }
    }
}

#[test]
fn measured_step_13_velocities_preserve_explicit_event_bytes() {
    // A01 T1 S3, including the explicit 100 which must not use a placeholder.
    for (raw, displayed) in [
        (2u8, 1),
        (126, 63),
        (129, 64),
        (131, 65),
        (133, 66),
        (201, 100),
        (255, 127),
    ] {
        let p = modified(BASELINE, |rows| {
            let event = rows
                .iter_mut()
                .find(|r| r.key == "/project/data/sequences/00000/data/events/0000000033")
                .unwrap();
            event.value_hex.replace_range(12..14, &format!("{raw:02x}"));
        });
        assert_eq!(p.coverage.velocity_placeholders, 0, "raw byte {raw}");
        let children = p.patterns()[&0]
            .pattern
            .track(0)
            .unwrap()
            .children()
            .unwrap();
        let note = children[2].notes.iter().find(|n| n.step == 12.0).unwrap();
        let src = note.source.as_ref().unwrap();
        assert_eq!(src.event.event_id, 33);
        assert_eq!((src.velocity_raw, note.velocity), (Some(raw), displayed));
    }
}

#[test]
fn finite_length_does_not_infer_a_machine_or_convert_a_lock_into_a_note() {
    let p = preview(LEN64);
    let pattern = &p.patterns()[&0].pattern;
    assert_eq!(p.coverage.duration_placeholders, 0);
    for (index, step) in [(1, 128.0), (3, 0.0)] {
        let t = pattern.track(index).unwrap();
        assert!(t.mute);
        assert_eq!(
            t.tonverk.as_ref().unwrap().machine,
            TonverkMachine::Unknown { selector: None }
        );
        let n = t.notes.iter().find(|n| n.step == step).unwrap();
        assert_eq!(n.len, 64.0);
        let src = n.source.as_ref().unwrap();
        assert_eq!(src.duration_ticks, None);
        assert_eq!(
            src.event.group_modifier.as_ref().unwrap().duration_raw,
            Some(16.0)
        );
    }
    let t2 = pattern.track(1).unwrap();
    assert_eq!(t2.notes.len(), 2);
    let locks = &t2.tonverk.as_ref().unwrap().lock_trigs;
    assert_eq!(locks.len(), 1);
    assert_eq!(locks[0].step, 64.0);
    assert_eq!(
        locks[0]
            .source
            .as_ref()
            .unwrap()
            .group_modifier
            .as_ref()
            .unwrap()
            .duration_raw,
        Some(16.0)
    );

    for (text, machine) in [
        (
            include_str!("../../../protocol/tests/fixtures/tonverk-os151-p2/42-t2-multi.json"),
            TonverkMachine::MultiPlayer { mapping: Some(5) },
        ),
        (
            include_str!("../../../protocol/tests/fixtures/tonverk-os151-p2/43-t2-single.json"),
            TonverkMachine::SinglePlayer,
        ),
    ] {
        let p = preview(text);
        let t = p.patterns()[&0].pattern.track(1).unwrap();
        assert_eq!(t.tonverk.as_ref().unwrap().machine, machine);
        assert_eq!(t.notes.iter().find(|n| n.step == 128.0).unwrap().len, 64.0);
    }
}

#[test]
fn neighboring_velocity_decodes_while_unknown_duration_still_warns() {
    let p = modified(LEN64, |rows| {
        for r in rows {
            match r.key.as_str() {
                "/project/data/sequences/00000/data/events/0000000027" => {
                    r.value_hex.replace_range(12..14, "ad"); // 173, between 172 and 174.
                }
                "/project/data/sequences/00003/data/group_modifiers/00000" => {
                    r.value_hex.replace_range(16..24, "01008041"); // One f32 above 16.
                }
                _ => {}
            }
        }
    });
    assert_eq!(p.coverage.velocity_placeholders, 0);
    assert_eq!(p.coverage.duration_placeholders, 1);
    let row = &p.patterns()[&0];
    let notes = &row.pattern.track(0).unwrap().children().unwrap()[2].notes;
    let n = notes.iter().find(|n| n.step == 0.0).unwrap();
    assert_eq!(n.velocity, 86);
    assert_eq!(n.source.as_ref().unwrap().velocity_raw, Some(173));
    let n = &row.pattern.track(3).unwrap().notes[0];
    assert_eq!(n.len, 1.0);
    assert_eq!(
        n.source
            .as_ref()
            .unwrap()
            .event
            .group_modifier
            .as_ref()
            .unwrap()
            .duration_raw,
        Some(f32::from_bits(16.0_f32.to_bits() + 1))
    );
    assert!(row
        .diagnostics
        .iter()
        .any(|d| d.contains("unresolved duration")));
}

#[test]
fn velocity_defaults_and_overrides_preserve_both_encodings_and_reject_zero() {
    for (raw, expected) in [
        (0, None),
        (1, None),
        (2, Some(1)),
        (3, Some(1)),
        (149, Some(74)),
        (170, Some(85)),
        (181, Some(90)),
        (182, Some(91)),
        (192, Some(96)),
        (254, Some(127)),
        (255, Some(127)),
    ] {
        let p = modified(BASELINE, |rows| {
            for r in rows {
                match r.key.as_str() {
                    "/project/data/sequences/00000/data/default_velocity" => {
                        r.value_hex = "96".into();
                    }
                    "/project/data/sequences/00000/data/events/0000000027" => {
                        r.value_hex.replace_range(12..14, &format!("{raw:02x}"));
                    }
                    _ => {}
                }
            }
        });
        let track = p.patterns()[&0].pattern.track(0).unwrap();
        let children = track.children().unwrap();
        let note = children[2].notes.iter().find(|n| n.step == 0.).unwrap();
        assert_eq!(note.source.as_ref().unwrap().velocity_raw, Some(raw));
        assert_eq!(note.velocity, expected.unwrap_or(100));
        assert_eq!(
            p.coverage.velocity_placeholders,
            usize::from(expected.is_none())
        );
        let inherited = &children[0].notes[0];
        assert_eq!(inherited.source.as_ref().unwrap().velocity_raw, None);
        assert_eq!(inherited.velocity, 75);
    }
}

#[test]
fn chirp_grid_candidates_require_a_known_subtracks_parent() {
    // Supply only the missing selector from the full capture. No extra event.
    let p = modified(ORIGINAL, |rows| {
        for (field, value) in [
            ("tag", "4e6f64655072657365745633"),
            ("data/parameters/00000", "00000040"),
        ] {
            rows.push(RawRecord {
                key: format!("/project/data/kits/00000/data/presets/00304/{field}"),
                value_hex: value.into(),
            });
        }
    });
    let t = p.patterns()[&0].pattern.track(2).unwrap();
    assert_eq!(t.note_count(), 3);
    for (i, step) in [(4, 8.0), (6, 20.0), (7, 24.0)] {
        let n = &t.children().unwrap()[i].notes[0];
        assert_eq!(n.step, step);
        let src = n.source.as_ref().unwrap();
        assert_eq!(src.explicit_pitch, None);
        assert_eq!(src.modifier_pitch_candidate, Some(TRIGGER_PITCHES[i]));
        assert_eq!(src.event.event_modifier_id, Some(src.event.event_id));
    }
}

#[test]
fn same_sequence_id_in_two_projects_keeps_rows_and_modifiers_local() {
    let original = preview(BASELINE);
    let changed = modified(BASELINE, |rows| {
        rows.iter_mut()
            .find(|r| r.key.ends_with("00104/data/parameters/00168"))
            .unwrap()
            .value_hex = "00000000".into();
        // Same tick as two other children. Only the S2 note gets a modifier.
        rows.push(RawRecord {
            key: "/project/data/sequences/00000/data/event_modifiers/0000000024".into(),
            value_hex: "02000102136269747665633a3a6f726465723a3a4c736230200020010000000000000000000000000000".into(),
        });
    });
    let notices = &changed.patterns()[&0].diagnostics;
    assert_eq!(changed.coverage.fills, original.coverage.fills + 1);
    assert_eq!(changed.coverage.total(), original.coverage.total());
    assert!(!notices.iter().any(|d| d.starts_with("T1 S2 ")));
    let mut s = Session::default();
    let id = s.add_device(Device::new("TV", &TONVERK, 3));
    for (slot, p) in [&changed, &original, &changed].into_iter().enumerate() {
        p.apply(
            &mut s,
            id,
            &BTreeMap::from([(0, PatternRef::from_slot(slot))]),
        )
        .unwrap();
    }
    let back = Project::from_json(&Project::new(s).to_json().unwrap()).unwrap();
    let device = back.session.device(id).unwrap();
    for (slot, mapping) in [0, 1, 0].into_iter().enumerate() {
        let t = device.pattern(slot).unwrap().track(0).unwrap();
        let TonverkMachine::Subtracks {
            mapping: actual,
            children,
        } = &t.tonverk.as_ref().unwrap().machine
        else {
            panic!("missing Subtracks")
        };
        assert_eq!(*actual, Some(mapping));
        for (row, child) in children.iter().enumerate() {
            let expected = &original.patterns()[&0]
                .pattern
                .track(0)
                .unwrap()
                .children()
                .unwrap()[row];
            assert_eq!(child.notes.len(), expected.notes.len());
            for (n, src) in child.notes.iter().zip(&expected.notes) {
                assert_eq!((n.pitch, n.step), (TRIGGER_PITCHES[row], src.step));
                let event = &n.source.as_ref().unwrap().event;
                assert_eq!(event.event_id, src.source.as_ref().unwrap().event.event_id);
                if event.event_id == 24 {
                    assert_eq!(row, 1);
                    assert_eq!(event.event_modifier_id, (mapping == 0).then_some(24));
                    assert_eq!(n.fill, (mapping == 0).then_some(true));
                } else {
                    assert_eq!(n.fill, src.fill);
                }
            }
        }
    }
}

#[test]
fn fill_with_a_parameter_lock_preserves_the_lock_and_rejects_malformed_layouts() {
    const KEY: &str = "/project/data/sequences/00000/data/event_modifiers/0000000024";
    let lock = "02000102136269747665633a3a6f726465723a3a4c73623020002001000000000000000000000000000168019902013e004821003f";
    for (payload, expected) in [
        (lock.to_owned(), Some(true)),
        (lock[..lock.len() - 2].to_owned(), None),
        (format!("{lock}00"), None),
        (lock.replace("4c736230", "4c736231"), None),
        (lock.replace("4821003f", "0000c07f"), None),
    ] {
        let p = modified(BASELINE, |rows| {
            rows.push(RawRecord {
                key: KEY.into(),
                value_hex: payload.clone(),
            });
        });
        let row = &p.patterns()[&0];
        let t = row.pattern.track(0).unwrap();
        let n = t.children().unwrap()[1]
            .notes
            .iter()
            .find(|n| n.step == 4.)
            .unwrap();
        assert_eq!(n.fill, expected);
        assert_eq!(n.cond, None);
        assert_eq!(
            row.diagnostics
                .iter()
                .any(|d| d.starts_with("T1 S2 (MIDI 62)") && d.contains("on 1 of ")),
            expected.is_none()
        );
        let mut s = Session::default();
        let id = s.add_device(Device::new("TV", &TONVERK, 1));
        p.apply(&mut s, id, &BTreeMap::from([(0, PatternRef::from_slot(0))]))
            .unwrap();
        let saved = s.tonverk_sources.values().next().unwrap();
        let raw = saved.records()[KEY]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        assert_eq!(raw, payload);
    }
}

#[test]
fn pitched_conditions_follow_native_groups_and_never_spread_to_sibling_drums() {
    let fixture = include_str!("../../../protocol/tests/fixtures/tonverk-v19-trig-conditions.json");
    let p = modified(fixture, |rows| {
        // Keep the tick at zero but change group 0 to group 1. The pitched
        // notes now both use 2:4, regardless of their independent ticks.
        let note = rows
            .iter_mut()
            .find(|r| r.key.ends_with("00001/data/events/0000000034"))
            .unwrap();
        note.value_hex = "020200013c00010100".into();
        let mut group = rows
            .iter()
            .find(|r| r.key.ends_with("00001/data/group_modifiers/00000"))
            .unwrap()
            .clone();
        group.key = group.key.replace("00001/data/", "00000/data/");
        rows.push(group);
    });
    let row = &p.patterns()[&0];
    let drums = row.pattern.track(0).unwrap().children().unwrap();
    assert_eq!(drums[0].notes[0].fill, None);
    assert!(row
        .diagnostics
        .iter()
        .any(|s| s.contains("unknown Subtrack scope")));
    let notes = &row.pattern.track(1).unwrap().notes;
    assert_eq!(notes.len(), 2);
    assert!(notes
        .iter()
        .all(|n| n.cond.as_deref() == Some("2:4") && n.fill.is_none()));
}

#[test]
fn flagged_track_keeps_its_sequence_and_physical_index() {
    for (flag, setting, decoded) in [
        ("01", "7f", true),
        ("01", "00", true),
        ("02", "00", false),
        ("01", "ff", false),
    ] {
        let p = modified(BASELINE, |rows| {
            let link = rows
                .iter_mut()
                .find(|r| r.key.ends_with("/tracks/00000"))
                .unwrap();
            link.value_hex.replace_range(8..10, flag);
            link.value_hex.replace_range(126..128, setting);
        });
        let t = p.patterns()[&0].pattern.track(0).unwrap();
        if decoded {
            assert!(t.mute);
            let tv = t.tonverk.as_ref().unwrap();
            assert_eq!(tv.source.as_ref().unwrap().sequence_id, 0);
            let kick = &t.children().unwrap()[0].notes;
            assert_eq!((kick[0].step, kick[1].step), (0., 10.));
        } else {
            assert!(t.tonverk.is_none());
            assert!(p
                .diagnostics
                .iter()
                .any(|d| d.contains("Unrecognized compact track")));
        }
    }
}

#[test]
fn every_verified_trigger_can_appear_in_a_subtrack_pitch_modifier() {
    for pitch in TRIGGER_PITCHES.into_iter().chain([61]) {
        let p = modified(ORIGINAL, |rows| {
            for (field, value) in [
                ("tag", "4e6f64655072657365745633"),
                ("data/parameters/00000", "00000040"),
            ] {
                rows.push(RawRecord {
                    key: format!("/project/data/kits/00000/data/presets/00304/{field}"),
                    value_hex: value.into(),
                });
            }
            let m = rows
                .iter_mut()
                .find(|r| r.key.ends_with("/00002/data/event_modifiers/0000000002"))
                .unwrap();
            let bytes = f32::from(pitch).to_le_bytes();
            m.value_hex = m.value_hex.replace(
                "00008642",
                &bytes.iter().map(|v| format!("{v:02x}")).collect::<String>(),
            );
            // Combine the observed three-scalar layout with the condition
            // from step 12 of the controlled save. The pitch stays independent.
            m.value_hex.replace_range(..10, "020001000204000000");
        });
        let t = p.patterns()[&0].pattern.track(2).unwrap();
        for (child, expected) in t.children().unwrap().iter().zip(TRIGGER_PITCHES) {
            assert_eq!(child.notes.iter().any(|n| n.step == 8.), expected == pitch);
            if let Some(n) = child.notes.iter().find(|n| n.step == 8.) {
                assert_eq!(n.cond.as_deref(), Some("2:4"));
            }
        }
    }
}

#[test]
fn malformed_or_conflicting_data_stays_in_the_source() {
    for (suffix, hex) in [
        ("events/0000000020", "ff"),
        ("events/0000000020", "020200013d017f0106d005"),
        ("ticks/0000000720", "02021414"),
        ("ticks/0000000720", "0200"),
    ] {
        let p = modified(LAST, |rows| {
            rows.iter_mut()
                .find(|r| r.key.ends_with(suffix))
                .unwrap()
                .value_hex = hex.into()
        });
        assert_eq!(p.coverage.total(), 22);
        assert_eq!(p.coverage.retained_only, 1);
        assert_eq!(p.patterns()[&1].pattern.track(7).unwrap().note_count(), 21);
        assert!(p.patterns()[&1]
            .diagnostics
            .iter()
            .any(|d| d.contains("E20")));
    }
    let shared = modified(LAST, |rows| {
        let mut duplicate = rows
            .iter()
            .find(|r| r.key.ends_with("tracks/00007"))
            .unwrap()
            .clone();
        duplicate.key = duplicate.key.replace("00007", "00005");
        rows.push(duplicate);
    });
    assert_eq!(shared.coverage.retained_only, 22);
    assert!(!shared.patterns()[&1].eligible);
    assert!(Preview::new("future", Arc::new(Snapshot::from_records(vec![]).unwrap())).is_err());
}

#[test]
fn validation_catches_stale_targets_and_preserves_every_other_slot_and_device() {
    let p = preview(include_str!(
        "../../../protocol/tests/fixtures/tonverk-os151-controlled/11-pattern-a03.json"
    ));
    let mut s = digi_core::two_box_session();
    s.add_device(Device::new("A4", &A4, 2));
    s.add_device(Device::new("Syntakt", &SYNTAKT, 2));
    s.tonverk_kit = Some(Arc::new(KitDraft::default()));
    let id = s.add_device(Device::new("Offline", &TONVERK, 4));
    let dest = |i| PatternRef::new(0, i);
    let slots = BTreeMap::from([(0, dest(1)), (1, dest(2))]);
    assert!(p.validate(&s, id, &slots).is_ok());
    s.device_mut(id)
        .unwrap()
        .pattern_mut(2)
        .unwrap()
        .track_mut(0)
        .unwrap()
        .channel = 12;
    let before = s.clone();
    assert!(!free_slots(s.device(id).unwrap()).contains(&dest(2)));
    for (device, bad) in [
        (id, slots),
        (id, BTreeMap::from([(0, dest(0)), (1, dest(0))])),
        (id, BTreeMap::from([(0, PatternRef::from_slot(128))])),
        (id, BTreeMap::from([(0, dest(16))])),
        (s.devices[0].id, BTreeMap::from([(0, dest(1))])),
    ] {
        assert!(p.apply(&mut s, device, &bad).is_err());
        assert_eq!(s, before);
    }
    p.apply(&mut s, id, &BTreeMap::from([(1, dest(1))]))
        .unwrap();
    p.apply(&mut s, id, &BTreeMap::from([(1, dest(3))]))
        .unwrap();
    assert_eq!(s.tonverk_sources.len(), 1);
    let d = s.device(id).unwrap();
    let note = |slot| {
        &d.pattern(slot)
            .unwrap()
            .track(7)
            .unwrap()
            .children()
            .unwrap()[0]
            .notes[0]
    };
    assert_ne!(note(1).id, note(3).id);
    assert_eq!(note(1).source, note(3).source);
    assert_eq!(s.scenes, before.scenes);
    assert_eq!(s.tonverk_kit, before.tonverk_kit);
    assert_eq!(s.devices[..4], before.devices[..4]);
    let json = Project::new(s).to_json().unwrap();
    assert!(Project::from_json(&json.replacen("\"format\":3", "\"format\":1", 1)).is_err());
    assert!(
        Project::from_json(&json.replacen("50726f6a656374563139", "50726f6a656374563138", 1))
            .is_err()
    );
}

#[test]
fn conflicting_group_and_event_values_never_acquire_a_precedence_rule() {
    let p = modified(
        include_str!("../../../protocol/tests/fixtures/tonverk-os151-controlled/25-length10.json"),
        |rows| {
            // Add an independently observed event duration and velocity to the group-edited note.
            rows.iter_mut()
                .find(|r| r.key.ends_with("events/0000000022"))
                .unwrap()
                .value_hex = "020201b009013e01810104e003".into();
        },
    );
    let row = &p.patterns()[&2];
    let n = &row.pattern.track(7).unwrap().notes[21];
    assert_eq!((n.velocity, n.len), (100, 1.0));
    assert_eq!(
        (
            p.coverage.velocity_placeholders,
            p.coverage.duration_placeholders
        ),
        (1, 1)
    );
    let src = n.source.as_ref().unwrap();
    assert_eq!(
        (src.velocity_raw, src.duration_ticks),
        (Some(129), Some(1200))
    );
    let group = src.event.group_modifier.as_ref().unwrap();
    assert_eq!(group.duration_raw, Some(2.5));
    assert_eq!(group.velocity_raw.unwrap().to_bits(), 0x3efeff01);
}

#[test]
fn unknown_kit_and_unrepresentable_positions_remain_distinct_from_an_empty_pattern() {
    let p = modified(LAST, |rows| {
        rows.iter_mut()
            .find(|r| r.key.ends_with("kits/00001/tag"))
            .unwrap()
            .value_hex = "ff".into();
        // Schedule E20 at tick 30720, first tick outside the entire editor.
        rows.iter_mut()
            .find(|r| r.key.ends_with("events/0000000020"))
            .unwrap()
            .value_hex = "0202000147017f010680f001".into();
        let tick = rows
            .iter_mut()
            .find(|r| r.key.ends_with("ticks/0000000720"))
            .unwrap();
        tick.key = tick.key.replace("0000000720", "0000030720");
    });
    let row = &p.patterns()[&1];
    assert_eq!(row.coverage.total(), 22);
    assert_eq!(row.coverage.retained_only, 1);
    assert_eq!(row.coverage.outside_loop, 1);
    assert!(row
        .diagnostics
        .iter()
        .any(|s| s.contains("30720") && s.contains("256-step")));
    let t = row.pattern.track(7).unwrap();
    assert!(t.mute);
    assert_eq!(t.tonverk.as_ref().unwrap().kit_id, None);
    assert!(t.children().is_none());
    assert_eq!(t.notes.len(), 21);
}

#[test]
fn all_eight_banks_import_from_one_bank_and_survive_undo_redo_and_reopen() {
    use digi_core::{Content, History};
    // Synthetic full project. Each pattern has all 16 sequence links and
    // the captured T8 Subtracks sequence, with IDs spanning 0 to 2047.
    let template: Vec<RawRecord> = serde_json::from_str(LAST).unwrap();
    let mut rows = vec![
        RawRecord {
            key: "/project/tag".into(),
            value_hex: "50726f6a656374563139".into(),
        },
        RawRecord {
            key: "/project/data/master_track/tag".into(),
            value_hex: "4d6173746572547261636b5632".into(),
        },
        RawRecord {
            key: "/project/data/master_track/data/pattern_id".into(),
            value_hex: "7f00".into(),
        },
    ];
    for slot in 0..128 {
        rows.push(RawRecord {
            key: format!("/project/data/patterns/{slot:05}/data/metadata/data/swing"),
            value_hex: format!("{:02x}", 50 + slot % 31),
        });
        for item in &template {
            if item.key == "/project/tag" {
                continue;
            }
            if item.key.ends_with("/tracks/00007") {
                for track in 0..16 {
                    let seq = slot * 16 + track;
                    let mut value_hex = item.value_hex[..130].to_owned();
                    if seq < 128 {
                        value_hex.push_str(&format!("{seq:02x}"));
                    } else {
                        value_hex.push_str(&format!("{:02x}{:02x}", 128 | (seq & 127), seq >> 7));
                    }
                    rows.push(RawRecord {
                        key: format!("/project/data/patterns/{slot:05}/data/tracks/{track:05}"),
                        value_hex,
                    });
                    if track != 7 {
                        for (field, value) in
                            [("tag", "53657175656e63655633"), ("data/length", "80070000")]
                        {
                            rows.push(RawRecord {
                                key: format!("/project/data/sequences/{seq:05}/{field}"),
                                value_hex: value.into(),
                            });
                        }
                    }
                }
            } else {
                rows.push(RawRecord {
                    key: item
                        .key
                        .replace("/patterns/00001/", &format!("/patterns/{slot:05}/"))
                        .replace("/kits/00001/", &format!("/kits/{slot:05}/"))
                        .replace(
                            "/sequences/00023/",
                            &format!("/sequences/{:05}/", slot * 16 + 7),
                        ),
                    value_hex: item.value_hex.clone(),
                });
            }
        }
    }
    let source = Arc::new(Snapshot::from_records(rows).unwrap());
    let inv = source.inspect();
    assert_eq!(inv.sequences.len(), 2048);
    assert_eq!(inv.patterns.len(), 128);
    for pattern in &inv.patterns {
        assert_eq!(pattern.tracks.len(), 16);
        for track in &pattern.tracks {
            assert_eq!(
                track.sequence_candidate,
                Some((pattern.id * 16 + track.physical_index) as u16)
            );
        }
    }
    let preview = Preview::new("Banks", source).unwrap();
    assert_eq!(preview.saved_pattern_id(), Some(127));
    assert_eq!(preview.coverage.children, 128 * 22);
    let mut session = Session::default();
    let id = session.add_device(Device::new("TV", &TONVERK, 16));
    let free = free_slots(session.device(id).unwrap());
    assert_eq!(free.len(), 128);
    let slots = (0..128).zip(free).collect();
    preview.validate(&session, id, &slots).unwrap();
    assert_eq!(session.device(id).unwrap().patterns.len(), 16);
    let mut history = History::default();
    history.begin(Content::of(&session));
    preview.apply(&mut session, id, &slots).unwrap();
    assert!(history.commit(&session));
    assert!(free_slots(session.device(id).unwrap()).is_empty());
    let h16 = PatternRef::new(7, 15);
    session.set_slot_in_scene(0, id, h16);
    assert!(history.undo(&mut session));
    assert!(session.current_pattern(id).unwrap().is_blank());
    assert_eq!(free_slots(session.device(id).unwrap()).len(), 128);
    assert!(session.tonverk_sources.is_empty());
    assert!(history.redo(&mut session));
    let json = Project::new(session).to_json().unwrap();
    let reopened = Project::from_json(&json).unwrap().session;
    assert_eq!(reopened.slot_in_scene(0, id), Some(h16));
    for (slot, pattern) in reopened.device(id).unwrap().patterns.iter().enumerate() {
        assert_eq!(pattern.swing, 50 + (slot % 31) as u8);
        let t = pattern.track(7).unwrap();
        assert_eq!(t.tonverk.as_ref().unwrap().kit_id, Some(slot as u32));
        assert_eq!(t.note_count(), 22);
        assert!(t.children().is_some());
    }
}

#[test]
fn compact_sequence_references_reject_overlong_truncated_and_overflowing_tails() {
    for tail in ["", "80", "8000", "1700", "808004", "ffffffff1f"] {
        let p = modified(LAST, |rows| {
            let link = rows
                .iter_mut()
                .find(|r| r.key.ends_with("/tracks/00007"))
                .unwrap();
            link.value_hex.replace_range(130.., tail);
        });
        assert!(!p.patterns()[&1].eligible, "{tail}");
        assert_eq!(p.coverage.retained_only, 22);
    }
}

#[test]
fn h16_with_only_a_sequence_and_empty_kit_imports_once_without_guessing_a_machine() {
    // Structural subset of a one-trig H16 save. No /patterns/00127 record.
    let snapshot = Snapshot::from_records(
        [
            ("tag", "50726f6a656374563139"),
            ("data/master_track/tag", "4d6173746572547261636b5632"),
            ("data/master_track/data/pattern_id", "7f00"),
            ("data/kits/00127/tag", "4b69745632"),
            ("data/sequences/02032/tag", "53657175656e63655633"),
            ("data/sequences/02032/data/length", "80070000"),
            (
                "data/sequences/02032/data/events/0000000000",
                "020200013c00010000",
            ),
            ("data/sequences/02032/data/ticks/0000000000", "020100"),
        ]
        .into_iter()
        .map(|(k, v)| RawRecord {
            key: format!("/project/{k}"),
            value_hex: v.into(),
        })
        .collect(),
    )
    .unwrap();
    let p = Preview::new("Default", Arc::new(snapshot)).unwrap();
    assert_eq!(p.saved_pattern_id(), Some(127));
    assert_eq!(p.coverage.total(), 1);
    assert_eq!(p.coverage.pitched, 1);
    let row = &p.patterns()[&127];
    assert!(
        row.eligible
            && row
                .diagnostics
                .iter()
                .any(|m| m.contains("inferred from sequence IDs"))
    );
    let t = row.pattern.track(0).unwrap();
    assert!(t.mute);
    assert_eq!((t.notes[0].pitch, t.notes[0].step), (60, 0.));
    assert_eq!(
        t.tonverk
            .as_ref()
            .unwrap()
            .source
            .as_ref()
            .unwrap()
            .sequence_id,
        2032
    );
}

#[test]
fn implicit_slots_never_duplicate_explicit_links_or_rescue_bad_pattern_tags() {
    let p = modified(LAST, |rows| {
        for row in rows.iter_mut() {
            row.key = row.key.replace("/patterns/00001/", "/patterns/00004/");
        }
    });
    assert_eq!(p.patterns().keys().copied().collect::<Vec<_>>(), [4]);
    assert_eq!(p.coverage.total(), 22);
    let bad = modified(LAST, |rows| {
        rows.iter_mut()
            .find(|r| r.key.ends_with("/patterns/00001/tag"))
            .unwrap()
            .value_hex = "ff".into();
    });
    assert!(!bad.patterns()[&1].eligible);
    assert_eq!(bad.coverage.retained_only, 22);
}
