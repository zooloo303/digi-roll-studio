//! Structural evidence only. Never open a native database in the core suite.
use digi_core::{
    tonverk_export::{VelocityEdit, VelocityTrial},
    LaneAddress, LaneKind, PatternRef, Project, Session,
};
use digi_protocol::tonverk_project::{RawRecord, Snapshot};
use std::sync::Arc;

const T1: &str = include_str!("../../../protocol/tests/fixtures/tonverk-os151-p2/32-baseline.json");
const EVENT: &str = "/project/data/sequences/00000/data/events/0000000033";

fn trial(edit: impl FnOnce(&mut Vec<RawRecord>)) -> Result<VelocityTrial, String> {
    let mut rows = serde_json::from_str(T1).unwrap();
    edit(&mut rows);
    VelocityTrial::import(Arc::new(Snapshot::from_records(rows)?))
}

fn s3(s: &mut Session) -> &mut Vec<digi_core::Note> {
    let address = LaneAddress {
        device: s.devices[0].id,
        pattern: PatternRef::new(0, 0),
        parent: 0,
        lane: LaneKind::Subtrack(2),
    };
    &mut s.subtrack_mut(address).unwrap().notes
}

#[test]
fn format_three_round_trip_is_a_noop_or_one_measured_velocity() {
    let trial = trial(|_| {}).unwrap();
    assert_eq!(trial.plan(trial.original()).unwrap(), None);
    for (to, raw_after) in [(63, 126), (64, 129)] {
        let edited = trial.edited(to);
        let project = Project::new(edited);
        assert_eq!(project.format, 3);
        let back = Project::from_json(&project.to_json_pretty().unwrap()).unwrap();
        assert_eq!(
            trial.plan(&back.session).unwrap(),
            Some(VelocityEdit {
                sequence: 0,
                event: 33,
                tick: 1440,
                from: 87,
                to,
                raw_before: 175,
                raw_after,
            })
        );
        assert_eq!(trial.target().velocity, 87);
        assert_eq!(
            back.session.tonverk_sources,
            trial.original().tonverk_sources
        );
        let parent = back.session.devices[0]
            .pattern(0)
            .unwrap()
            .track(0)
            .unwrap();
        let mut ids: Vec<_> = parent
            .all_notes()
            .filter(|n| n.step == 12.0)
            .map(|n| n.source.as_ref().unwrap().event.event_id)
            .collect();
        ids.sort();
        assert_eq!(ids, [25, 33, 50]);
    }
}

#[test]
fn output_encodings_are_inspectable_but_never_edit_sources() {
    for (encoded, velocity, other) in [("7e", 63, 64), ("81", 64, 63)] {
        let loaded = trial(|rows| {
            let event = rows.iter_mut().find(|r| r.key == EVENT).unwrap();
            event.value_hex.replace_range(12..14, encoded);
        })
        .unwrap();
        assert_eq!(loaded.target().velocity, velocity);
        assert_eq!(loaded.plan(loaded.original()).unwrap(), None);
        assert!(loaded.plan(&loaded.edited(other)).is_err());
    }
}

#[test]
fn rejects_other_edits_even_alongside_the_allowed_change() {
    let trial = trial(|_| {}).unwrap();
    let mut s = trial.edited(63);
    s.tempo_bpm += 1.0;
    assert!(trial.plan(&s).is_err());
    let mut s = trial.edited(64);
    let duplicate = trial.target().clone();
    s3(&mut s).push(duplicate);
    assert!(trial.plan(&s).is_err());
    let mut s = trial.edited(63);
    s3(&mut s).retain(|n| n.step != 12.0);
    assert!(trial.plan(&s).is_err());
    for field in ["velocity", "source", "time", "pitch"] {
        let mut s = trial.edited(63);
        let n = s3(&mut s).iter_mut().find(|n| n.step == 12.0).unwrap();
        match field {
            "velocity" => n.velocity = 65,
            "source" => n.source = None,
            "time" => n.micro = 0.01,
            _ => n.pitch += 1,
        }
        assert!(trial.plan(&s).is_err(), "{field}");
    }
}

#[test]
fn refuses_missing_duplicate_or_ambiguous_native_events() {
    assert!(trial(|rows| rows.retain(|r| r.key != EVENT)).is_err());
    for tick in ["02021932", "020419212132"] {
        assert!(trial(|rows| {
            rows.iter_mut()
                .find(|r| r.key.ends_with("/ticks/0000001440"))
                .unwrap()
                .value_hex = tick.into();
        })
        .is_err());
    }
    let ambiguous = trial(|rows| {
        let value = rows
            .iter()
            .find(|r| r.key == EVENT)
            .unwrap()
            .value_hex
            .clone();
        rows.iter_mut()
            .find(|r| r.key.ends_with("/events/0000000025"))
            .unwrap()
            .value_hex = value;
    });
    assert!(matches!(ambiguous, Err(e) if e.contains("Ambiguous S3")));
}

