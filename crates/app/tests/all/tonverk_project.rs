use digi_core::{
    device::TONVERK, tonverk_import::Preview, Content, Device, History, PatternRef, Project,
    Session,
};
use digi_protocol::tonverk_project::Snapshot;
use digi_roll_studio::ui::{recovery::Recovery, tonverk_project::read_snapshot};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Arc,
};

fn round_trip(snapshot: Snapshot) -> Session {
    let snapshot = Arc::new(snapshot);
    let preview = Preview::new("Copied save", snapshot.clone()).unwrap();
    let mut s = digi_core::two_box_session();
    let id = s.add_device(Device::new("Offline", &TONVERK, 16));
    let original = s.clone();
    let mut history = History::default();
    let slots = preview
        .patterns()
        .keys()
        .map(|&i| (i, PatternRef::from_slot(i as usize)))
        .collect();
    preview.validate(&s, id, &slots).unwrap();
    assert_eq!(s, original);
    history.begin(Content::of(&s));
    preview.apply(&mut s, id, &slots).unwrap();
    assert!(history.commit(&s));
    assert!(history.undo(&mut s));
    assert_eq!(s, original);
    assert!(history.redo(&mut s));
    let project = Project::new(s);
    assert_eq!(project.format, 3);
    let json = project.to_json_pretty().unwrap();
    let back = Project::from_json(&json).unwrap();
    assert_eq!(back.to_json_pretty().unwrap(), json);
    assert_eq!(back.session.tonverk_sources.len(), 1);
    assert_eq!(
        back.session.tonverk_sources.values().next().unwrap(),
        &snapshot
    );
    let mut seen = BTreeMap::new();
    let mut note_ids = BTreeSet::new();
    for pattern in &back.session.device(id).unwrap().patterns {
        for track in pattern.tracks() {
            for n in track.notes.iter().chain(
                track
                    .children()
                    .into_iter()
                    .flatten()
                    .flat_map(|c| &c.notes),
            ) {
                assert!(note_ids.insert(n.id));
                let src = &n.source.as_ref().unwrap().event;
                assert!(((n.step + n.micro) * 120.0 - f64::from(src.schedule_ticks)).abs() < 1e-8);
                assert!(seen
                    .insert((src.sequence_id, src.event_id), src.schedule_ticks)
                    .is_none());
            }
            for lock in track.tonverk.iter().flat_map(|tv| &tv.lock_trigs) {
                let src = lock.source.as_ref().unwrap();
                assert!((lock.step * 120.0 - f64::from(src.schedule_ticks)).abs() < 1e-8);
                assert!(seen
                    .insert((src.sequence_id, src.event_id), src.schedule_ticks)
                    .is_none());
            }
        }
    }
    let expected: BTreeMap<_, _> = snapshot
        .inspect()
        .sequences
        .into_iter()
        .flat_map(|seq| {
            seq.events
                .into_iter()
                .map(move |e| ((seq.id, e.id), e.candidate.unwrap().schedule_ticks))
        })
        .collect();
    assert_eq!(seen, expected);
    assert_eq!(seen.len(), preview.coverage.total());
    assert_eq!(preview.coverage.retained_only, 0);
    back.session
}

#[test]
fn tonverk_project_json_picker_import_recovers_the_complete_source_and_edited_pattern() {
    let path =
        Path::new("../protocol/tests/fixtures/tonverk-os151-controlled/28-multi-change.json");
    let before = std::fs::read(path).unwrap();
    let mut s = round_trip(read_snapshot(path).unwrap());
    s.devices[2]
        .pattern_mut(2)
        .unwrap()
        .track_mut(7)
        .unwrap()
        .notes[0]
        .pitch = 50;
    let store =
        Recovery::at(std::env::temp_dir().join(format!("drs-import-test-{}", std::process::id())));
    store.write(&s, None).unwrap();
    let found = store.find().unwrap().unwrap();
    let back = Project::from_json(&found.json).unwrap();
    assert_eq!(back.session, s);
    store.clear().unwrap();
    assert_eq!(std::fs::read(path).unwrap(), before);
}

