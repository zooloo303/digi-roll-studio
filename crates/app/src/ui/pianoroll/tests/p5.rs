//! Drive the same pointer/key handlers as the roll. Session recovery is off,
//! no ports are offered, and only the opt-in tests need a native database.
use super::*;
use crate::ui::{
    tonverk_disk::project::{export_local, plan_after_reopen as plan, reopened},
    tonverk_project::read_snapshot,
};
use digi_core::edit_ops::{place_clipboard, Caret, ClipNote, PasteBounds};
use digi_core::tonverk_export::ProjectPlan;
use digi_core::{device::TONVERK, tonverk_import::Preview, Device, PatternRef, Session};
use digi_protocol::tonverk_project::Snapshot;
use std::{collections::BTreeMap, ffi::OsString, fs, path::Path};
use tempfile::TempDir;

fn import(name: &str, snapshot: Snapshot) -> Session {
    let preview = Preview::new(name, Arc::new(snapshot)).unwrap();
    let mut session = Session::default();
    let device = session.add_device(Device::new("TV", &TONVERK, 16));
    preview
        .apply(
            &mut session,
            device,
            &[(2, PatternRef::from_slot(5))].into(),
        )
        .unwrap();
    session
}

fn track(s: &mut Session) -> &mut Track {
    let id = s.devices[0].id;
    s.device_mut(id)
        .unwrap()
        .pattern_mut(5)
        .unwrap()
        .track_mut(7)
        .unwrap()
}

fn files(path: &Path) -> BTreeMap<OsString, Vec<u8>> {
    fs::read_dir(path)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            assert!(entry.file_type().unwrap().is_file());
            (entry.file_name(), fs::read(entry.path()).unwrap())
        })
        .collect()
}

fn install(temp: &TempDir, day: u8, capture: &str) -> Session {
    let archive = Path::new("../../local")
        .join(format!("tonverk-controlled-captures-202612{day}"))
        .join(capture);
    let source = archive
        .join("capture")
        .join(format!("DRS Decode {}", &capture[..2]));
    install_copy(temp, &source, &archive.join("extracted/records.json"))
}

fn install_copy(temp: &TempDir, source: &Path, expected: &Path) -> Session {
    let original = temp.path().join("Original");
    fs::create_dir(&original).unwrap();
    for (name, bytes) in files(source) {
        fs::write(original.join(name), bytes).unwrap();
    }
    let snapshot = read_snapshot(&original).unwrap();
    assert_eq!(snapshot, read_snapshot(expected).unwrap());
    import("Original", snapshot)
}

// Check the exact write set independently of the planner, then read the
// result through the normal importer into a brand new session.
fn export(temp: &TempDir, session: &Session, name: &str, events: &[u32], ticks: &[u32]) -> Session {
    let p = plan(temp, session, name).unwrap();
    let root = "/project/data/sequences/00039/data";
    let expected: BTreeSet<_> = events
        .iter()
        .map(|id| format!("{root}/events/{id:010}"))
        .chain(ticks.iter().map(|t| format!("{root}/ticks/{t:010}")))
        .collect();
    assert_eq!(
        p.changes().keys().cloned().collect::<BTreeSet<_>>(),
        expected
    );
    let src = temp.path().join(p.project());
    let before = files(&src);
    let dest = export_local(temp, &p, name).unwrap();
    let output = read_snapshot(&dest).unwrap();
    assert!(before == files(&src), "source files changed");
    p.verify(&output).unwrap();
    println!(
        "{name}: verified {} records, {} changes",
        output.records().len(),
        expected.len()
    );
    let back = import(name, output);
    assert!(plan(temp, &back, &format!("{name}-reopened"))
        .unwrap_err()
        .contains("No edited notes"));
    let music = |s: &Session| {
        let t = s.devices[0].pattern(5).unwrap().track(7).unwrap();
        let mut notes: Vec<_> = t
            .notes
            .iter()
            .map(|n| {
                (
                    n.step.to_bits(),
                    n.pitch,
                    n.micro.to_bits(),
                    n.velocity,
                    n.len.to_bits(),
                )
            })
            .collect();
        notes.sort();
        notes
    };
    assert_eq!(music(&back), music(session));
    back
}

fn drag(t: &mut Track, from: (f64, u8), to: (f64, u8), mods: egui::Modifiers) {
    let g = live_grid();
    drag_between(
        &egui::Context::default(),
        &mut PianoRoll::default(),
        t,
        &g,
        mods,
        at(&g, from.0, from.1),
        at(&g, to.0, to.1),
    );
}

