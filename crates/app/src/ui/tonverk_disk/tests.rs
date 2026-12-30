use super::*;

pub(super) fn disk(path: &Path) -> Card {
    for folder in [PROJECTS, DRUMS, MULTI] {
        fs::create_dir_all(path.join(folder)).unwrap();
    }
    Card::detect(path.to_owned()).unwrap()
}

#[test]
fn binary_current_reports_the_project_and_recovery_steps_even_when_copies_match() {
    let temp = tempfile::tempdir().unwrap();
    let card = disk(temp.path());
    let path = card.root.join(PROJECTS).join("Saved");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("MANIFEST-000005"), [0xff; 16]).unwrap();
    fs::write(path.join("000009.sst"), [0xff; 16]).unwrap();
    for bad in [[0xff; 16], [0; 16]] {
        fs::write(path.join("CURRENT"), bad).unwrap();
        let error = card.snapshot("Saved").unwrap_err();
        for detail in [
            "Saved",
            "CURRENT",
            "MANIFEST",
            "safely eject",
            "SD card reader",
        ] {
            assert!(error.contains(detail), "{error}");
        }
        assert_eq!(fs::read(path.join("CURRENT")).unwrap(), bad);
    }
}

#[test]
fn layout_beats_label_and_only_named_projects_are_listed() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("Tonverk");
    fs::create_dir_all(root.join(PROJECTS)).unwrap();
    assert!(Card::detect(root).is_none());
    let card = disk(&temp.path().join("My SD"));
    for name in ["Session", ".system", "Empty"] {
        let p = card.root.join(PROJECTS).join(name);
        fs::create_dir(&p).unwrap();
        if name != "Empty" {
            fs::write(p.join("CURRENT"), "MANIFEST-01").unwrap();
        }
    }
    assert_eq!(card.projects().unwrap(), ["Session"]);
    assert!(card.snapshot("../.system").is_err());
    fs::rename(&card.root, temp.path().join("Gone")).unwrap();
    assert!(card.projects().is_err());
    assert!(Export::Kit(Default::default())
        .send(&card, "Unplugged")
        .is_err());
    assert!(!card.root.exists());
}

#[cfg(unix)]
#[test]
fn refuse_redirected_library_and_linked_files() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let card = disk(temp.path());
    let path = card.root.join(PROJECTS).join("Saved");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("CURRENT"), "MANIFEST-01").unwrap();
    symlink(path.join("CURRENT"), path.join("escape")).unwrap();
    assert!(project_files(&path).is_err());
    fs::remove_dir(card.root.join(DRUMS)).unwrap();
    symlink(&path, card.root.join(DRUMS)).unwrap();
    assert!(card.check().is_err());
}

#[test]
fn disk_export_roundtrips_both_native_mappings_and_never_replaces_a_folder() {
    let temp = tempfile::tempdir().unwrap();
    let card = disk(temp.path());
    let source = temp.path().join("sources");
    fs::create_dir(&source).unwrap();
    let mut wav = b"RIFF".to_vec();
    wav.extend(1060u32.to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(48000u32.to_le_bytes());
    wav.extend(96000u32.to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend(1024u32.to_le_bytes());
    wav.extend([0; 1024]);
    for file in [
        "soft.wav",
        "shared.wav",
        "two.wav",
        "Key-047.wav",
        "Key-048.wav",
    ] {
        fs::write(source.join(file), &wav).unwrap();
    }
    let kit = source.join("Kit.eldrum");
    let multi = source.join("Two keys.elmulti");
    fs::write(
        &kit,
        include_str!("../../../../protocol/tests/fixtures/tonverk-synthetic-layered.eldrum")
            .replace("café \"two\".wav", "two.wav"),
    )
    .unwrap();
    fs::write(
        &multi,
        include_str!("../../../../protocol/tests/fixtures/tonverk-synthetic-pitched.elmulti"),
    )
    .unwrap();
    let kit = Export::Kit(Arc::new(tonverk_files::import_kit(&kit).unwrap()));
    let multi = Export::Multi(Arc::new(tonverk_multi::import_instrument(&multi).unwrap()));
    // A swap during staging must also fail when the worker rechecks the
    // destination, even if no UI scan ever saw the drive disconnect.
    let mut stale = card.clone();
    stale.volume_id ^= 1;
    for draft in [&kit, &multi] {
        let dest = draft.destination(&stale, "Wrong disk").unwrap();
        let error = draft.send(&stale, "Wrong disk").unwrap_err();
        assert!(error.contains("disconnected or changed"));
        assert!(!dest.exists());
    }
    for invalid in ["", "..", ".system", "../new", "/new", "x\\y", "A:", "new."] {
        assert!(kit.destination(&card, invalid).is_err());
    }
    let folder = kit.send(&card, "Test").unwrap();
    assert_eq!(folder, card.root.join(DRUMS).join("Test"));
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 4);
    assert!(tonverk_files::diagnostics(
        &tonverk_files::import_kit(&folder.join("Kit.eldrum")).unwrap()
    )
    .is_empty());
    fs::write(folder.join("Kit.eldrum"), "Keep").unwrap();
    assert!(kit.send(&card, "Test").is_err());
    assert_eq!(fs::read(folder.join("Kit.eldrum")).unwrap(), b"Keep");
    let folder = multi.send(&card, "Test").unwrap();
    assert_eq!(folder, card.root.join(MULTI).join("Test"));
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 3);
    assert_eq!(fs::read(folder.join("Key-047.wav")).unwrap(), wav);
    assert!(tonverk_multi::diagnostics(
        &tonverk_multi::import_instrument(&folder.join("Two keys.elmulti")).unwrap()
    )
    .is_empty());
    fs::remove_file(source.join("Key-047.wav")).unwrap();
    assert!(multi.send(&card, "Broken").is_err());
    assert!(!card.root.join(MULTI).join("Broken").exists());
}