#[test]
fn tonverk_swing_and_trig_conditions_survive_import_history_reopen_and_playback() {
    use digi_core::device::PortRef;
    use digi_engine::{
        event::{MidiMsg, PortTable},
        rng::ScriptedRng,
        scheduler::{NoPLocks, Scheduler},
    };
    use digi_protocol::tonverk_project::RawRecord;
    let mut rows: Vec<RawRecord> = serde_json::from_str(include_str!(
        "../../../protocol/tests/fixtures/tonverk-v19-trig-conditions.json"
    ))
    .unwrap();
    rows.push(RawRecord {
        key: "/project/data/patterns/00000/data/metadata/data/swing".into(),
        value_hex: "3c".into(),
    });
    // Synthetic final two steps on separate children. Only S3 carries
    // the multi-scalar 3:4 modifier from A05.
    for (suffix, value) in [
        ("events/0000000066", "02020001400195010e900d"),
        ("ticks/0000001680", "020142"),
        (
            "event_modifiers/0000000066",
            "020001000304000000000000000100000000803f000000010000068341be0000",
        ),
        ("events/0000000067", "020200014101aa010f880e"),
        ("ticks/0000001800", "020143"),
    ] {
        rows.push(RawRecord {
            key: format!("/project/data/sequences/00000/data/{suffix}"),
            value_hex: value.into(),
        });
    }
    let mut session = round_trip(Snapshot::from_records(rows).unwrap());
    let tv = &mut session.devices[2];
    assert_eq!(tv.pattern(0).unwrap().swing, 60);
    let track = tv.pattern(0).unwrap().track(0).unwrap();
    let notes = &track.children().unwrap()[0].notes;
    assert_eq!(notes.len(), 14);
    for (i, (fill, cond)) in [
        (None, None),
        (Some(true), None),
        (Some(false), None),
        (None, Some("PRE")),
        (None, Some("!PRE")),
        (None, Some("NEI")),
        (None, Some("!NEI")),
        (None, Some("1ST")),
        (None, Some("!1ST")),
        (None, Some("1:2")),
        (None, Some("2:2")),
        (None, Some("2:4")),
        (None, Some("4:4")),
        (None, Some("!2:4")),
    ]
    .into_iter()
    .enumerate()
    {
        let n = notes.iter().find(|n| n.step == i as f64).unwrap();
        assert_eq!((n.fill, n.cond.as_deref()), (fill, cond), "step {}", i + 1);
    }
    let pitched = &tv.pattern(0).unwrap().track(1).unwrap().notes;
    assert_eq!(pitched.len(), 2);
    assert_eq!(pitched[0].fill, Some(true));
    assert_eq!(pitched[1].cond.as_deref(), Some("2:4"));
    tv.io.output = Some(PortRef {
        name: "offline".into(),
        id: "test".into(),
    });
    let mut scheduler = Scheduler::new(120.);
    scheduler.prepare(&session, &mut PortTable::new());
    let mut rng = ScriptedRng::always();
    for (pass, (fill, drums, pitched)) in [
        (false, vec![1, 3, 4, 7, 8, 10, 14], vec![]),
        (true, vec![1, 2, 5, 7, 9, 11, 12], vec![1, 2]),
        (false, vec![1, 3, 4, 7, 9, 10, 14], vec![]),
        (true, vec![1, 2, 5, 7, 9, 11, 13, 14], vec![1]),
    ]
    .into_iter()
    .enumerate()
    {
        let mut out = Vec::new();
        scheduler.fill_active = fill;
        scheduler.advance(
            &session,
            (pass + 1) as f64 * 2.,
            &mut rng,
            &NoPLocks,
            &mut out,
        );
        let extra: Vec<_> = out
            .iter()
            .filter_map(|e| match e.msg {
                MidiMsg::NoteOn {
                    channel: 0,
                    pitch: pitch @ (64 | 65),
                    velocity,
                } => Some((pitch, velocity)),
                _ => None,
            })
            .collect();
        if pass == 2 {
            assert_eq!(extra, [(64, 74), (65, 85)]);
        } else {
            assert_eq!(extra, [(65, 85)]);
        }
        for (ch, expected) in [(0, drums), (1, pitched)] {
            let hits = out
                .iter()
                .filter(|e| matches!(e.msg, MidiMsg::NoteOn { channel, pitch: 60, .. } if channel == ch))
                .map(|e| {
                    // At 120 BPM a 60% pair hits at 0 and 150 ms, with the
                    // same offset on the child and the pitched track.
                    let step = (e.at * 8.).round() as usize;
                    let delay = if step % 2 == 1 { 0.025 } else { 0.0 };
                    assert!((e.at - step as f64 * 0.125 - delay).abs() < 1e-9);
                    step % 16 + 1
                })
                .collect::<Vec<_>>();
            assert_eq!(hits, expected, "channel {ch}, pass {}", pass + 1);
        }
    }
}