fn delete(t: &mut Track, event: u32) {
    let mut roll = PianoRoll::default();
    roll.select([native(t, event).id]);
    let key = egui::Event::Key {
        key: egui::Key::Delete,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    assert!(pass(
        &egui::Context::default(),
        &mut roll,
        t,
        &live_grid(),
        vec![key]
    ));
}

fn native(t: &Track, event: u32) -> &Note {
    t.notes
        .iter()
        .find(|n| n.source.as_ref().is_some_and(|s| s.event.event_id == event))
        .unwrap()
}

fn copy_chord(t: &mut Track) {
    delete(t, 1);
    for pitch in [67, 64] {
        drag(t, (0., 60), (0., pitch), egui::Modifiers::ALT);
    }
    let g = live_grid();
    let ctx = egui::Context::default();
    let mut roll = PianoRoll::default();
    velocity_drag(&ctx, &mut roll, t, &g, at(&g, 0., 67), -24.);
    let edge = g
        .note_rect(
            t.notes
                .iter()
                .find(|n| n.step == 0. && n.pitch == 67)
                .unwrap(),
        )
        .right_center()
        - egui::vec2(1., 0.);
    drag_between(
        &ctx,
        &mut roll,
        t,
        &g,
        egui::Modifiers::NONE,
        edge,
        at(&g, 3., 67),
    );
    assert_eq!(on_step(t, 0.), [(60, 64, 0.), (64, 64, 0.), (67, 88, 0.)]);
    assert_eq!(
        t.notes
            .iter()
            .filter(|n| n.source == native(t, 0).source)
            .count(),
        3
    );
}

#[test]
fn p5_roll_rejects_collisions_after_session_reopen() {
    let temp = tempfile::tempdir().unwrap();
    let mut s = import(
        "Fixture",
        Snapshot::from_json(include_str!(
            "../../../../../protocol/tests/fixtures/tonverk-os151-controlled/12-single-player.json"
        ))
        .unwrap(),
    );
    copy_chord(track(&mut s));
    let p = plan(&temp, &s, "Valid").unwrap();
    assert_eq!(p.changes().len(), 5);
    for mods in [egui::Modifiers::NONE, egui::Modifiers::ALT] {
        let mut bad = s.clone();
        drag(track(&mut bad), (33., 62), (32., 60), mods);
        assert!(plan(&temp, &bad, "Collision")
            .unwrap_err()
            .contains("same pitch and tick"));
    }
}

#[test]
#[ignore = "requires private OS 1.5.1 captures and DRS_TONVERK_PYTHON"]
fn p5_roll_copies_swaps_and_reexports_sparse_ids() {
    let temp = tempfile::tempdir().unwrap();
    let mut s = install(&temp, 11, "12-single-player");
    copy_chord(track(&mut s));
    let mut chord = export(&temp, &s, "Chord", &[1, 20, 21], &[0, 120]);
    let t = track(&mut chord);
    assert_eq!(native(t, 0).pitch, 60);
    assert_eq!(native(t, 20).pitch, 64);
    assert_eq!((native(t, 21).pitch, native(t, 21).len), (67, 4.));
    delete(t, 20);
    let mut sparse = export(&temp, &chord, "Sparse", &[20], &[0]);
    export(&temp, &chord, "Repeat", &[20], &[0]);
    assert_eq!(
        read_snapshot(&temp.path().join("Sparse")).unwrap(),
        read_snapshot(&temp.path().join("Repeat")).unwrap()
    );

    let t = track(&mut sparse);
    // Exchange two voices on a shared tick and exchange two occupied
    // positions. Only the final positions should affect the native graph.
    for (from, to) in [
        ((0., 60), (0., 65)),
        ((0., 67), (0., 60)),
        ((0., 65), (0., 67)),
        ((32., 60), (28., 60)),
        ((33., 62), (32., 60)),
        ((28., 60), (33., 62)),
    ] {
        drag(t, from, to, egui::Modifiers::NONE);
    }
    drag(t, (0., 60), (16., 72), egui::Modifiers::ALT);
    let mut result = export(
        &temp,
        &sparse,
        "Swaps",
        &[0, 2, 3, 21, 22],
        &[3840, 3960, 1920],
    );
    let t = track(&mut result);
    for (id, step, pitch) in [
        (0, 0., 67),
        (21, 0., 60),
        (2, 33., 62),
        (3, 32., 60),
        (22, 16., 72),
    ] {
        let n = native(t, id);
        assert_eq!((n.step, n.pitch), (step, pitch));
        assert_eq!(n.source.as_ref().unwrap().event.group, Some(step as u32));
    }

    // Paste both voices and remove just one original before saving. Neither
    // pasted voice owns the deleted ID, even when it is the only claimant.
    let clip = [ClipNote::from(native(t, 0)), ClipNote::from(native(t, 21))];
    let placed = place_clipboard(
        &clip,
        Some(Caret {
            step: 24.,
            pitch: 74,
        }),
        &PasteBounds::new(256.),
    );
    assert_eq!(placed.dropped, 0);
    t.notes
        .extend(placed.notes.into_iter().map(ClipNote::into_note));
    delete(t, 21);
    let mut pasted = export(&temp, &result, "Paste", &[21, 23, 24], &[0, 2880]);
    let t = track(&mut pasted);
    assert_eq!(on_step(t, 0.), [(67, 64, 0.)]);
    assert_eq!(on_step(t, 24.), [(67, 88, 0.), (74, 64, 0.)]);
    assert_eq!((native(t, 23).len, native(t, 24).len), (4., 10.));
}

#[test]
#[ignore = "requires private OS 1.5.1 captures and DRS_TONVERK_PYTHON"]
fn p5_roll_multi_player_chord_draw() {
    let temp = tempfile::tempdir().unwrap();
    let mut s = install(&temp, 12, "27-multi-player");
    let ctx = egui::Context::default();
    let mut roll = PianoRoll::default();
    let g = live_grid();
    let pos = at(&g, 12., 60);
    let harmony = chord_mode();
    let t = track(&mut s);
    chord_pass(&ctx, &mut roll, t, &g, &harmony, vec![]);
    assert!(chord_pass(
        &ctx,
        &mut roll,
        t,
        &g,
        &harmony,
        vec![
            egui::Event::PointerMoved(pos),
            button(pos, true),
            button(pos, false)
        ]
    ));
    assert!(plan(&temp, &s, "Taper").unwrap_err().contains("VEL 93"));
    roll.clear_selection();
    velocity_drag(&ctx, &mut roll, track(&mut s), &g, at(&g, 12., 64), 21.);
    assert_eq!(
        on_step(track(&mut s), 12.),
        [(60, 86, 0.), (64, 72, 0.), (67, 100, 0.)]
    );
    export(&temp, &s, "Major", &[23, 24, 25], &[1440]);
}

#[test]
#[ignore = "requires private Pitch R1 and V63 captures and DRS_TONVERK_PYTHON"]
fn p5_roll_held_trig_preserves_event_expression_and_matches_hardware() {
    let root = Path::new("../../local/tonverk-p5-card-20261214/usb-baseline");
    let r1 = root.join("save-pitch-72-17");
    let temp = tempfile::tempdir().unwrap();
    let mut session = install_copy(
        &temp,
        &r1.join("capture-1"),
        &r1.join("snapshot/records.json"),
    );
    let g = live_grid();
    // Clear the pointer drag threshold on both gestures, 64 → 72 → 63.
    for dy in [-8., 9.] {
        velocity_drag(
            &egui::Context::default(),
            &mut PianoRoll::default(),
            track(&mut session),
            &g,
            at(&g, 0., 72),
            dy,
        );
    }
    assert_eq!(native(track(&mut session), 0).velocity, 63);
    let opened = reopened(&temp, &session, "HeldVelocity");
    let p =
        ProjectPlan::single_player_trig(&opened, opened.devices[0].id, PatternRef::from_slot(5))
            .unwrap();
    let original = temp.path().join("Original");
    let before = files(&original);
    let dest = export_local(&temp, &p, "V63").unwrap();
    assert!(files(&original) == before);
    let result = read_snapshot(&dest).unwrap();
    let hardware = read_snapshot(&root.join("pitch-v63-18/snapshot/records.json")).unwrap();
    assert!(result == hardware);
    let mut back = import("V63", result);
    let first = native(track(&mut back), 0);
    assert_eq!((first.pitch, first.velocity, first.len), (72, 63, 10.));
    assert_eq!(first.source.as_ref().unwrap().velocity_raw, Some(129));

    // An ordinary edit elsewhere must preserve both step groups exactly.
    drag(
        track(&mut back),
        (32., 60),
        (32., 67),
        egui::Modifiers::NONE,
    );
    export(&temp, &back, "Unrelated", &[2], &[]);
}

#[test]
#[ignore = "requires private Pitch V63 and L8 captures and DRS_TONVERK_PYTHON"]
fn p5_roll_held_length_keeps_velocity_bytes_and_kit_intact() {
    let root = Path::new("../../local/tonverk-p5-card-20261214/usb-baseline");
    let v63 = root.join("pitch-v63-18");
    let temp = tempfile::tempdir().unwrap();
    let mut session = install_copy(
        &temp,
        &v63.join("capture-1"),
        &v63.join("snapshot/records.json"),
    );
    let g = live_grid();
    let t = track(&mut session);
    let edge = g.note_rect(native(t, 0)).right_center() - egui::vec2(1., 0.);
    drag_between(
        &egui::Context::default(),
        &mut PianoRoll::default(),
        t,
        &g,
        egui::Modifiers::NONE,
        edge,
        at(&g, 7., 72),
    );
    assert_eq!(native(t, 0).len, 8.);
    let opened = reopened(&temp, &session, "HeldLength");
    let p =
        ProjectPlan::single_player_trig(&opened, opened.devices[0].id, PatternRef::from_slot(5))
            .unwrap();
    let original = temp.path().join("Original");
    let before = files(&original);
    let dest = export_local(&temp, &p, "L8").unwrap();
    assert!(files(&original) == before);
    let result = read_snapshot(&dest).unwrap();
    let hardware = read_snapshot(&root.join("pitch-l8-19/snapshot/records.json")).unwrap();
    let group = "/project/data/sequences/00039/data/group_modifiers/00000";
    let mut expected = p.source().records().clone();
    let mut payload = hardware.records()[group].clone();
    payload[23..27].copy_from_slice(&expected[group][17..21]);
    expected.insert(group.into(), payload);
    assert!(result.records() == &expected);
    let mut back = import("L8", result);
    let first = native(track(&mut back), 0);
    assert_eq!((first.pitch, first.velocity, first.len), (72, 63, 8.));
    assert_eq!(first.source.as_ref().unwrap().duration_ticks, Some(1200));
}

#[test]
#[ignore = "requires private Decode 12/13 captures and DRS_TONVERK_PYTHON"]
fn p5_roll_pitch_only() {
    let temp = tempfile::tempdir().unwrap();
    let mut session = install(&temp, 11, "12-single-player");
    let note = native(track(&mut session), 0);
    assert_eq!(
        (note.step, note.pitch, note.velocity, note.len),
        (0., 60, 64, 10.)
    );
    drag(
        track(&mut session),
        (0., 60),
        (0., 72),
        egui::Modifiers::NONE,
    );
    let mut back = export(&temp, &session, "Pitch", &[0], &[]);
    let note = native(track(&mut back), 0);
    assert_eq!(
        (note.step, note.pitch, note.velocity, note.len),
        (0., 72, 64, 10.)
    );
    let output = read_snapshot(&temp.path().join("Pitch")).unwrap();
    let expected = read_snapshot(Path::new(
        "../../local/tonverk-controlled-captures-20261211/13-pitch/extracted/records.json",
    ))
    .unwrap();
    let page = "/project/data/ui_settings/data/parameter_page/data/tag";
    assert_eq!(output.records().len(), 4241);
    assert_eq!(output.records().len(), expected.records().len());
    assert_eq!(expected.records()[page], b"Trig");
    for (key, value) in expected.records() {
        let wanted = if key == page {
            b"Source".as_slice()
        } else {
            value.as_slice()
        };
        assert_eq!(output.records()[key], wanted, "{key}");
    }

    // Optional local evidence for a separately supervised pitch trial.
    // Never accept a destination from the environment.
    if std::env::var_os("DRS_KEEP_P5_PITCH").as_deref() == Some(std::ffi::OsStr::new("1")) {
        let root = Path::new("../..").canonicalize().unwrap();
        let local = root.join("local");
        assert_eq!(local.canonicalize().unwrap(), local);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(
                root.metadata().unwrap().dev(),
                local.metadata().unwrap().dev()
            );
        }
        let run = tempfile::Builder::new()
            .prefix("tonverk-p5-pitch-72-")
            .tempdir_in(local)
            .unwrap();
        let project = run.path().join("project");
        fs::create_dir(&project).unwrap();
        let native_files = files(&temp.path().join("Pitch"));
        for (name, bytes) in &native_files {
            fs::write(project.join(name), bytes).unwrap();
        }
        assert!(files(&project) == native_files);
        assert_eq!(read_snapshot(&project).unwrap(), output);
        for name in ["Pitch.json", "Pitch-reopened.json"] {
            fs::copy(temp.path().join(name), run.path().join(name)).unwrap();
        }
        println!("Pitch trial retained at {}", run.keep().display());
    }
}