#[test]
#[ignore = "requires a local Tonverk card backup"]
fn disk_copy_matches_local_reader() {
    let root = PathBuf::from(std::env::var_os("DRS_TEST_TONVERK_BACKUP").unwrap());
    let card = Card::detect(root).unwrap();
    let projects = card.projects().unwrap();
    assert!(!projects.is_empty());
    for name in projects {
        let local = tonverk_project::read_snapshot(&card.root.join(PROJECTS).join(&name)).unwrap();
        let copy = card.snapshot(&name).unwrap();
        assert_eq!(copy, local);
        let preview = digi_core::tonverk_import::Preview::new(&name, Arc::new(copy)).unwrap();
        assert!(!preview.patterns().is_empty());
        println!("{name}: {} records", preview.record_count());
    }
}

#[test]
#[ignore = "requires the private OS 1.5.1 captures and DRS_TONVERK_PYTHON"]
fn p5_exports_a_new_project_matching_independent_hardware_saves() {
    use digi_core::{
        device::TONVERK, tonverk_export::ProjectPlan, tonverk_import::Preview, Device, LaneAddress,
        LaneKind, PatternRef, Project, Session,
    };
    let temp = tempfile::tempdir().unwrap();
    use super::project::export_local;
    let archive = Path::new("../../local/tonverk-p2-validation-20261212");
    let reference = |capture: &str| {
        tonverk_project::read_snapshot(&archive.join(capture).join("extracted/records.json"))
            .unwrap()
    };
    let folder = temp.path().join("Native");
    fs::create_dir(&folder).unwrap();
    let install = |capture: &str| {
        let source = fs::read_dir(archive.join(capture).join("capture"))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.is_dir())
            .unwrap();
        for (name, _) in project_files(&source).unwrap() {
            fs::copy(source.join(&name), folder.join(&name)).unwrap();
        }
    };
    install("33-c3-s1");
    let snapshot = tonverk_project::read_snapshot(&folder).unwrap();
    let preview = Preview::new("Native", Arc::new(snapshot.clone())).unwrap();
    let mut session = Session::default();
    let device = session.add_device(Device::new("TV", &TONVERK, 16));
    let pattern = PatternRef::from_slot(5);
    preview
        .apply(&mut session, device, &[(0, pattern)].into())
        .unwrap();
    for (sub, step, name, expected) in [
        (2, 12, "One", "34-c3-s13"),
        (4, 2, "Two", "35-c5-s3"),
        (4, 10, "Three", "36-c5-s11"),
    ] {
        let address = LaneAddress {
            device,
            pattern,
            parent: 0,
            lane: LaneKind::Subtrack(sub),
        };
        session
            .subtrack_mut(address)
            .unwrap()
            .notes
            .iter_mut()
            .find(|n| n.step == step as f64)
            .unwrap()
            .velocity = 64;
        let saved = Project::new(session.clone()).to_json_pretty().unwrap();
        let reopened = Project::from_json(&saved).unwrap();
        let plan = ProjectPlan::new(&reopened.session, device, &[pattern]).unwrap();
        let output_dir = export_local(&temp, &plan, name).unwrap();
        let output = tonverk_project::read_snapshot(&output_dir).unwrap();
        // Save 35 also selected S5. Export must retain the original selection.
        let expected = reference(expected);
        let selection = "/project/data/ui_settings/data/subtracks/00000";
        assert_eq!(expected.records().len(), output.records().len());
        for (key, bytes) in expected.records() {
            let wanted = if key == selection {
                &snapshot.records()[key]
            } else {
                bytes
            };
            assert_eq!(output.records().get(key), Some(wanted), "{name} {key}");
        }
        assert!(tonverk_project::read_snapshot(&folder).unwrap() == snapshot);
        assert!(export_local(&temp, &plan, name).is_err());
        println!(
            "{name}: {} verified edits across {} records",
            plan.changes().len(),
            output.records().len()
        );
    }
    let plan = ProjectPlan::new(&session, device, &[pattern]).unwrap();
    assert!(export_local(&temp, &plan, "../escape").is_err());
    fs::rename(&folder, temp.path().join("Previous")).unwrap();
    fs::create_dir(&folder).unwrap();
    install("34-c3-s13");
    assert!(export_local(&temp, &plan, "Stale")
        .unwrap_err()
        .contains("changed since import"));
    assert!(!temp.path().join("Stale").exists());
}