// Opt-in because the full native archives contain personal data.
// No source file or asset is opened for writing.
#[test]
#[ignore = "requires private December saves"]
fn tonverk_project_archives() {
    let mut total = 0;
    for i in 0..44 {
        let root = match i {
            0..=13 => "../../local/tonverk-controlled-captures-20261211",
            14..=31 => "../../local/tonverk-controlled-captures-20261212",
            _ => "../../local/tonverk-p2-validation-20261212",
        };
        let folder = std::fs::read_dir(root)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                p.is_dir()
                    && p.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with(&format!("{i:02}-"))
            })
            .unwrap();
        let native = std::fs::read_dir(folder.join("capture"))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.is_dir())
            .unwrap();
        let snapshot = read_snapshot(&native).unwrap();
        assert_eq!(
            snapshot,
            read_snapshot(&folder.join("extracted/records.json")).unwrap()
        );
        let preview = Preview::new("Native", Arc::new(snapshot.clone())).unwrap();
        println!("{i:02} {} {:?}", preview.record_count(), preview.coverage);
        assert_eq!(preview.coverage.velocity_placeholders, 0, "capture {i}");
        assert_eq!(preview.coverage.duration_placeholders, 0, "capture {i}");
        total += preview.coverage.total();
        let s = round_trip(snapshot);
        if i >= 31 {
            for slot in 0..3 {
                let pattern = s.devices[2].pattern(slot).unwrap();
                let t2 = pattern.track(1).unwrap();
                let boundary = t2.notes.iter().find(|n| n.step == 128.0).unwrap();
                assert_eq!(boundary.len, 64.0);
                assert_eq!(t2.length_steps, 128);
                assert_eq!(t2.tonverk.as_ref().unwrap().lock_trigs.len(), 1);
            }
        }
        if i == 31 {
            assert_eq!(preview.record_count(), 4272);
            assert_eq!(preview.coverage.total(), 218);
            assert_eq!(preview.coverage.outside_loop, 3);
            assert_eq!(preview.coverage.pitched, 28);
            assert_eq!(preview.coverage.children, 183);
            assert_eq!(preview.coverage.locks, 7);
            let mut measured = 0;
            for slot in 0..3 {
                let t1 = s.devices[2].pattern(slot).unwrap().track(0).unwrap();
                for n in t1.children().unwrap().iter().flat_map(|c| &c.notes) {
                    let Some(raw) = n.source.as_ref().unwrap().velocity_raw else {
                        continue;
                    };
                    assert!(matches!(
                        (raw, n.velocity),
                        (145, 72) | (172, 86) | (174 | 175, 87) | (177, 88)
                    ));
                    measured += 1;
                }
            }
            assert_eq!(measured, 51);
            let a02 = s.devices[2].pattern(1).unwrap();
            let chirp = a02.track(2).unwrap().children().unwrap();
            for (child, step) in [(4, 8.0), (6, 20.0), (7, 24.0)] {
                assert_eq!(chirp[child].notes.len(), 1);
                assert_eq!(chirp[child].notes[0].step, step);
            }
            assert_eq!(a02.track(2).unwrap().note_count(), 3);
            assert_eq!(
                a02.track(7).unwrap().children().unwrap()[6].notes[0].velocity,
                63
            );
            for row in preview.patterns().values() {
                println!("{} {:?} {:?}", row.id, row.coverage, row.diagnostics);
            }
        }
    }
    assert_eq!(total, 8291);
}

