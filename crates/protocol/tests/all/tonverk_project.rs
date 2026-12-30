//! Native structural oracle: OS 1.5.1 capture, not an encoder round trip.
//! Controlled native late-page captures and synthetic corruption cases are separate.
use digi_protocol::tonverk_project::{
    EventShape, GridPosition, RawRecord, Snapshot, SrcMachineCandidate,
};

const FIXTURE: &str = include_str!("../fixtures/tonverk-os151-project-v19-structure.json");
const CONTROLLED: [&str; 5] = [
    include_str!("../fixtures/tonverk-os151-controlled/00-baseline.json"),
    include_str!("../fixtures/tonverk-os151-controlled/01-first-note.json"),
    include_str!("../fixtures/tonverk-os151-controlled/02-second-note.json"),
    include_str!("../fixtures/tonverk-os151-controlled/03-length.json"),
    include_str!("../fixtures/tonverk-os151-controlled/04-boundary-notes.json"),
];
const PATTERN_COPY: &str =
    include_str!("../fixtures/tonverk-os151-controlled/05-pattern-copy.json");
const INSTRUMENT_CHANGE: &str =
    include_str!("../fixtures/tonverk-os151-controlled/06-instrument-change.json");
const VELOCITY_CHANGE: &str = include_str!("../fixtures/tonverk-os151-controlled/07-velocity.json");
const DURATION_CHANGE: &str = include_str!("../fixtures/tonverk-os151-controlled/08-duration.json");
const SHARED_CHILD4: &str =
    include_str!("../fixtures/tonverk-os151-controlled/09-shared-child4.json");
const SHARED_CHILD1: &str =
    include_str!("../fixtures/tonverk-os151-controlled/10-shared-child1.json");
const PATTERN_A03: &str = include_str!("../fixtures/tonverk-os151-controlled/11-pattern-a03.json");
const SINGLE_PLAYER: &str =
    include_str!("../fixtures/tonverk-os151-controlled/12-single-player.json");
const PITCH_CHANGE: &str = include_str!("../fixtures/tonverk-os151-controlled/13-pitch.json");

// From 14 onward each fixture isolates one physical track and its sequence.
macro_rules! track_snapshot {
    ($name:literal) => {
        Snapshot::from_json(include_str!(concat!(
            "../fixtures/tonverk-os151-controlled/",
            $name,
            ".json"
        )))
        .unwrap()
    };
}