#[test]
#[ignore = "requires the private OS 1.5.1 captures and DRS_TONVERK_PYTHON"]
fn p5_matches_controlled_edits_and_reverses_a_note_addition() {
    use digi_core::{
        device::TONVERK, tonverk_export::ProjectPlan, tonverk_import::Preview, Device, LaneAddress,
        LaneKind, PatternRef, Session,
    };
    for (day, from, to, id, ui_key) in [
        (11, "07-velocity", "08-duration", 1, ""),
        (
            11,
            "12-single-player",
            "13-pitch",
            2,
            "parameter_page/data/tag",
        ),
        (12, "18-note-pan", "19-microtiming", 2, ""),
        (12, "29-child7", "30-child8", 1, "subtracks/00007"),
        (12, "30-child8", "29-child7", 1, "subtracks/00007"),
    ] {
        let archive = PathBuf::from(format!(
            "../../local/tonverk-controlled-captures-202612{day}"
        ));
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("Original");
        fs::create_dir(&folder).unwrap();
        let source = fs::read_dir(archive.join(from).join("capture"))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.is_dir())
            .unwrap();
        for (name, _) in project_files(&source).unwrap() {
            fs::copy(source.join(&name), folder.join(&name)).unwrap();
        }
        let original = Arc::new(tonverk_project::read_snapshot(&folder).unwrap());
        let preview = Preview::new("Original", original.clone()).unwrap();
        let mut session = Session::default();
        let device = session.add_device(Device::new("TV", &TONVERK, 16));
        let pattern = PatternRef::from_slot(5);
        preview
            .apply(&mut session, device, &[(id, pattern)].into())
            .unwrap();
        let child = |index| LaneAddress {
            device,
            pattern,
            parent: 7,
            lane: LaneKind::Subtrack(index),
        };
        match from {
            "07-velocity" => session.subtrack_mut(child(0)).unwrap().notes[0].len = 10.,
            "29-child7" => session
                .subtrack_mut(child(7))
                .unwrap()
                .notes
                .push(digi_core::Note::new(7., 72, 4., 100, 0.)),
            "30-child8" => {
                // Drum Steps → Copy into. The source retains its own pitch
                // in Studio. The destination sounds at S7 on the same tick.
                let mut copied = session.clone();
                copied.copy_subtracks(child(7), child(6)).unwrap();
                let plan = project::plan_after_reopen(&temp, &copied, "Rows").unwrap();
                assert_eq!(plan.changes().len(), 4);
                let dest = project::export_local(&temp, &plan, "Rows").unwrap();
                let output = tonverk_project::read_snapshot(&dest).unwrap();
                let root = "/project/data/sequences/00023/data";
                assert_eq!(
                    output.records()[&format!("{root}/ticks/0000000840")],
                    [2, 2, 21, 22]
                );
                assert!(!output
                    .records()
                    .contains_key(&format!("{root}/events/0000000020")));
                assert!(!output
                    .records()
                    .contains_key(&format!("{root}/ticks/0000000720")));
                let preview = Preview::new("Rows", Arc::new(output)).unwrap();
                let rows = preview.patterns()[&id]
                    .pattern
                    .track(7)
                    .unwrap()
                    .children()
                    .unwrap();
                for (row, pitch, event) in [(6, 71, 22), (7, 72, 21)] {
                    assert_eq!(rows[row].notes.len(), 1);
                    let note = &rows[row].notes[0];
                    assert_eq!((note.pitch, note.step), (pitch, 7.));
                    assert_eq!(note.source.as_ref().unwrap().event.event_id, event);
                }

                let notes = &mut session.subtrack_mut(child(7)).unwrap().notes;
                assert_eq!(notes.len(), 1);
                notes.clear();
            }
            _ => {
                let notes = &mut session
                    .device_mut(device)
                    .unwrap()
                    .pattern_mut(pattern.slot())
                    .unwrap()
                    .track_mut(7)
                    .unwrap()
                    .notes;
                if from == "12-single-player" {
                    notes[0].pitch = 72;
                } else {
                    notes.iter_mut().find(|n| n.step == 2.).unwrap().micro = 5. / 120.;
                }
            }
        }
        let plan = ProjectPlan::new(&session, device, &[pattern]).unwrap();
        let result = project::export_local(&temp, &plan, "Edited").unwrap();
        let output = tonverk_project::read_snapshot(&result).unwrap();
        let expected =
            tonverk_project::read_snapshot(&archive.join(to).join("extracted/records.json"))
                .unwrap();
        assert_eq!(output.records().len(), expected.records().len());
        for (key, bytes) in expected.records() {
            // Preserve the source page or subtrack during offline edits.
            let wanted = if *key == format!("/project/data/ui_settings/data/{ui_key}") {
                &original.records()[key]
            } else {
                bytes
            };
            assert_eq!(output.records().get(key), Some(wanted), "{to}: {key}");
        }
        println!("{to}: {} records verified", output.records().len());
        if from == "30-child8" {
            // Use the same original. Remove a sibling at step 129, move
            // another note there, and add a new note at the loop boundary.
            session
                .subtrack_mut(child(3))
                .unwrap()
                .notes
                .retain(|n| n.step != 128.);
            session.subtrack_mut(child(6)).unwrap().notes[0].step = 128.;
            session
                .subtrack_mut(child(7))
                .unwrap()
                .notes
                .push(digi_core::Note::new(255., 72, 3.5, 64, 0.));
            let plan = ProjectPlan::new(&session, device, &[pattern]).unwrap();
            let dest = project::export_local(&temp, &plan, "Mixed").unwrap();
            let result = tonverk_project::read_snapshot(&dest).unwrap();
            let seq = result.checked_sequence(23).unwrap();
            let at = |tick| {
                seq.ticks
                    .iter()
                    .find(|t| t.position_ticks == tick)
                    .unwrap()
                    .event_ids
                    .as_deref()
                    .unwrap()
            };
            assert_eq!(at(15360), [8, 20]);
            assert_eq!(at(30600), [19, 22]);
            let readback = Preview::new("Mixed", Arc::new(result)).unwrap();
            let lanes = readback.patterns()[&id]
                .pattern
                .track(7)
                .unwrap()
                .children()
                .unwrap();
            assert!(lanes[3].notes.is_empty());
            assert_eq!(lanes[6].notes[0].step, 128.);
            assert_eq!(lanes[7].notes.len(), 1);
            let note = &lanes[7].notes[0];
            assert_eq!((note.step, note.len, note.velocity), (255., 3.5, 64));
            assert!(tonverk_project::read_snapshot(&folder).unwrap() == *original);
            println!("Mixed batch reimported successfully");
        }
    }
}

#[test]
fn kit_builder_sends_only_the_active_draft() {
    use crate::ui::{
        presets::{PresetsPanel, TonverkTab},
        tracks::Selection,
    };
    use eframe::egui;
    let session = digi_core::Session {
        tonverk_kit: Some(Default::default()),
        tonverk_multi: Some(Default::default()),
        ..Default::default()
    };
    for multi in [false, true] {
        let ctx = egui::Context::default();
        let mut panel = PresetsPanel::default();
        panel.tonverk_tab = if multi {
            TonverkTab::Multi
        } else {
            TonverkTab::Kit
        };
        let mut frame = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1024., 800.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    panel.ui(ui, &session, Selection::default(), false);
                },
            );
            out.textures_delta.clear();
            out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Send to Tonverk…" => {
                    Some(t.pos + t.galley.size() / 2.)
                }
                _ => None,
            })
        };
        frame(vec![]);
        let pos = frame(vec![]).unwrap();
        for pressed in [true, false] {
            frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        assert!(matches!(
            (multi, panel.send_to_tonverk.take()),
            (true, Some(Export::Multi(_))) | (false, Some(Export::Kit(_)))
        ));
    }
}