#[test]
fn reopened_tonverk_children_schedule_the_two_step_129_hits_independently() {
    use digi_engine::{
        event::{MidiMsg, PortTable},
        rng::ScriptedRng,
        scheduler::{NoPLocks, Scheduler},
    };
    let path =
        Path::new("../protocol/tests/fixtures/tonverk-os151-controlled/31-child-velocity.json");
    let mut s = round_trip(read_snapshot(path).unwrap());
    let id = s.devices[2].id;
    s.set_slot_in_scene(0, id, PatternRef::new(0, 1));
    let parent = s.devices[2].pattern_mut(1).unwrap().track_mut(7).unwrap();
    parent.out_port = Some("offline".into());
    parent.channel = 2;
    let mut scheduler = Scheduler::new(120.0);
    scheduler.prepare(&s, &mut PortTable::new());
    let mut events = Vec::new();
    scheduler.advance(
        &s,
        16.01,
        &mut ScriptedRng::always(),
        &NoPLocks,
        &mut events,
    );
    let hits: Vec<_> = events
        .iter()
        .filter_map(|e| match e.msg {
            MidiMsg::NoteOn {
                channel,
                pitch,
                velocity,
            } if e.at == 16.0 => Some((channel, pitch, velocity)),
            _ => None,
        })
        .collect();
    assert_eq!(hits, [(2, 60, 1), (2, 65, 127)]);
}

fn checked_pitch_capture(folder: &Path) -> Snapshot {
    let snapshot = read_snapshot(&folder.join("snapshot/records.json")).unwrap();
    for i in 1..=3 {
        assert_eq!(
            read_snapshot(&folder.join(format!("capture-{i}"))).unwrap(),
            snapshot
        );
    }
    snapshot
}

#[test]
#[ignore = "requires private Pitch 72 R1 captures"]
fn tonverk_pitch_resave_keeps_step_one_expression_and_adds_a_step_two_group() {
    let root = Path::new("../../local/tonverk-p5-card-20261214/usb-baseline");
    let snapshot = checked_pitch_capture(&root.join("save-pitch-72-17"));
    let transfer = read_snapshot(&root.join("pitch-72-17/snapshot/records.json")).unwrap();
    let mut expected = transfer.records().clone();
    assert_eq!(expected.len(), 4241);
    let page = "/project/data/ui_settings/data/parameter_page/data/tag";
    assert_eq!(
        expected.insert(page.into(), b"Trig".to_vec()).unwrap(),
        b"Source"
    );
    let group = "/project/data/sequences/00039/data/group_modifiers/00001";
    let mut payload = vec![0; 16];
    payload[0] = 2;
    assert!(expected.insert(group.into(), payload).is_none());
    assert!(snapshot.records() == &expected);

    let session = round_trip(snapshot);
    let track = session.devices[2].pattern(2).unwrap().track(7).unwrap();
    let first = track.notes[0].source.as_ref().unwrap();
    assert_eq!((first.event.event_id, first.explicit_pitch), (0, Some(72)));
    assert_eq!(
        (first.velocity_raw, first.duration_ticks),
        (Some(129), Some(1200))
    );
    assert!(first.event.group_modifier.is_none());
    let second = track.notes[1].source.as_ref().unwrap();
    assert_eq!(
        (second.event.event_id, second.explicit_pitch),
        (1, Some(62))
    );
    let modifier = second.event.group_modifier.as_ref().unwrap();
    assert_eq!(modifier.id, 1);
    assert_eq!((modifier.velocity_raw, modifier.duration_raw), (None, None));
}