#[test]
fn refuses_equivalent_display_velocity_in_an_unmeasured_encoding_and_unknown_schema() {
    for (key, value) in [
        (EVENT, "0202000140017f010ca00b"),
        (EVENT, "020200014001ae010ca00b"),
        ("/project/tag", "50726f6a656374563230"),
    ] {
        assert!(trial(|rows| {
            rows.iter_mut().find(|r| r.key == key).unwrap().value_hex = value.into();
        })
        .is_err());
    }
}

#[test]
fn s5_step11_preserves_the_other_encoding_of_velocity_64() {
    // Reproduce just the measured S5 pair on the public T1 fixture.
    let load = |raw: &str| -> Result<VelocityTrial, String> {
        let mut rows: Vec<RawRecord> = serde_json::from_str(T1).unwrap();
        for (suffix, value) in [("/events/0000000043", "81"), ("/events/0000000045", raw)] {
            let record = rows.iter_mut().find(|r| r.key.ends_with(suffix)).unwrap();
            record.value_hex.replace_range(12..14, value);
        }
        VelocityTrial::import_s5_step11(Arc::new(Snapshot::from_records(rows)?))
    };
    let source = load("b1").unwrap();
    assert_eq!(source.target().velocity, 88);
    assert!(source.plan(&source.edited(63)).is_err());
    let project = Project::new(source.edited(64));
    let mut back = Project::from_json(&project.to_json_pretty().unwrap())
        .unwrap()
        .session;
    assert_eq!(
        source.plan(&back).unwrap(),
        Some(VelocityEdit {
            sequence: 0,
            event: 45,
            tick: 1200,
            from: 88,
            to: 64,
            raw_before: 177,
            raw_after: 128,
        })
    );
    let address = LaneAddress {
        device: back.devices[0].id,
        pattern: PatternRef::new(0, 0),
        parent: 0,
        lane: LaneKind::Subtrack(4),
    };
    let other = back
        .subtrack_mut(address)
        .unwrap()
        .notes
        .iter_mut()
        .find(|n| n.step == 2.0)
        .unwrap();
    assert_eq!(other.velocity, 64);
    let provenance = Arc::make_mut(other.source.as_mut().unwrap());
    assert_eq!(provenance.event.event_id, 43);
    assert_eq!(provenance.velocity_raw, Some(129));
    provenance.velocity_raw = Some(128);
    assert!(source.plan(&back).is_err());

    let reopened = load("80").unwrap();
    assert_eq!(reopened.target().velocity, 64);
    assert_eq!(reopened.plan(reopened.original()).unwrap(), None);
    assert!(reopened.plan(&reopened.edited(88)).is_err());
    assert!(load("81").is_err());
}

#[test]
fn multi_edit_round_trips_one_session_with_three_distinct_sources() {
    let trial = VelocityTrial::import_multi(Arc::new(Snapshot::from_json(T1).unwrap())).unwrap();
    assert_eq!(trial.targets().map(|n| n.velocity), [87, 87, 88]);
    let project = Project::new(trial.edited_batch([64; 3]));
    let reopened = Project::from_json(&project.to_json_pretty().unwrap()).unwrap();
    let plan = trial.plan_batch(&reopened.session).unwrap();
    let fields: Vec<_> = plan
        .iter()
        .map(|e| (e.event, e.tick, e.raw_before, e.raw_after))
        .collect();
    assert_eq!(
        fields,
        [
            (33, 1440, 175, 129),
            (43, 240, 174, 129),
            (45, 1200, 177, 128)
        ]
    );
    assert_eq!(
        reopened.session.tonverk_sources,
        trial.original().tonverk_sources
    );
    assert!(trial.plan_batch(trial.original()).unwrap().is_empty());
    let pair = trial.plan_batch(&trial.edited_batch([63, 87, 64])).unwrap();
    assert_eq!(
        pair.iter()
            .map(|e| (e.event, e.raw_after))
            .collect::<Vec<_>>(),
        [(33, 126), (45, 128)]
    );
}

