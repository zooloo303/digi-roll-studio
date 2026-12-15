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