#[test]
#[ignore = "requires private Pitch V63 captures"]
fn tonverk_pitch_v63_adds_only_a_group_velocity_over_the_original_event() {
    let root = Path::new("../../local/tonverk-p5-card-20261214/usb-baseline");
    let snapshot = checked_pitch_capture(&root.join("pitch-v63-18"));
    let r1 = read_snapshot(&root.join("save-pitch-72-17/snapshot/records.json")).unwrap();
    let mut expected = r1.records().clone();
    assert_eq!(expected.len(), 4242);
    let key = "/project/data/sequences/00039/data/group_modifiers/00000";
    let mut payload = vec![0; 14];
    payload[0] = 2;
    payload.extend([1, 0, 0, 0xff, 0xfc, 0xfc, 0x3e, 0]);
    assert!(expected.insert(key.into(), payload).is_none());
    assert!(snapshot.records() == &expected);

    let session = round_trip(snapshot);
    let track = session.devices[2].pattern(2).unwrap().track(7).unwrap();
    assert_eq!((track.notes[0].velocity, track.notes[0].len), (63, 10.));
    assert_eq!((track.notes[1].velocity, track.notes[1].len), (100, 4.));
    let first = track.notes[0].source.as_ref().unwrap();
    assert_eq!((first.event.event_id, first.explicit_pitch), (0, Some(72)));
    assert_eq!(
        (first.velocity_raw, first.duration_ticks),
        (Some(129), Some(1200))
    );
    let modifier = first.event.group_modifier.as_ref().unwrap();
    assert_eq!((modifier.id, modifier.duration_raw), (0, None));
    assert_eq!(modifier.velocity_raw.unwrap().to_bits(), 0x3efcfcff);
    let second = track.notes[1].source.as_ref().unwrap();
    assert_eq!(second.explicit_pitch, Some(62));
    let control = second.event.group_modifier.as_ref().unwrap();
    assert_eq!(
        (control.id, control.velocity_raw, control.duration_raw),
        (1, None, None)
    );
}

#[test]
#[ignore = "requires private Pitch L8 captures"]
fn tonverk_pitch_l8_keeps_the_event_and_has_nine_separate_kit_changes() {
    let root = Path::new("../../local/tonverk-p5-card-20261214/usb-baseline");
    let snapshot = checked_pitch_capture(&root.join("pitch-l8-19"));
    let v63 = read_snapshot(&root.join("pitch-v63-18/snapshot/records.json")).unwrap();
    let mut expected = v63.records().clone();
    let group = "/project/data/sequences/00039/data/group_modifiers/00000";
    let payload = expected.get_mut(group).unwrap();
    payload.splice(5..6, [1, 0, 0, 0, 0, 0, 0x40]);
    payload[23..27].copy_from_slice(&0x3efeff01_u32.to_le_bytes());
    for id in [3, 17, 39, 50, 55, 69, 78, 86, 96] {
        let k = format!("/project/data/kits/00002/data/presets/01504/data/parameters/{id:05}");
        let value = if id == 50 { 0x3d600000_u32 } else { 0x3d61c387 };
        assert_eq!(
            expected.insert(k, value.to_le_bytes().to_vec()).unwrap(),
            [0; 4]
        );
    }
    assert!(snapshot.records() == &expected);
    let session = round_trip(snapshot);
    let track = session.devices[2].pattern(2).unwrap().track(7).unwrap();
    let first = &track.notes[0];
    assert_eq!((first.pitch, first.velocity, first.len), (72, 63, 8.));
    let src = first.source.as_ref().unwrap();
    assert_eq!(
        (src.velocity_raw, src.duration_ticks),
        (Some(129), Some(1200))
    );
    let modifier = src.event.group_modifier.as_ref().unwrap();
    assert_eq!(modifier.duration_raw, Some(2.));
    assert_eq!(modifier.velocity_raw.unwrap().to_bits(), 0x3efeff01);
    let second = &track.notes[1];
    assert_eq!((second.pitch, second.velocity, second.len), (62, 100, 4.));
}

#[test]
fn studio_reads_saved_projects_without_python_or_a_device() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_digi_roll_studio"))
        .arg("--check-tonverk-reader")
        .env("DRS_TONVERK_PYTHON", "missing-interpreter")
        .env("PATH", "")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}