#[test]
fn multi_edit_fails_as_a_whole_on_unsupported_or_unrelated_changes() {
    let trial = VelocityTrial::import_multi(Arc::new(Snapshot::from_json(T1).unwrap())).unwrap();
    for velocities in [[65, 64, 64], [64, 63, 64], [64, 64, 63]] {
        assert!(trial.plan_batch(&trial.edited_batch(velocities)).is_err());
    }
    let mut edited = trial.edited_batch([64; 3]);
    edited.tempo_bpm += 1.0;
    assert!(trial.plan_batch(&edited).is_err());
    let mut edited = trial.edited_batch([64; 3]);
    s3(&mut edited)
        .iter_mut()
        .find(|n| n.step == 12.0)
        .unwrap()
        .source = None;
    assert!(trial.plan_batch(&edited).is_err());
    for raw in ["af", "80"] {
        // Event 43 must reject event 33's original 87 and event 45's encoded 64.
        let mut rows: Vec<RawRecord> = serde_json::from_str(T1).unwrap();
        rows.iter_mut()
            .find(|r| r.key.ends_with("/events/0000000043"))
            .unwrap()
            .value_hex
            .replace_range(12..14, raw);
        assert!(
            VelocityTrial::import_multi(Arc::new(Snapshot::from_records(rows).unwrap())).is_err()
        );
    }
}

#[test]
fn project_plan_covers_multiple_native_patterns_and_rejects_partial_exports() {
    use digi_core::{
        device::TONVERK, tonverk_export::ProjectPlan, tonverk_import::Preview, Device,
    };
    let source = Snapshot::from_json(include_str!(
        "../../../protocol/tests/fixtures/tonverk-os151-controlled/12-single-player.json"
    ))
    .unwrap();
    let pitched = Snapshot::from_json(include_str!(
        "../../../protocol/tests/fixtures/tonverk-os151-controlled/13-pitch.json"
    ))
    .unwrap();
    let preview = Preview::new("Test", Arc::new(source.clone())).unwrap();
    let mut session = Session::default();
    let id = session.add_device(Device::new("TV", &TONVERK, 16));
    let slots = [PatternRef::from_slot(6), PatternRef::from_slot(4)];
    preview
        .apply(&mut session, id, &[(0, slots[0]), (2, slots[1])].into())
        .unwrap();
    assert!(ProjectPlan::new(&session, id, &slots).is_err());
    let track = session
        .device_mut(id)
        .unwrap()
        .pattern_mut(4)
        .unwrap()
        .track_mut(7)
        .unwrap();
    track.notes[0].pitch = 72;
    let plan = ProjectPlan::new(&session, id, &slots).unwrap();
    assert_eq!(plan.patterns(), &[(slots[1], 2, 1)]);
    plan.verify(&pitched).unwrap();
    assert!(plan.verify(&source).is_err());
    assert!(ProjectPlan::new(&session, id, &[slots[1]; 2]).is_err());
    let address = LaneAddress {
        device: id,
        pattern: slots[0],
        parent: 7,
        lane: LaneKind::Subtrack(0),
    };
    session.subtrack_mut(address).unwrap().notes[0].len = 3.5;
    let plan = ProjectPlan::new(&session, id, &slots).unwrap();
    assert_eq!(plan.patterns().len(), 2);
    let mut records: Vec<RawRecord> = serde_json::from_str(&source.to_json().unwrap()).unwrap();
    for r in &mut records {
        if let Some(c) = plan.changes().get(&r.key) {
            r.value_hex = c.after.iter().map(|b| format!("{b:02x}")).collect();
        }
    }
    let exported = Snapshot::from_records(records).unwrap();
    plan.verify(&exported).unwrap();
    let preview = Preview::new("New", Arc::new(exported)).unwrap();
    assert_eq!(
        preview.patterns()[&0]
            .pattern
            .track(7)
            .unwrap()
            .children()
            .unwrap()[0]
            .notes[0]
            .len,
        3.5
    );
    for kind in [
        "moved",
        "deleted",
        "added",
        "modified",
        "velocity",
        "precision",
        "source",
    ] {
        let mut changed = session.clone();
        let notes = &mut changed.subtrack_mut(address).unwrap().notes;
        match kind {
            "moved" => notes[0].step += 1.,
            "deleted" => {
                notes.remove(0);
            }
            "added" => notes.push(notes[0].clone()),
            "modified" => notes[0].prob = Some(55),
            "velocity" => notes[0].velocity = 53,
            "precision" => notes[0].len = 3.1423,
            _ => notes[0].source = None,
        }
        assert!(ProjectPlan::new(&changed, id, &slots).is_err(), "{kind}");
    }
}