fn changed_keys(before: &Snapshot, after: &Snapshot) -> Vec<String> {
    before
        .records()
        .keys()
        .chain(after.records().keys())
        .filter(|k| before.records().get(*k) != after.records().get(*k))
        .cloned()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

#[test]
fn tonverk_project_grid_note_keeps_its_pitch_after_default_change() {
    let before = track_snapshot!("14-grid-note");
    let after = track_snapshot!("15-default-note");
    assert_eq!(
        changed_keys(&before, &after),
        ["/project/data/sequences/00039/data/default_note"]
    );
    for (snap, default) in [(&before, 60), (&after, 62)] {
        let inv = snap.inspect();
        let seq = &inv.sequences[0];
        assert_eq!(seq.id, 39);
        assert_eq!(seq.default_note, Some(default));
        assert_eq!(seq.events.len(), 21);
        assert!(seq.event_modifier_ids.is_empty() && seq.group_modifier_ids.is_empty());
        for (id, tick, pitch) in [(0, 0, 72), (20, 240, 60)] {
            let note = seq
                .events
                .iter()
                .find(|e| e.id == id)
                .unwrap()
                .candidate
                .as_ref()
                .unwrap();
            assert_eq!(note.schedule_ticks, tick);
            assert!(
                matches!(note.shape,EventShape::NoteCandidate { explicit_pitch:Some(p), .. } if p==pitch)
            );
        }
    }
}

#[test]
fn tonverk_project_native_c5_to_c6_changes_only_explicit_pitch() {
    let before = Snapshot::from_json(SINGLE_PLAYER).unwrap();
    let after = Snapshot::from_json(PITCH_CHANGE).unwrap();
    let event_key = "/project/data/sequences/00039/data/events/0000000000";
    assert_eq!(before.records().len(), after.records().len());
    for (key, value) in before
        .records()
        .iter()
        .filter(|(k, _)| k.as_str() != event_key)
    {
        assert_eq!(after.records().get(key), Some(value));
    }
    // The edited note's explicit pitch changed; the sequence default did not.
    assert_eq!(
        after.records()["/project/data/sequences/00039/data/default_note"],
        [60]
    );
    for (snapshot, pitch) in [(&before, 60), (&after, 72)] {
        let inv = snapshot.inspect();
        let seq = inv.sequences.iter().find(|s| s.id == 39).unwrap();
        assert_eq!(seq.default_note, Some(60));
        assert!(seq.event_modifier_ids.is_empty() && seq.group_modifier_ids.is_empty());
        assert_eq!(seq.events.len(), 20);
        assert_eq!(seq.ticks.len(), 19);
        let note = seq
            .events
            .iter()
            .find(|e| e.id == 0)
            .unwrap()
            .candidate
            .as_ref()
            .unwrap();
        assert_eq!(
            note.shape,
            EventShape::NoteCandidate {
                duration_ticks: Some(1200),
                explicit_pitch: Some(pitch),
                velocity_raw: Some(129),
            }
        );
        assert_eq!(note.schedule_ticks, 0);
        assert_eq!(note.group_candidate, Some(0));
        assert!(inv.diagnostics.iter().all(|d| matches!(
            d.code.as_str(),
            "missing_mapping_candidate" | "partial_decoder"
        )));
    }
    assert_eq!(
        Snapshot::from_json(&after.to_json().unwrap()).unwrap(),
        after
    );
}

#[test]
fn tonverk_project_native_a03_copy_retains_notes_and_omits_only_empty_tick() {
    let snapshot = Snapshot::from_json(PATTERN_A03).unwrap();
    let inv = snapshot.inspect();
    assert_eq!(inv.patterns.len(), 3);
    assert_eq!(inv.sequences.len(), 3);
    assert_eq!(inv.patterns[2].id, 2);
    assert_eq!(inv.patterns[2].kit_candidate, Some(2));
    assert_eq!(inv.patterns[2].tracks[0].sequence_candidate, Some(39));
    let source = inv.sequences.iter().find(|s| s.id == 23).unwrap();
    let copied = inv.sequences.iter().find(|s| s.id == 39).unwrap();
    assert_eq!(source.events.len(), 20);
    assert_eq!(copied.events.len(), 20);
    assert_eq!(copied.length_ticks, Some(30720));
    assert_eq!(source.ticks.len(), 20);
    assert_eq!(copied.ticks.len(), 19);
    for event in &source.events {
        let other = copied.events.iter().find(|e| e.id == event.id).unwrap();
        assert_eq!(event.candidate, other.candidate);
    }
    for tick in &source.ticks {
        let other = copied
            .ticks
            .iter()
            .find(|t| t.position_ticks == tick.position_ticks);
        if tick.position_ticks == 480 {
            assert_eq!(tick.event_ids, Some(vec![]));
            assert!(other.is_none());
        } else {
            assert_eq!(other.unwrap().event_ids, tick.event_ids);
        }
    }
}

#[test]
fn tonverk_project_native_single_player_selector_preserves_sequences_and_ignores_old_mapping() {
    let before = Snapshot::from_json(PATTERN_A03).unwrap();
    let after = Snapshot::from_json(SINGLE_PLAYER).unwrap();
    assert_eq!(before.records().len(), after.records().len());
    let changed: Vec<_> = before
        .records()
        .iter()
        .filter(|(k, v)| after.records().get(*k) != Some(*v))
        .map(|(k, _)| k.as_str())
        .collect();
    assert_eq!(
        changed,
        vec![
            "/project/data/kits/00002/data/presets/00804/data/parameters/00000",
            "/project/data/kits/00002/data/presets/00808/data/parameters/00002",
            "/project/data/kits/00002/data/presets/00810/data/parameters/00009",
            "/project/data/kits/00002/data/presets/00814/data/parameters/00002",
            "/project/data/patterns/00002/data/tracks/00007",
        ]
    );
    let inv = after.inspect();
    for kit in inv.kits.iter().filter(|k| k.id < 2) {
        assert_eq!(
            kit.src_nodes[0].machine_candidate,
            Some(SrcMachineCandidate::Subtracks)
        );
    }
    let node = &inv.kits.iter().find(|k| k.id == 2).unwrap().src_nodes[0];
    assert_eq!(node.machine_selector_raw, Some(0.0));
    assert_eq!(
        node.machine_candidate,
        Some(SrcMachineCandidate::SinglePlayer)
    );
    assert!(!node.subtracks_candidate);
    assert_eq!(node.mapping_candidate, None);
    // The stale Subtracks selector remains raw but must not become a Single Player mapping.
    assert_eq!(
        after.records()["/project/data/kits/00002/data/presets/00804/data/parameters/00168"],
        [0, 0, 0, 0]
    );
    assert_eq!(inv.patterns[2].tracks[0].sequence_candidate, Some(39));
    assert_eq!(
        Snapshot::from_json(&after.to_json().unwrap()).unwrap(),
        after
    );
}

#[test]
fn tonverk_project_absent_and_unobserved_machine_selectors_remain_unresolved() {
    let key = "/project/data/kits/00002/data/presets/00804/data/parameters/00000";
    for raw in [None, Some("00004040"), Some("0000c07f")] {
        let mut rs: Vec<RawRecord> = serde_json::from_str(SINGLE_PLAYER).unwrap();
        rs.retain(|r| r.key != key);
        if let Some(value) = raw {
            set(&mut rs, key, value);
        }
        let snapshot = Snapshot::from_records(rs).unwrap();
        let inv = snapshot.inspect();
        let node = &inv.kits.iter().find(|k| k.id == 2).unwrap().src_nodes[0];
        assert_eq!(node.machine_candidate, None);
        assert!(!node.subtracks_candidate);
        assert_eq!(node.mapping_candidate, None);
        assert_eq!(
            Snapshot::from_json(&snapshot.to_json().unwrap()).unwrap(),
            snapshot
        );
    }
}

#[test]
fn tonverk_project_native_shared_tick_keeps_child_velocities_independent() {
    let mut before = Snapshot::from_json(DURATION_CHANGE).unwrap();
    for (fixture, changed_id, child1_velocity) in
        [(SHARED_CHILD4, 17, None), (SHARED_CHILD1, 8, Some(2))]
    {
        let snapshot = Snapshot::from_json(fixture).unwrap();
        let changed_key = format!("/project/data/sequences/00023/data/events/{changed_id:010}");
        for (key, value) in before.records().iter().filter(|(k, _)| *k != &changed_key) {
            assert_eq!(snapshot.records().get(key), Some(value));
        }
        let inv = snapshot.inspect();
        let seq = inv.sequences.iter().find(|s| s.id == 23).unwrap();
        assert_eq!(seq.events.len(), 20);
        assert_eq!(seq.default_velocity_raw, Some(201));
        for (id, pitch, velocity) in [(8, 60, child1_velocity), (17, 65, Some(255))] {
            let note = seq
                .events
                .iter()
                .find(|e| e.id == id)
                .unwrap()
                .candidate
                .as_ref()
                .unwrap();
            assert_eq!(
                note.shape,
                EventShape::NoteCandidate {
                    duration_ticks: None,
                    explicit_pitch: Some(pitch),
                    velocity_raw: velocity,
                }
            );
            assert_eq!(note.schedule_ticks, 15360);
            assert_eq!(note.group_candidate, Some(128));
        }
        let shared = seq
            .ticks
            .iter()
            .find(|t| t.position_ticks == 15360)
            .unwrap();
        assert_eq!(shared.event_ids, Some(vec![8, 17]));
        // The previous step-1 duration/velocity override survives both later edits.
        let first = seq
            .events
            .iter()
            .find(|e| e.id == 0)
            .unwrap()
            .candidate
            .as_ref()
            .unwrap();
        assert_eq!(
            first.shape,
            EventShape::NoteCandidate {
                duration_ticks: Some(1200),
                explicit_pitch: Some(60),
                velocity_raw: Some(129),
            }
        );
        assert_eq!(
            Snapshot::from_json(&snapshot.to_json().unwrap()).unwrap(),
            snapshot
        );
        before = snapshot;
    }
}

#[test]
fn tonverk_project_native_empty_tick_added_in_09_never_becomes_a_note() {
    let before = Snapshot::from_json(DURATION_CHANGE).unwrap();
    for fixture in [SHARED_CHILD4, SHARED_CHILD1] {
        let snapshot = Snapshot::from_json(fixture).unwrap();
        let added: Vec<_> = snapshot
            .records()
            .keys()
            .filter(|k| !before.records().contains_key(*k))
            .collect();
        assert_eq!(
            added,
            vec!["/project/data/sequences/00023/data/ticks/0000000480"]
        );
        assert_eq!(snapshot.records()[added[0]], [2, 0]);
        let inv = snapshot.inspect();
        let seq = inv.sequences.iter().find(|s| s.id == 23).unwrap();
        assert_eq!(seq.ticks.len(), 20);
        assert_eq!(seq.events.len(), 20);
        let empty = seq.ticks.iter().find(|t| t.position_ticks == 480).unwrap();
        assert_eq!(empty.event_ids, Some(vec![]));
        assert!(!seq.events.iter().any(|e| e
            .candidate
            .as_ref()
            .is_some_and(|n| n.schedule_ticks == 480)));
        assert!(inv.diagnostics.iter().all(|d| matches!(
            d.code.as_str(),
            "missing_mapping_candidate" | "partial_decoder"
        )));
    }
}

#[test]
fn tonverk_project_native_velocity64_preserves_raw129_without_inventing_a_scale() {
    let before = Snapshot::from_json(INSTRUMENT_CHANGE).unwrap();
    let snapshot = Snapshot::from_json(VELOCITY_CHANGE).unwrap();
    let event_key = "/project/data/sequences/00023/data/events/0000000000";
    assert_eq!(before.records().len(), snapshot.records().len());
    for (key, value) in before
        .records()
        .iter()
        .filter(|(k, _)| k.as_str() != event_key)
    {
        assert_eq!(snapshot.records().get(key), Some(value));
    }
    let inv = snapshot.inspect();
    let seq = inv.sequences.iter().find(|s| s.id == 23).unwrap();
    assert_eq!(seq.default_velocity_raw, Some(201));
    assert_eq!(seq.default_note_duration_ticks, Some(480));
    let note = seq
        .events
        .iter()
        .find(|e| e.id == 0)
        .unwrap()
        .candidate
        .as_ref()
        .unwrap();
    assert_eq!(
        note.shape,
        EventShape::NoteCandidate {
            duration_ticks: None,
            explicit_pitch: Some(60),
            velocity_raw: Some(129),
        }
    );
    assert_eq!(note.schedule_ticks, 0);
    assert_eq!(note.group_candidate, Some(0));
}

#[test]
fn tonverk_project_native_len10_decodes_1200_ticks_without_replacing_default() {
    let before = Snapshot::from_json(VELOCITY_CHANGE).unwrap();
    let snapshot = Snapshot::from_json(DURATION_CHANGE).unwrap();
    let event_key = "/project/data/sequences/00023/data/events/0000000000";
    assert_eq!(before.records().len(), snapshot.records().len());
    for (key, value) in before
        .records()
        .iter()
        .filter(|(k, _)| k.as_str() != event_key)
    {
        assert_eq!(snapshot.records().get(key), Some(value));
    }
    let inv = snapshot.inspect();
    let seq = inv.sequences.iter().find(|s| s.id == 23).unwrap();
    assert_eq!(seq.default_note_duration_ticks, Some(480));
    assert_eq!(seq.default_velocity_raw, Some(201));
    assert_eq!(seq.events.len(), 20);
    assert_eq!(seq.ticks.len(), 19);
    for event in &seq.events {
        let note = event.candidate.as_ref().unwrap();
        let EventShape::NoteCandidate { duration_ticks, .. } = &note.shape else {
            panic!("Expected native note");
        };
        assert_eq!(*duration_ticks, (event.id == 0).then_some(1200));
    }
    let note = seq
        .events
        .iter()
        .find(|e| e.id == 0)
        .unwrap()
        .candidate
        .as_ref()
        .unwrap();
    assert_eq!(
        note.shape,
        EventShape::NoteCandidate {
            duration_ticks: Some(1200),
            explicit_pitch: Some(60),
            velocity_raw: Some(129),
        }
    );
    assert_eq!(note.schedule_ticks, 0);
    assert_eq!(note.group_candidate, Some(0));
    assert!(inv.diagnostics.iter().all(|d| matches!(
        d.code.as_str(),
        "missing_mapping_candidate" | "partial_decoder"
    )));
    assert_eq!(
        Snapshot::from_json(&snapshot.to_json().unwrap()).unwrap(),
        snapshot
    );
}

#[test]
fn tonverk_project_invalid_duration_options_varints_and_truncations_stay_opaque() {
    let native = "020201b009013c0181010000";
    let malformed = (0..native.len())
        .step_by(2)
        .map(|n| native[..n].to_owned())
        .chain([
            "020202b009013c0181010000".into(),       // unknown option tag
            "020201b08000013c0181010000".into(),     // noncanonical duration
            "0202018080808010013c0181010000".into(), // u32 overflow
            format!("{native}00"),                   // trailing bytes
        ]);
    for bad in malformed {
        let mut rs: Vec<RawRecord> = serde_json::from_str(DURATION_CHANGE).unwrap();
        set(
            &mut rs,
            "/project/data/sequences/00023/data/events/0000000000",
            &bad,
        );
        let snapshot = Snapshot::from_records(rs).unwrap();
        let inv = snapshot.inspect();
        let seq = inv.sequences.iter().find(|s| s.id == 23).unwrap();
        assert!(
            seq.events
                .iter()
                .find(|e| e.id == 0)
                .unwrap()
                .candidate
                .is_none(),
            "{bad}"
        );
        assert_eq!(
            Snapshot::from_json(&snapshot.to_json().unwrap()).unwrap(),
            snapshot
        );
    }
    let mut rs: Vec<RawRecord> = serde_json::from_str(DURATION_CHANGE).unwrap();
    set(
        &mut rs,
        "/project/data/sequences/00023/data/default_note_duration",
        "00",
    );
    let inv = Snapshot::from_records(rs).unwrap().inspect();
    assert_eq!(
        inv.sequences
            .iter()
            .find(|s| s.id == 23)
            .unwrap()
            .default_note_duration_ticks,
        None
    );
}

#[test]
fn tonverk_project_native_pattern_copy_has_separate_track8_sequences_and_kits() {
    let snapshot = Snapshot::from_json(PATTERN_COPY).unwrap();
    let inv = snapshot.inspect();
    assert_eq!(inv.patterns.len(), 2);
    assert_eq!(inv.sequences.len(), 2);
    assert_eq!(inv.kits.len(), 2);
    for (index, sequence) in [(0, 7), (1, 23)] {
        let pattern = &inv.patterns[index];
        assert_eq!(pattern.id, index as u32);
        assert_eq!(pattern.kit_candidate, Some(index as u32));
        assert_eq!(pattern.tracks.len(), 1);
        assert_eq!(pattern.tracks[0].physical_index, 7);
        assert_eq!(pattern.tracks[0].sequence_candidate, Some(sequence));
        let seq = &inv.sequences[index];
        assert_eq!(seq.id, u32::from(sequence));
        assert_eq!(seq.length_ticks, Some(30720));
        assert_eq!(seq.events.len(), 20);
        assert_eq!(seq.ticks.len(), 19);
        let kit = &inv.kits[index];
        assert_eq!(kit.id, index as u32);
        assert_eq!(kit.src_nodes.len(), 1);
        assert_eq!(kit.src_nodes[0].physical_track_candidate, 8);
        assert_eq!(kit.src_nodes[0].mapping_candidate, Some(4));
    }
    // Native copy preserved every track 8 event/tick byte under the new sequence id.
    for (key, value) in snapshot.records().iter().filter(|(k, _)| {
        k.starts_with("/project/data/sequences/00007/data/events/")
            || k.starts_with("/project/data/sequences/00007/data/ticks/")
    }) {
        let copied_key = key.replacen("/sequences/00007/", "/sequences/00023/", 1);
        assert_eq!(snapshot.records().get(&copied_key), Some(value));
    }
    assert!(inv.diagnostics.iter().all(|d| matches!(
        d.code.as_str(),
        "missing_mapping_candidate" | "partial_decoder"
    )));
}

#[test]
fn tonverk_project_native_instrument_change_is_scoped_to_copied_kit_and_allows_zero() {
    let before = Snapshot::from_json(PATTERN_COPY).unwrap();
    let after = Snapshot::from_json(INSTRUMENT_CHANGE).unwrap();
    let changed_key = "/project/data/kits/00001/data/presets/00804/data/parameters/00168";
    // Fixtures omit added personal mapping/sample bodies. The retained structure
    // has exactly one change, leaving both patterns and all sequencer bytes intact.
    assert_eq!(before.records().len(), after.records().len());
    for (key, value) in before.records() {
        if key == changed_key {
            assert_eq!(value, &[0, 0, 128, 64]); // f32 4.0
            assert_eq!(after.records()[key], [0, 0, 0, 0]); // f32 0.0, valid mapping id
        } else {
            assert_eq!(after.records().get(key), Some(value));
        }
    }
    let inv = after.inspect();
    assert_eq!(inv.kits[0].src_nodes[0].mapping_candidate, Some(4));
    assert_eq!(inv.kits[1].src_nodes[0].mapping_candidate, Some(0));
    for kit in &inv.kits {
        assert_eq!(kit.src_nodes[0].machine_selector_raw, Some(2.0));
        assert!(kit.src_nodes[0].subtracks_candidate);
    }
    assert_eq!(
        Snapshot::from_json(&after.to_json().unwrap()).unwrap(),
        after
    );
}

#[test]
fn tonverk_project_controlled_native_checkpoints_retain_track8_sequence() {
    // Hardware oracle: successive user saves on A01, not generated records.
    for (index, (events, ticks, length)) in [
        (0, 0, 3840),
        (1, 1, 3840),
        (2, 2, 3840),
        (16, 16, 30720),
        (20, 19, 30720),
    ]
    .into_iter()
    .enumerate()
    {
        let snapshot = Snapshot::from_json(CONTROLLED[index]).unwrap();
        let inv = snapshot.inspect();
        assert_eq!(inv.patterns.len(), 1);
        assert_eq!(inv.patterns[0].id, 0);
        assert_eq!(inv.patterns[0].length_ticks, Some(3840));
        assert_eq!(inv.patterns[0].tracks.len(), 1);
        assert_eq!(inv.patterns[0].tracks[0].physical_index, 7);
        assert_eq!(inv.patterns[0].tracks[0].sequence_candidate, Some(7));
        assert_eq!(inv.sequences.len(), 1);
        let seq = &inv.sequences[0];
        assert_eq!(seq.id, 7);
        assert_eq!(seq.length_ticks, Some(length));
        assert_eq!(seq.events.len(), events);
        assert_eq!(seq.ticks.len(), ticks);
        assert!(seq.events.iter().all(|e| e.candidate.is_some()));
        assert_eq!(inv.diagnostics.len(), 1);
        assert_eq!(inv.diagnostics[0].code, "partial_decoder");
        assert_eq!(
            Snapshot::from_json(&snapshot.to_json().unwrap()).unwrap(),
            snapshot
        );
    }
}

#[test]
fn tonverk_project_controlled_native_autocopy_keeps_the_two_child_pitches() {
    let inv = Snapshot::from_json(CONTROLLED[3]).unwrap().inspect();
    let seq = &inv.sequences[0];
    // Extending the captured 32-step track to 256 copied the two notes eight times.
    for copy in 0..8u32 {
        for (offset, pitch) in [(0, 60), (1, 62)] {
            let id = copy * 2 + offset;
            let step = copy * 32 + offset;
            let event = seq.events.iter().find(|e| e.id == id).unwrap();
            let note = event.candidate.as_ref().unwrap();
            assert_eq!(
                note.shape,
                EventShape::NoteCandidate {
                    duration_ticks: None,
                    explicit_pitch: Some(pitch),
                    velocity_raw: None,
                }
            );
            assert_eq!(note.schedule_ticks, step * 120);
            assert_eq!(note.group_candidate, Some(step));
            let tick = seq
                .ticks
                .iter()
                .find(|t| t.position_ticks == step * 120)
                .unwrap();
            assert_eq!(tick.event_ids, Some(vec![id]));
        }
    }
}

#[test]
fn tonverk_project_controlled_native_steps_128_129_255_256_share_parent_sequence() {
    let before = Snapshot::from_json(CONTROLLED[3]).unwrap();
    let snapshot = Snapshot::from_json(CONTROLLED[4]).unwrap();
    let inv = snapshot.inspect();
    let seq = &inv.sequences[0];
    // User-entered subtracks 3/4/5/6; expected ticks are measured from native saves.
    for (id, step, pitch, ticks) in [
        (16, 128, 64, 15240),
        (17, 129, 65, 15360),
        (18, 255, 67, 30480),
        (19, 256, 69, 30600),
    ] {
        let note = seq
            .events
            .iter()
            .find(|e| e.id == id)
            .unwrap()
            .candidate
            .as_ref()
            .unwrap();
        assert_eq!(
            note.shape,
            EventShape::NoteCandidate {
                duration_ticks: None,
                explicit_pitch: Some(pitch),
                velocity_raw: None,
            }
        );
        assert_eq!(note.schedule_ticks, ticks);
        assert_eq!(note.group_candidate, Some(step - 1));
        let grid = GridPosition::from_ticks(ticks, 120).unwrap();
        assert_eq!(grid.step_index + 1, step);
        assert_eq!(grid.remainder_ticks, 0);
        assert!(ticks < seq.length_ticks.unwrap());
    }
    // Step 129 holds both the autocopied subtrack 1 and the new subtrack 4 note.
    let shared = seq
        .ticks
        .iter()
        .find(|t| t.position_ticks == 15360)
        .unwrap();
    assert_eq!(shared.event_ids, Some(vec![8, 17]));
    for (key, value) in before
        .records()
        .iter()
        .filter(|(k, _)| k.contains("/events/"))
    {
        assert_eq!(snapshot.records().get(key), Some(value));
    }
}

fn records() -> Vec<RawRecord> {
    serde_json::from_str(FIXTURE).unwrap()
}
fn set(records: &mut Vec<RawRecord>, key: &str, value_hex: &str) {
    records.retain(|r| r.key != key);
    records.push(RawRecord {
        key: key.into(),
        value_hex: value_hex.into(),
    });
}
fn text_hex(text: &str) -> String {
    text.bytes().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn tonverk_project_native_capture_keeps_all_51_events_and_the_boundary_event() {
    let snapshot = Snapshot::from_json(FIXTURE).unwrap();
    let inventory = snapshot.inspect();
    assert_eq!(inventory.record_count, 455);
    assert_eq!(inventory.schema.as_deref(), Some("ProjectV19"));
    assert_eq!(inventory.patterns.len(), 1);
    assert_eq!(inventory.patterns[0].length_ticks, Some(3840));
    assert_eq!(inventory.patterns[0].kit_candidate, Some(0));
    assert_eq!(inventory.patterns[0].tracks.len(), 16);
    for (i, t) in inventory.patterns[0].tracks.iter().enumerate() {
        assert_eq!(t.physical_index, i as u32);
        assert_eq!(t.sequence_candidate, Some(i as u16));
    }
    assert_eq!(inventory.sequences.len(), 16);
    assert_eq!(
        inventory
            .sequences
            .iter()
            .map(|s| s.events.len())
            .sum::<usize>(),
        51
    );
    assert_eq!(
        inventory
            .sequences
            .iter()
            .map(|s| s.ticks.len())
            .sum::<usize>(),
        32
    );
    assert!(inventory
        .sequences
        .iter()
        .flat_map(|s| &s.events)
        .all(|e| e.candidate.is_some()));
    assert!(inventory
        .sequences
        .iter()
        .all(|s| s.default_velocity_raw == Some(201)));
    let late = &inventory.sequences[1];
    assert_eq!(late.length_ticks, Some(15360));
    assert_eq!(
        late.events[2].candidate.as_ref().unwrap().schedule_ticks,
        15360
    );
    assert_eq!(
        late.events[2].candidate.as_ref().unwrap().group_candidate,
        Some(128)
    );
    assert_eq!(late.ticks[2].event_ids, Some(vec![2]));
    assert_eq!(
        inventory
            .diagnostics
            .iter()
            .filter(|d| d.code == "outside_sequence_length")
            .count(),
        1
    );
    assert!(!inventory.diagnostics.iter().any(|d| matches!(
        d.code.as_str(),
        "opaque_event" | "opaque_tick" | "schedule_mismatch" | "event_reference_count"
    )));
}

#[test]
fn tonverk_project_default_note_rejects_malformed_or_missing_values() {
    let key = "/project/data/sequences/00002/data/default_note";
    let mut rs = records();
    rs.retain(|r| r.key != key);
    let missing = Snapshot::from_records(rs.clone()).unwrap().inspect();
    assert_eq!(missing.sequences[2].default_note, None);
    for invalid in ["", "80", "3c00"] {
        set(&mut rs, key, invalid);
        let snapshot = Snapshot::from_records(rs.clone()).unwrap();
        let inv = snapshot.inspect();
        assert_eq!(inv.sequences[2].default_note, None);
        assert!(inv
            .diagnostics
            .iter()
            .any(|d| d.key == key && d.code == "invalid_scalar"));
        assert_eq!(
            Snapshot::from_json(&snapshot.to_json().unwrap()).unwrap(),
            snapshot
        );
    }
}

#[test]
fn tonverk_project_event_candidates_do_not_invent_pitch_or_scale_velocity() {
    let inv = Snapshot::from_json(FIXTURE).unwrap().inspect();
    let e = inv.sequences[0]
        .events
        .iter()
        .find(|e| e.id == 27)
        .unwrap()
        .candidate
        .as_ref()
        .unwrap();
    assert_eq!(
        e.shape,
        EventShape::NoteCandidate {
            duration_ticks: None,
            explicit_pitch: Some(64),
            velocity_raw: Some(172)
        }
    );
    let lock = inv.sequences[0]
        .events
        .iter()
        .find(|e| e.id == 77)
        .unwrap()
        .candidate
        .as_ref()
        .unwrap();
    assert_eq!(lock.shape, EventShape::LockOnlyCandidate);
    assert_eq!(lock.schedule_ticks, 720);
    assert_eq!(inv.sequences[1].group_modifier_ids, [0, 64, 128]);
    assert_eq!(inv.sequences[2].default_note, Some(60));
    assert_eq!(inv.sequences[2].event_modifier_ids, [2, 3, 4]);
    for e in &inv.sequences[2].events {
        assert_eq!(
            e.candidate.as_ref().unwrap().shape,
            EventShape::NoteCandidate {
                duration_ticks: None,
                explicit_pitch: None,
                velocity_raw: None
            }
        );
    }
    // The diagnostic kit is present but sequence 7 really has no events.
    assert!(inv.sequences[7].events.is_empty());
    let parent = &inv.kits[0].src_nodes[0];
    assert_eq!(parent.physical_track_candidate, 8);
    assert_eq!(parent.machine_selector_raw, Some(2.0));
    assert_eq!(parent.mapping_candidate, Some(4));
    assert!(parent.subtracks_candidate);
    // The curated fixture deliberately omits personal mapping and asset data.
    assert!(inv
        .diagnostics
        .iter()
        .any(|d| d.code == "missing_mapping_candidate"));
}

#[test]
fn tonverk_project_raw_roundtrip_retains_unknown_records_and_modifiers() {
    let mut rs = records();
    set(&mut rs, "/project/future/opaque", "00ff8000deadbeef");
    let snapshot = Snapshot::from_records(rs).unwrap();
    let before = snapshot.records().clone();
    snapshot.inspect();
    assert_eq!(&before, snapshot.records());
    let reopened = Snapshot::from_json(&snapshot.to_json().unwrap()).unwrap();
    assert_eq!(reopened, snapshot);
    assert_eq!(
        reopened.records()["/project/future/opaque"],
        [0, 255, 128, 0, 222, 173, 190, 239]
    );
    assert!(reopened
        .records()
        .contains_key("/project/data/sequences/00002/data/event_modifiers/0000000002"));
}

#[test]
fn tonverk_project_unknown_versions_are_preserved_without_decoding() {
    let mut rs = records();
    set(&mut rs, "/project/tag", &text_hex("ProjectV20"));
    let snapshot = Snapshot::from_records(rs).unwrap();
    let inv = snapshot.inspect();
    assert!(!inv.observed_v19_subset);
    assert!(inv.patterns.is_empty() && inv.sequences.is_empty() && inv.kits.is_empty());
    assert_eq!(inv.diagnostics[0].code, "unsupported_schema");
    assert_eq!(
        Snapshot::from_json(&snapshot.to_json().unwrap()).unwrap(),
        snapshot
    );

    let mut rs = records();
    for (key, tag) in [
        ("/project/data/patterns/00000/tag", "PatternV3"),
        ("/project/data/sequences/00000/tag", "SequenceV4"),
        (
            "/project/data/kits/00000/data/presets/00804/tag",
            "NodePresetV4",
        ),
    ] {
        set(&mut rs, key, &text_hex(tag));
    }
    let inv = Snapshot::from_records(rs).unwrap().inspect();
    assert!(inv.patterns[0].tracks.is_empty());
    assert!(inv.sequences[0].events.is_empty());
    assert!(inv.kits[0].src_nodes.is_empty());
    assert_eq!(
        inv.diagnostics
            .iter()
            .filter(|d| d.code == "unsupported_tag")
            .count(),
        3
    );
}

#[test]
fn tonverk_project_corrupt_tick_counts_varints_and_event_tails_stay_opaque() {
    for bad in [
        "",
        "03",
        "028000",
        "02ffffffff0f",
        "02018080808010",
        "02010000",
    ] {
        let mut rs = records();
        set(
            &mut rs,
            "/project/data/sequences/00001/data/ticks/0000000000",
            bad,
        );
        let snapshot = Snapshot::from_records(rs).unwrap();
        let inv = snapshot.inspect();
        assert!(inv.sequences[1].ticks[0].event_ids.is_none(), "{bad}");
        assert!(inv.diagnostics.iter().any(|d| d.code == "opaque_tick"));
        assert_eq!(
            Snapshot::from_json(&snapshot.to_json().unwrap()).unwrap(),
            snapshot
        );
    }
    let native = "020200013c00010000";
    for bad in (0..native.len())
        .step_by(2)
        .map(|n| native[..n].to_owned())
        .chain([
            format!("{native}00"),
            "020201013c00010000".into(),
            "020200023c00010000".into(),
            "02020001ff00010000".into(),
            "02030000".into(),
        ])
    {
        let mut rs = records();
        set(
            &mut rs,
            "/project/data/sequences/00001/data/events/0000000000",
            &bad,
        );
        let inv = Snapshot::from_records(rs).unwrap().inspect();
        assert!(inv.sequences[1].events[0].candidate.is_none(), "{bad}");
    }
}

#[test]
fn tonverk_project_reference_errors_never_repair_or_drop_events() {
    let mut rs = records();
    // Two references to id 0, one dangling id 99, and a disagreeing schedule.
    set(
        &mut rs,
        "/project/data/sequences/00001/data/ticks/0000000000",
        "0203000063",
    );
    set(
        &mut rs,
        "/project/data/sequences/00001/data/events/0000000000",
        "020200013c00010001",
    );
    let inv = Snapshot::from_records(rs).unwrap().inspect();
    assert_eq!(inv.sequences[1].events.len(), 3);
    assert_eq!(inv.sequences[1].ticks[0].event_ids, Some(vec![0, 0, 99]));
    for code in [
        "missing_event",
        "event_reference_count",
        "schedule_mismatch",
    ] {
        assert!(inv.diagnostics.iter().any(|d| d.code == code), "{code}");
    }
}

#[test]
fn tonverk_project_invalid_parameters_and_tracks_do_not_become_associations() {
    let mut rs = records();
    set(
        &mut rs,
        "/project/data/kits/00000/data/presets/00804/data/parameters/00000",
        "0000c07f",
    ); // NaN
    set(
        &mut rs,
        "/project/data/patterns/00000/data/tracks/00007",
        "0207",
    );
    let inv = Snapshot::from_records(rs).unwrap().inspect();
    assert_eq!(inv.kits[0].src_nodes[0].machine_selector_raw, None);
    assert_eq!(inv.kits[0].src_nodes[0].mapping_candidate, None);
    assert!(!inv.kits[0].src_nodes[0].subtracks_candidate);
    assert_eq!(inv.patterns[0].tracks[7].sequence_candidate, None);
    assert!(inv.diagnostics.iter().any(|d| d.code == "opaque_track"));
}

#[test]
fn tonverk_project_rejects_duplicate_keys_invalid_hex_and_unknown_json_fields() {
    let mut rs = records();
    rs.push(rs[0].clone());
    assert!(Snapshot::from_records(rs)
        .unwrap_err()
        .contains("Duplicate"));
    for value in ["0", "gg", "é", "00 1"] {
        assert!(Snapshot::from_records(vec![RawRecord {
            key: "/x".into(),
            value_hex: value.into()
        }])
        .is_err());
    }
    assert!(
        Snapshot::from_json(r#"[{"key":"/x","value_hex":"00","extra":"must not disappear"}]"#)
            .is_err()
    );
}

#[test]
fn tonverk_project_synthetic_256_step_positions_keep_ticks_and_fractional_remainders() {
    // Independently hand-constructed compact records, NOT hardware acceptance.
    let mut rs = vec![
        RawRecord {
            key: "/project/tag".into(),
            value_hex: text_hex("ProjectV19"),
        },
        RawRecord {
            key: "/project/data/sequences/00000/tag".into(),
            value_hex: text_hex("SequenceV3"),
        },
        RawRecord {
            key: "/project/data/sequences/00000/data/length".into(),
            value_hex: "00780000".into(),
        },
    ];
    for (id, tick, schedule) in [
        (0, 15240, "8877"),
        (1, 15360, "8078"),
        (2, 30480, "90ee01"),
        (3, 30600, "88ef01"),
        (4, 30601, "89ef01"),
    ] {
        set(
            &mut rs,
            &format!("/project/data/sequences/00000/data/events/{id:010}"),
            &format!("020200013c000100{schedule}"),
        );
        set(
            &mut rs,
            &format!("/project/data/sequences/00000/data/ticks/{tick:010}"),
            &format!("0201{id:02x}"),
        );
    }
    let snapshot = Snapshot::from_records(rs).unwrap();
    let inv = snapshot.inspect();
    let seq = &inv.sequences[0];
    assert_eq!(seq.length_ticks, Some(30720));
    assert_eq!(seq.events.len(), 5);
    let grid: Vec<_> = seq
        .ticks
        .iter()
        .map(|t| GridPosition::from_ticks(t.position_ticks, 120).unwrap())
        .collect();
    assert_eq!(
        grid.iter().map(|p| p.step_index).collect::<Vec<_>>(),
        [127, 128, 254, 255, 255]
    );
    assert_eq!(grid[4].remainder_ticks, 1);
    assert!(!inv
        .diagnostics
        .iter()
        .any(|d| d.code == "outside_sequence_length" || d.code == "schedule_mismatch"));
    assert!(GridPosition::from_ticks(120, 0).is_err());
    assert_eq!(
        Snapshot::from_json(&snapshot.to_json().unwrap()).unwrap(),
        snapshot
    );
}

#[test]
fn tonverk_project_sample_paths_are_only_strings_never_filesystem_access() {
    let mut rs = records();
    set(
        &mut rs,
        "/project/data/samples/0000000001",
        "02062e2e2f782e79",
    ); // ../x.y
    set(&mut rs, "/project/data/samples/0000000002", "02016100"); // trailing byte
    let inv = Snapshot::from_records(rs).unwrap().inspect();
    assert_eq!(inv.samples[0].path.as_deref(), Some("../x.y"));
    assert_eq!(inv.samples[1].path, None);
    assert!(inv.diagnostics.iter().any(|d| d.code == "opaque_sample"));
}

#[test]
fn tonverk_project_lock_trig_and_note_use_same_pan_record_without_changing_type() {
    let grid = track_snapshot!("15-default-note");
    let bare = track_snapshot!("16-lock");
    let locked = track_snapshot!("17-lock-pan");
    let both = track_snapshot!("18-note-pan");
    let group3 = "/project/data/sequences/00039/data/group_modifiers/00003";
    let group2 = "/project/data/sequences/00039/data/group_modifiers/00002";
    assert_eq!(
        changed_keys(&grid, &bare),
        [
            "/project/data/sequences/00039/data/events/0000000021",
            "/project/data/sequences/00039/data/ticks/0000000360"
        ]
    );
    assert_eq!(changed_keys(&bare, &locked), [group3]);
    assert_eq!(changed_keys(&locked, &both), [group2]);
    assert_eq!(both.records()[group3], both.records()[group2]);
    for (snapshot, groups) in [(&bare, &[][..]), (&locked, &[3][..]), (&both, &[2, 3][..])] {
        let inv = snapshot.inspect();
        let seq = &inv.sequences[0];
        assert_eq!(seq.events.len(), 22);
        let lock = seq.events[21].candidate.as_ref().unwrap();
        assert_eq!(lock.shape, EventShape::LockOnlyCandidate);
        assert_eq!((lock.schedule_ticks, lock.group_candidate), (360, Some(3)));
        assert!(matches!(
            seq.events[20].candidate.as_ref().unwrap().shape,
            EventShape::NoteCandidate { .. }
        ));
        assert_eq!(seq.group_modifier_ids, groups);
        assert_eq!(seq.group_pan_candidates.len(), groups.len());
        for (pan, id) in seq.group_pan_candidates.iter().zip(groups) {
            assert_eq!(pan.group, *id);
            assert_eq!(pan.raw_value.to_bits(), 0x3f418306);
        }
    }
}

#[test]
fn tonverk_project_unknown_or_malformed_pan_stays_opaque() {
    let mut rs: Vec<RawRecord> =
        serde_json::from_str(&track_snapshot!("17-lock-pan").to_json().unwrap()).unwrap();
    let key = "/project/data/sequences/00039/data/group_modifiers/00003";
    let prefix = "02000000000000000000000000000001a40601260000";
    for tail in ["068341", "0683413f00", "0000c07f", "0000807f", "00000040"] {
        set(&mut rs, key, &format!("{prefix}{tail}"));
        let snap = Snapshot::from_records(rs.clone()).unwrap();
        let inv = snap.inspect();
        assert_eq!(inv.sequences[0].group_modifier_ids, [3]);
        assert!(inv.sequences[0].group_pan_candidates.is_empty());
        assert_eq!(Snapshot::from_json(&snap.to_json().unwrap()).unwrap(), snap);
    }
    assert!(Snapshot::from_json(FIXTURE)
        .unwrap()
        .inspect()
        .sequences
        .iter()
        .all(|s| s.group_pan_candidates.is_empty()));
}

#[test]
fn tonverk_project_microtiming_moves_the_tick_but_keeps_the_group_and_lock() {
    let before = track_snapshot!("18-note-pan");
    let after = track_snapshot!("19-microtiming");
    assert_eq!(
        changed_keys(&before, &after),
        [
            "/project/data/sequences/00039/data/events/0000000020",
            "/project/data/sequences/00039/data/ticks/0000000240",
            "/project/data/sequences/00039/data/ticks/0000000245",
        ]
    );
    let inv = after.inspect();
    let seq = &inv.sequences[0];
    let moved = seq.events[20].candidate.as_ref().unwrap();
    assert_eq!(moved.group_candidate, Some(2));
    assert_eq!(moved.schedule_ticks, 245);
    assert_eq!(seq.ticks[2].position_ticks, 240);
    assert_eq!(seq.ticks[2].event_ids, Some(vec![]));
    assert_eq!(seq.ticks[3].position_ticks, 245);
    assert_eq!(seq.ticks[3].event_ids, Some(vec![20]));
    assert_eq!(seq.group_pan_candidates[0].group, 2);
    assert_eq!(
        GridPosition::from_ticks(245, 120).unwrap(),
        GridPosition {
            step_index: 2,
            remainder_ticks: 5
        }
    );
}

#[test]
fn tonverk_project_half_speed_leaves_ticks_and_step_spacing_intact() {
    let normal = track_snapshot!("19-microtiming");
    let half = track_snapshot!("20-half-speed");
    let note = track_snapshot!("21-new-default");
    let key = "/project/data/patterns/00002/data/tracks/00007";
    assert_eq!(changed_keys(&normal, &half), [key]);
    let mut expected = normal.records()[key].clone();
    assert_eq!(expected[2], 1);
    expected[2] = 2;
    assert_eq!(half.records()[key], expected);
    for (snap, speed) in [(&normal, 1.0), (&half, 0.5), (&note, 0.5)] {
        let inv = snap.inspect();
        let track = &inv.patterns[0].tracks[0];
        assert_eq!(track.speed_candidate, Some(speed));
        assert_eq!(track.sequence_candidate, Some(39));
        assert_eq!(inv.sequences[0].length_ticks, Some(30720));
        assert_eq!(
            inv.sequences[0].events[20]
                .candidate
                .as_ref()
                .unwrap()
                .schedule_ticks,
            245
        );
    }
    assert_eq!(
        changed_keys(&half, &note),
        [
            "/project/data/sequences/00039/data/events/0000000022",
            "/project/data/sequences/00039/data/ticks/0000000480"
        ]
    );
    let inv = note.inspect();
    let seq = &inv.sequences[0];
    assert_eq!(seq.default_note, Some(62));
    assert_eq!(seq.default_velocity_raw, Some(201));
    let event = seq.events[22].candidate.as_ref().unwrap();
    assert_eq!(event.schedule_ticks, 480);
    assert_eq!(event.group_candidate, Some(4));
    assert_eq!(
        event.shape,
        EventShape::NoteCandidate {
            explicit_pitch: Some(62),
            velocity_raw: None,
            duration_ticks: None
        }
    );
    let mut rs: Vec<RawRecord> = serde_json::from_str(&half.to_json().unwrap()).unwrap();
    rs.iter_mut()
        .find(|r| r.key == key)
        .unwrap()
        .value_hex
        .replace_range(4..6, "ff");
    let bad = Snapshot::from_records(rs).unwrap().inspect();
    assert!(bad.patterns[0].tracks[0].speed_candidate.is_none());
    assert!(bad.diagnostics.iter().any(|d| d.code == "opaque_track"));
}

#[test]
fn tonverk_project_single_player_velocity_and_length_live_on_the_group() {
    let plain = track_snapshot!("21-new-default");
    let vel = track_snapshot!("22-group-velocity");
    let len = track_snapshot!("23-length128");
    let key = "/project/data/sequences/00039/data/group_modifiers/00004";
    assert_eq!(changed_keys(&plain, &vel), [key]);
    assert_eq!(changed_keys(&vel, &len), [key]);
    for (snap, duration) in [(&vel, None), (&len, Some(32.0))] {
        let inv = snap.inspect();
        let seq = &inv.sequences[0];
        assert_eq!(seq.group_note_candidates.len(), 1);
        let group = &seq.group_note_candidates[0];
        assert_eq!(group.group, 4);
        assert_eq!(group.duration_raw, duration);
        assert_eq!(group.velocity_raw.unwrap().to_bits(), 0x3f008082);
        assert_eq!(seq.group_pan_candidates.len(), 2);
        assert_eq!(
            seq.events[22].candidate.as_ref().unwrap().group_candidate,
            Some(4)
        );
    }
}

#[test]
fn tonverk_project_unsupported_group_shapes_stay_opaque() {
    let snap = track_snapshot!("23-length128");
    let key = "/project/data/sequences/00039/data/group_modifiers/00004";
    let mut rows: Vec<RawRecord> = serde_json::from_str(&snap.to_json().unwrap()).unwrap();
    let raw = rows
        .iter()
        .find(|r| r.key == key)
        .unwrap()
        .value_hex
        .clone();
    for invalid in [
        raw[..raw.len() - 2].to_owned(),
        format!("{raw}00"),
        raw.replacen("010000", "030000", 1),
        raw.replace("00000042", "0000c07f"),
        raw.replace("8280003f", "0000807f"),
        raw.replace("8280003f", "00000040"),
    ] {
        set(&mut rows, key, &invalid);
        let s = Snapshot::from_records(rows.clone()).unwrap();
        let inv = s.inspect();
        assert_eq!(inv.sequences[0].group_modifier_ids, [2, 3, 4]);
        assert!(inv.sequences[0].group_note_candidates.is_empty());
        assert_eq!(Snapshot::from_json(&s.to_json().unwrap()).unwrap(), s);
    }
}

#[test]
fn tonverk_project_single_player_edits_separate_group_overrides_from_explicit_pitch() {
    let max = track_snapshot!("23-length128");
    let velocity = track_snapshot!("24-velocity-check");
    let length = track_snapshot!("25-length10");
    let pitch = track_snapshot!("26-note-g5");
    let key = "/project/data/sequences/00039/data/group_modifiers/00004";
    assert_eq!(changed_keys(&max, &velocity), [key]);
    assert_eq!(changed_keys(&velocity, &length), [key]);
    assert_eq!(
        changed_keys(&length, &pitch),
        ["/project/data/sequences/00039/data/events/0000000022"]
    );
    for (source, len, note) in [(&velocity, 32.0, 62), (&length, 2.5, 62), (&pitch, 2.5, 67)] {
        let inv = source.inspect();
        let seq = &inv.sequences[0];
        let group = &seq.group_note_candidates[0];
        assert_eq!(group.group, 4);
        assert_eq!(group.duration_raw, Some(len));
        assert_eq!(group.velocity_raw.unwrap().to_bits(), 0x3efeff01);
        let event = seq.events[22].candidate.as_ref().unwrap();
        assert_eq!(seq.default_note, Some(62));
        assert_eq!(event.group_candidate, Some(4));
        assert_eq!(
            event.shape,
            EventShape::NoteCandidate {
                explicit_pitch: Some(note),
                duration_ticks: None,
                velocity_raw: None
            }
        );
    }
}

#[test]
fn tonverk_project_multi_player_ignores_stale_subtracks_mapping() {
    let single = track_snapshot!("26-note-g5");
    let multi = track_snapshot!("27-multi-player");
    let parameter = "/project/data/kits/00002/data/presets/00804/data/parameters/00086";
    assert_eq!(
        changed_keys(&single, &multi),
        [
            "/project/data/kits/00002/data/presets/00804/data/parameters/00000",
            parameter
        ]
    );
    let inv = multi.inspect();
    let node = &inv.kits[0].src_nodes[0];
    assert_eq!(
        node.machine_candidate,
        Some(SrcMachineCandidate::MultiPlayer)
    );
    assert!(!node.subtracks_candidate);
    assert_eq!(node.mapping_candidate, Some(3));
    assert_eq!(
        multi.records()["/project/data/kits/00002/data/presets/00804/data/parameters/00168"],
        [0; 4]
    );
    let mut rs: Vec<RawRecord> = serde_json::from_str(&multi.to_json().unwrap()).unwrap();
    rs.retain(|r| r.key != parameter);
    for raw in [None, Some("000080bf"), Some("0000003f"), Some("0000c07f")] {
        if let Some(value) = raw {
            set(&mut rs, parameter, value);
        }
        let inventory = Snapshot::from_records(rs.clone()).unwrap().inspect();
        assert_eq!(inventory.kits[0].src_nodes[0].mapping_candidate, None);
    }
}

#[test]
fn tonverk_project_changing_multi_instrument_changes_only_active_mapping_in_subset() {
    let first = track_snapshot!("27-multi-player");
    let second = track_snapshot!("28-multi-change");
    assert_eq!(
        changed_keys(&first, &second),
        ["/project/data/kits/00002/data/presets/00804/data/parameters/00086"]
    );
    let inv = second.inspect();
    let src = &inv.kits[0].src_nodes[0];
    assert_eq!(
        src.machine_candidate,
        Some(SrcMachineCandidate::MultiPlayer)
    );
    assert_eq!(src.mapping_candidate, Some(5));
    assert_eq!(
        inv.sequences[0].group_note_candidates[0]
            .velocity_raw
            .unwrap()
            .to_bits(),
        0x3efeff01
    );
}

#[test]
fn tonverk_project_native_all_eight_children_share_the_parent_sequence() {
    let seven = track_snapshot!("29-child7");
    let eight = track_snapshot!("30-child8");
    let velocity = track_snapshot!("31-child-velocity");
    assert_eq!(
        changed_keys(&seven, &eight),
        [
            "/project/data/sequences/00023/data/events/0000000021",
            "/project/data/sequences/00023/data/ticks/0000000840"
        ]
    );
    assert_eq!(
        changed_keys(&eight, &velocity),
        ["/project/data/sequences/00023/data/events/0000000020"]
    );
    let inv = velocity.inspect();
    let node = &inv.kits[0].src_nodes[0];
    assert_eq!(node.machine_candidate, Some(SrcMachineCandidate::Subtracks));
    assert_eq!(node.mapping_candidate, Some(0));
    assert_eq!(inv.patterns[0].tracks[0].sequence_candidate, Some(23));
    let seq = &inv.sequences[0];
    assert_eq!(seq.id, 23);
    assert_eq!(seq.events.len(), 22);
    assert!(seq.group_modifier_ids.is_empty());
    for (id, step, pitch, vel) in [
        (0, 1, 60, Some(129)),
        (1, 2, 62, None),
        (16, 128, 64, None),
        (17, 129, 65, Some(255)),
        (18, 255, 67, None),
        (19, 256, 69, None),
        (20, 7, 71, Some(127)),
        (21, 8, 72, None),
    ] {
        let note = seq
            .events
            .iter()
            .find(|e| e.id == id)
            .unwrap()
            .candidate
            .as_ref()
            .unwrap();
        assert_eq!(note.group_candidate, Some(step - 1));
        assert_eq!(note.schedule_ticks, (step - 1) * 120);
        assert!(
            matches!(note.shape,EventShape::NoteCandidate{explicit_pitch:Some(p),velocity_raw:v,..} if p==pitch && v==vel)
        );
    }
    assert_eq!(
        Snapshot::from_json(&velocity.to_json().unwrap()).unwrap(),
        velocity
    );
}

#[test]
fn tonverk_project_chirp_reports_only_stored_modifier_pitch_candidates() {
    // Sequence 2's note and modifier bytes match A02 sequence 18 in save 31.
    let inv = Snapshot::from_json(FIXTURE).unwrap().inspect();
    let seq = &inv.sequences[2];
    assert_eq!(seq.default_note, Some(60));
    assert_eq!(seq.events.len(), 3);
    for (e, (id, tick, pitch)) in
        seq.events
            .iter()
            .zip([(2, 960, 67), (3, 2400, 71), (4, 2880, 72)])
    {
        assert_eq!(e.id, id);
        let note = e.candidate.as_ref().unwrap();
        assert_eq!(note.schedule_ticks, tick);
        assert!(matches!(
            note.shape,
            EventShape::NoteCandidate {
                explicit_pitch: None,
                ..
            }
        ));
        assert_eq!(e.modifier_pitch_candidate, Some(pitch));
    }
    assert!(inv.sequences[0]
        .events
        .iter()
        .all(|e| e.modifier_pitch_candidate.is_none()));
}

#[test]
fn tonverk_project_event_modifier_never_overrides_explicit_pitch_or_adds_notes() {
    let mut rows = records();
    let modifier = "/project/data/sequences/00002/data/event_modifiers/0000000002";
    let event = "/project/data/sequences/00002/data/events/0000000002";
    let original = rows
        .iter()
        .find(|r| r.key == modifier)
        .unwrap()
        .value_hex
        .clone();
    for invalid in [
        original[..original.len() - 2].to_owned(),
        format!("{original}00"),
        original.replace("00008642", "0000c07f"),
        original.replace("00008642", "00000043"),
        original.replace("00008642", "00008742"),
        original.replace("cbc9493f", "0000807f"),
    ] {
        set(&mut rows, modifier, &invalid);
        let snap = Snapshot::from_records(rows.clone()).unwrap();
        let inv = snap.inspect();
        assert_eq!(inv.sequences[2].events[0].modifier_pitch_candidate, None);
        assert_eq!(Snapshot::from_json(&snap.to_json().unwrap()).unwrap(), snap);
    }
    set(&mut rows, modifier, &original);
    for value in ["02010108c007", "020200013c000108c007", "ff"] {
        set(&mut rows, event, value);
        let inv = Snapshot::from_records(rows.clone()).unwrap().inspect();
        assert_eq!(inv.sequences[2].events.len(), 3);
        assert_eq!(inv.sequences[2].events[0].modifier_pitch_candidate, None);
    }
}

#[test]
fn tonverk_condition_with_two_additional_scalars_requires_a_complete_record() {
    use digi_protocol::tonverk_project::TrigCondition;
    let mut rows: Vec<RawRecord> =
        serde_json::from_str(include_str!("../fixtures/tonverk-v19-trig-conditions.json")).unwrap();
    let key = "/project/data/sequences/00000/data/event_modifiers/0000000053";
    // ProjectV19, A05 T1 S3 step 30. One positive and one negative scalar.
    let valid = "020001000304000000000000000100000000803f000000010000068341be0000";
    let mut decode = |value: &str| {
        set(&mut rows, key, value);
        Snapshot::from_records(rows.clone())
            .unwrap()
            .inspect()
            .sequences[0]
            .events[1]
            .condition
    };
    assert_eq!(
        decode(valid),
        Some(TrigCondition::Ratio {
            a: 3,
            b: 4,
            inverted: false
        })
    );
    for bad in [
        valid.replace("068341be", "0000807f"),             // infinity
        valid.replace("0000803f", "0000c07f"),             // NaN
        valid.replace("010000068341be", "020000068341be"), // unsupported option
        valid.replace("010000068341be", "010001068341be"), // unsupported scalar
        format!("{valid}00"),
    ]
    .into_iter()
    .chain((0..valid.len()).step_by(2).map(|i| valid[..i].to_owned()))
    {
        assert_eq!(decode(&bad), None, "{bad}");
    }
}

#[test]
fn tonverk_project_invalid_condition_fields_do_not_gate_plain_trigs() {
    const SOURCE: &str = include_str!("../fixtures/tonverk-v19-trig-conditions.json");
    let mut rows: Vec<RawRecord> = serde_json::from_str(SOURCE).unwrap();
    let key = "/project/data/sequences/00000/data/event_modifiers/0000000053";
    let fill = rows
        .iter()
        .find(|r| r.key == key)
        .unwrap()
        .value_hex
        .clone();
    for bad in [
        fill.replace("20002001", "20002002"),
        fill.replace("20002001", "20001f01"),
        "0200010000040000000000000000000000000000".into(), // 0:4
        "0200010005040000000000000000000000000000".into(), // 5:4
        "0200010002040200000000000000000000000000".into(), // bad inversion
        "020001040200000000000000000000000000".into(),
        "020001050000000000000000000000000000".into(),
    ]
    .into_iter()
    .chain((0..fill.len()).step_by(2).map(|n| fill[..n].to_owned()))
    {
        set(&mut rows, key, &bad);
        let snapshot = Snapshot::from_records(rows.clone()).unwrap();
        let inv = snapshot.inspect();
        let events = &inv.sequences[0].events;
        assert_eq!(events[1].id, 53);
        assert_eq!(events[1].condition, None, "{bad}");
        assert_eq!(
            events[2].condition,
            Some(digi_protocol::tonverk_project::TrigCondition::Fill(false))
        );
        assert_eq!(
            Snapshot::from_json(&snapshot.to_json().unwrap()).unwrap(),
            snapshot
        );
    }
}
