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

// Opt-in because the full native archives contain personal data and require
// the pinned RocksDict reader. No source file or asset is opened for writing.
#[test]
#[ignore = "requires private December saves and DRS_TONVERK_PYTHON"]
fn tonverk_project_archives() {
    let mut total = 0;
    for i in 0..32 {
        let day = if i < 14 { 11 } else { 12 };
        let root = format!("../../local/tonverk-controlled-captures-202612{day}");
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
        total += preview.coverage.total();
        let s = round_trip(snapshot);
        if i == 31 {
            assert_eq!(preview.record_count(), 4272);
            assert_eq!(preview.coverage.total(), 218);
            assert_eq!(preview.coverage.outside_loop, 3);
            assert_eq!(preview.coverage.pitched, 28);
            assert_eq!(preview.coverage.children, 183);
            assert_eq!(preview.coverage.locks, 7);
            assert_eq!(preview.coverage.velocity_placeholders, 51);
            assert_eq!(preview.coverage.duration_placeholders, 3);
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
    assert_eq!(total, 5669);
}
