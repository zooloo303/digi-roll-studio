use super::*;
use digi_protocol::tonverk_instrument::Instrument;
use std::fs;

#[test]
fn assets_are_confined_and_missing_files_stay_unlinked() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    fs::create_dir(root.join("User")).unwrap();
    fs::write(root.join("User/hit.wav"), b"").unwrap();
    assert_eq!(
        asset(&root, "User/hit.wav").unwrap(),
        Some(root.join("User/hit.wav"))
    );
    assert_eq!(asset(&root, "Elektron/not-here.wav").unwrap(), None);
    for bad in [
        "/tmp/hit.wav",
        "User/../hit.wav",
        "User/missing/../../hit.wav",
        "User/a.txt",
        "User/C:\\a.wav",
        "System/private.wav",
    ] {
        assert!(asset(&root, bad).is_err());
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.path(), root.join("User/link")).unwrap();
        assert!(asset(&root, "User/link/missing.wav").is_err());
    }
}

#[test]
#[ignore = "local OS 1.5.1 captures, SD backup and DRS_TONVERK_PYTHON"]
fn backup_instruments() {
    use digi_core::Project;
    use std::collections::BTreeSet;
    let local = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local");
    let root = local
        .join("tonverk-sd-reader-backup-20261214/files")
        .canonicalize()
        .unwrap();
    let temp = tempfile::tempdir().unwrap();
    let destination = std::env::var_os("DRS_INSTRUMENT_BUNDLES")
        .map(PathBuf::from)
        .unwrap_or_else(|| temp.path().join("bundles"));
    fs::create_dir(&destination).unwrap();
    let mut seen = BTreeSet::new();
    let mut count = 0;
    let mut slots = 0;
    let mut session = Session::default();
    for folder in [
        "tonverk-controlled-captures-20261211",
        "tonverk-controlled-captures-20261212",
        "tonverk-p2-validation-20261212",
    ] {
        for dir in fs::read_dir(local.join(folder)).unwrap() {
            let path = dir.unwrap().path();
            let json = path.join("extracted/records.json");
            if !json.is_file() || path.to_string_lossy().contains("recheck") {
                continue;
            }
            count += 1;
            let snapshot = Arc::new(tonverk_project::read_snapshot(&json).unwrap());
            let catalogue = Catalogue::read(folder.into(), snapshot.clone()).unwrap();
            for (id, label) in catalogue.rows {
                label.details.unwrap();
                let checked = review(&snapshot, id, &root).unwrap();
                if !checked.issues.is_empty() {
                    check_audio_warnings(id, &checked);
                    continue;
                }
                let (kind, instrument) = snapshot.instrument(id).unwrap();
                if !seen.insert(instrument.name.clone()) {
                    continue;
                }
                let dest = destination.join(match instrument.name.as_str() {
                    "DRS Modes and Boundaries" => "Modes and Boundaries",
                    "DRS Spoken Acceptance" => "Spoken Acceptance",
                    "4 Toys" => "4 Toys",
                    "Anemone" => "Anemone",
                    "Chirp" => "Chirp",
                    _ => panic!("Unexpected instrument"),
                });
                let (reopened, assets) = match checked.draft {
                    Draft::Kit(d) => {
                        session.tonverk_kit = Some(d.clone());
                        tonverk_files::export_bundle(&d, &dest).unwrap();
                        let read = tonverk_files::import_kit(&dest.join("Kit.eldrum")).unwrap();
                        assert!(tonverk_files::diagnostics(&read).is_empty());
                        (read.instrument, d.assets.clone())
                    }
                    Draft::Multi(d) => {
                        session.tonverk_multi = Some(d.clone());
                        tonverk_multi::export_instrument(&d, &dest).unwrap();
                        let read = tonverk_multi::import_instrument(
                            &dest.join(format!("{}.elmulti", instrument.name)),
                        )
                        .unwrap();
                        assert!(tonverk_multi::diagnostics(&read).is_empty());
                        (read.instrument, d.assets.clone())
                    }
                };
                assert_eq!(reopened.key_zones.len(), instrument.key_zones.len());
                assert_eq!(
                    Project::from_json(&Project::new(session.clone()).to_json_pretty().unwrap())
                        .unwrap()
                        .session,
                    session
                );
                let raw = &snapshot.records()[&format!("/project/data/sample_mappings/{id:010}")];
                let Some(start) = raw.windows(12).position(|v| v == b"/mnt/sdcard/") else {
                    assert_eq!(id, 1);
                    continue;
                };
                let ext = if kind == InstrumentKind::Drum {
                    ".eldrum"
                } else {
                    ".elmulti"
                };
                let end = raw[start..]
                    .windows(ext.len())
                    .position(|v| v == ext.as_bytes())
                    .unwrap()
                    + start
                    + ext.len();
                let relative = std::str::from_utf8(&raw[start + 12..end]).unwrap();
                let source = asset_document(&root, relative);
                let mut original =
                    Instrument::parse(&fs::read_to_string(&source).unwrap(), kind).unwrap();
                assert_eq!(original.key_zones.len(), instrument.key_zones.len());
                for (a, b) in original.key_zones.iter_mut().zip(&instrument.key_zones) {
                    assert_eq!(a.velocity_layers.len(), b.velocity_layers.len());
                    for (l, r) in a.velocity_layers.iter_mut().zip(&b.velocity_layers) {
                        assert!(
                            // Project values are quantized to a byte.
                            (l.velocity - r.velocity).abs() <= 1.0 / 255.0 + 1e-7,
                            "{} vs {}",
                            l.velocity,
                            r.velocity
                        );
                        l.velocity = r.velocity;
                        for slot in &mut l.sample_slots {
                            let path = source.parent().unwrap().join(&slot.sample);
                            slot.sample = path
                                .strip_prefix(&root)
                                .unwrap()
                                .to_str()
                                .unwrap()
                                .to_owned();
                            assert_eq!(assets[&slot.sample], path);
                            slots += 1;
                        }
                    }
                }
                assert_eq!(original, instrument);
            }
        }
    }
    assert_eq!((count, seen.len(), slots), (44, 5, 96));
    // A ready-to-open local session containing both instrument types and
    // the unmodified snapshots for switching between all six mappings.
    use digi_core::{device::TONVERK, tonverk_import::Preview, Device, PatternRef};
    let mut example = Session::default();
    let device = example.add_device(Device::new("Tonverk", &TONVERK, 16));
    for (dest, folder) in ["27-multi-player", "28-multi-change"].iter().enumerate() {
        let path = local
            .join("tonverk-controlled-captures-20261212")
            .join(folder)
            .join("extracted/records.json");
        let snapshot = Arc::new(tonverk_project::read_snapshot(&path).unwrap());
        Preview::new(folder, snapshot.clone())
            .unwrap()
            .apply(
                &mut example,
                device,
                &[(2, PatternRef::from_slot(dest))].into(),
            )
            .unwrap();
        if dest == 1 {
            let Draft::Kit(kit) = review(&snapshot, 4, &root).unwrap().draft else {
                panic!()
            };
            let Draft::Multi(multi) = review(&snapshot, 5, &root).unwrap().draft else {
                panic!()
            };
            example.tonverk_kit = Some(kit);
            example.tonverk_multi = Some(multi);
        }
    }
    let json = Project::new(example.clone()).to_json_pretty().unwrap();
    assert_eq!(Project::from_json(&json).unwrap().session, example);
    fs::write(destination.join("Project instruments.json"), json).unwrap();
    let mut projects = 0;
    for entry in fs::read_dir(root.join("User/Projects")).unwrap() {
        let path = entry.unwrap().path();
        if !path.join("CURRENT").is_file() {
            continue;
        }
        projects += 1;
        let snapshot = Arc::new(tonverk_project::read_snapshot(&path).unwrap());
        for (id, label) in Catalogue::read("SD".into(), snapshot.clone()).unwrap().rows {
            label.details.unwrap();
            let checked = review(&snapshot, id, &root).unwrap();
            if !checked.issues.is_empty() {
                check_audio_warnings(id, &checked);
                continue;
            }
        }
    }
    assert_eq!(projects, 5);
    println!("{count} snapshots, {projects} native projects, {slots} matching source slots, {} exported instruments",seen.len());
}

fn asset_document(root: &Path, relative: &str) -> PathBuf {
    assert!(relative.starts_with("User/") || relative.starts_with("Elektron/"));
    let path = root.join(relative).canonicalize().unwrap();
    assert!(path.starts_with(root));
    path
}

fn check_audio_warnings(id: u32, review: &Review) {
    // The unnamed native user kit has seven unsupported source WAVs and
    // a 24-bit factory WAV with a partial frame. Preserve all eight links.
    assert_eq!(id, 1);
    let Draft::Kit(d) = &review.draft else {
        panic!()
    };
    assert_eq!(d.assets.len(), 8);
    assert_eq!(review.issues.len(), 8);
    assert_eq!(
        review
            .issues
            .iter()
            .filter(|s| s.contains("48 kHz"))
            .count(),
        7
    );
    assert!(review
        .issues
        .iter()
        .any(|s| s.contains("complete audio frames")));
}

#[test]
fn browser_waits_for_an_explicit_draft_replacement() {
    use eframe::egui;
    let root = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let session = Session {
        tonverk_kit: Some(Default::default()),
        ..Default::default()
    };
    let snapshot = Arc::new(Snapshot::from_records(Vec::new()).unwrap());
    let mut kit = KitDraft::default();
    kit.instrument.name = "Selected kit".into();
    let mut browser = Browser {
        project: Some(Catalogue {
            card: None,
            source: "Save".into(),
            snapshot,
            rows: [(
                0,
                Entry::read(InstrumentKind::Drum, &kit.instrument, Ok(())),
            )]
            .into(),
            banks: BTreeMap::new(),
            unlinked: vec![0],
        }),
        root: Some(root.path().to_owned()),
        selected: Some(Pick {
            id: 0,
            origin: None,
        }),
        review: Some(Review {
            stage: None,
            draft: Draft::Kit(Arc::new(kit)),
            issues: vec![],
        }),
        ..Default::default()
    };
    let mut frame = |events| {
        let mut opened = None;
        let mut output = ctx.run_ui(
            egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(640., 700.),
                )),
                ..Default::default()
            },
            |ui| {
                opened = browser.ui(ui, &session);
            },
        );
        output.textures_delta.clear();
        let button = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text() == "Replace Tonverk kit draft" => {
                Some(t.pos + t.galley.size() / 2.)
            }
            _ => None,
        });
        (button, opened)
    };
    let (button, opened) = frame(vec![]);
    assert!(opened.is_none());
    let pos = button.unwrap();
    let click = |pressed| {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    };
    assert!(frame(click(true)).1.is_none());
    let Some(Draft::Kit(draft)) = frame(click(false)).1 else {
        panic!("No draft")
    };
    assert_eq!(draft.instrument.name, "Selected kit");
    assert!(browser.review.is_none());
}

#[test]
fn usb_list_shows_only_saved_projects_without_a_session_source() {
    use eframe::egui;
    let temp = tempfile::tempdir().unwrap();
    for folder in [
        "User/Projects/My project",
        "User/Projects/.hidden",
        "User/Projects/No save",
        "User/Drum Sets",
        "User/Multi-sampled Instruments",
    ] {
        fs::create_dir_all(temp.path().join(folder)).unwrap();
    }
    for name in ["My project", ".hidden"] {
        fs::write(
            temp.path().join("User/Projects").join(name).join("CURRENT"),
            "MANIFEST-01",
        )
        .unwrap();
    }
    let card = Card::detect(temp.path().to_owned()).unwrap();
    let mut browser = Browser {
        disks: Some(vec![usb::Disk::read(card)]),
        ..Default::default()
    };
    let session = Session::default();
    let ctx = egui::Context::default();
    let draw = |browser: &mut Browser| {
        let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
            assert!(browser.ui(ui, &session).is_none());
        });
        frame.textures_delta.clear();
        frame
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let text = draw(&mut browser);
    assert!(
        text.contains("From Tonverk") && text.contains("My project"),
        "{text}"
    );
    assert!(!text.contains("No save") && !text.contains(".hidden"));
    assert!(!text.contains("Choose sample root"));
    browser.disks = Some(vec![]);
    assert!(draw(&mut browser).contains("USB Disk Mode"));
}

#[test]
fn usb_staging_cleans_up_on_cancel_and_survives_accept() {
    let parent = tempfile::tempdir().unwrap();
    let create = || Review {
        stage: Some(tempfile::tempdir_in(parent.path()).unwrap()),
        draft: Draft::Kit(Default::default()),
        issues: vec![],
    };
    let pending = create();
    let path = pending.stage.as_ref().unwrap().path().to_owned();
    drop(pending);
    assert!(!path.exists());
    let review = create();
    let path = review.stage.as_ref().unwrap().path().to_owned();
    let _draft = review.accept();
    assert!(path.exists());
}

#[test]
#[ignore = "DRS_TEST_TONVERK_BACKUP points to a card or local copy, plus DRS_TONVERK_PYTHON"]
fn usb_mapping_import_leaves_patterns_and_project_sources_untouched() {
    use std::collections::BTreeSet;
    let root = PathBuf::from(std::env::var_os("DRS_TEST_TONVERK_BACKUP").unwrap());
    let card = Card::detect(root.clone()).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let mut total = 0;
    let mut wavs = 0;
    let mut session = Session::default();
    let mut expected = session.clone();
    for name in card.projects().unwrap() {
        let project = Catalogue::from_card(card.clone(), name.clone()).unwrap();
        for (id, label) in &project.rows {
            let label = match &label.details {
                Ok(summary) => format!("{} · {summary}", label.name),
                Err(error) => {
                    // Missing source files must disable only their own mapping.
                    let (_, instrument) = project.snapshot.instrument(*id).unwrap();
                    let missing: BTreeSet<_> = instrument
                        .key_zones
                        .iter()
                        .flat_map(|zone| &zone.velocity_layers)
                        .flat_map(|layer| &layer.sample_slots)
                        .filter(|slot| !root.join(&slot.sample).is_file())
                        .map(|slot| &slot.sample)
                        .collect();
                    assert!(
                        !missing.is_empty()
                            && error.contains(&format!("{} missing WAV", missing.len())),
                        "{error}"
                    );
                    assert!(
                        usb::prepare(&card, &name, &project.snapshot, *id, temp.path()).is_err()
                    );
                    println!("{name} · unavailable · {error}");
                    continue;
                }
            };
            let review = usb::prepare(&card, &name, &project.snapshot, *id, temp.path()).unwrap();
            let stage = review.stage.as_ref().unwrap().path().to_owned();
            let issues = review.issues.len();
            let paths = match review.accept() {
                Draft::Kit(kit) => {
                    session.tonverk_kit = Some(kit.clone());
                    kit.assets.clone()
                }
                Draft::Multi(multi) => {
                    session.tonverk_multi = Some(multi.clone());
                    multi.assets.clone()
                }
            };
            assert!(!paths.is_empty());
            assert_eq!(fs::read_dir(&stage).unwrap().count(), paths.len());
            for (reference, local) in &paths {
                assert!(local.starts_with(&stage));
                assert!(fs::read(local).unwrap() == fs::read(root.join(reference)).unwrap());
            }
            expected.tonverk_kit = session.tonverk_kit.clone();
            expected.tonverk_multi = session.tonverk_multi.clone();
            assert_eq!(session, expected);
            let saved = digi_core::Project::new(session.clone()).to_json().unwrap();
            assert_eq!(
                digi_core::Project::from_json(&saved).unwrap().session,
                session
            );
            println!(
                "{name} · {label} · {} WAVs verified · {issues} warnings",
                paths.len()
            );
            total += 1;
            wavs += paths.len();
        }
    }
    assert!(total > 0);
    println!("{total} mappings · {wavs} verified copies · no session patterns or sources added");
}

// Exercise a real packed mapping with a missing sample, then a removed project
// after the sample copy. Neither failure should publish assets or a draft.
#[test]
fn usb_missing_wav_and_disappearing_project_leave_no_draft_or_files() {
    use digi_protocol::tonverk_project::RawRecord;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("card");
    for folder in [
        "User/Projects",
        "User/Drum Sets",
        "User/Multi-sampled Instruments",
    ] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    let card = Card::detect(root.clone()).unwrap();
    let library = temp.path().join("library");
    let snapshot = Snapshot::from_records(
        [
            ("/project/tag", b"ProjectV19".as_slice()),
            ("/project/data/signal_flow_version", &[59, 0, 0, 0]),
            ("/project/data/samples/0000000001", b"\x02\x0cUser/hit.wav"),
            (
                "/project/data/sample_mappings/0000000000",
                &[
                    2, 1, 60, 0, 0, 112, 66, 1, 64, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 3, b'K',
                    b'i', b't',
                ],
            ),
        ]
        .into_iter()
        .map(|(key, bytes)| RawRecord {
            key: key.into(),
            value_hex: bytes.iter().map(|b| format!("{b:02x}")).collect(),
        })
        .collect(),
    )
    .unwrap();
    let load = || {
        usb::prepare(&card, "Saved", &snapshot, 0, &library)
            .err()
            .unwrap()
    };
    assert!(load().contains("Missing WAV"));
    assert_eq!(fs::read_dir(&library).unwrap().count(), 0);
    fs::write(root.join("User/hit.wav"), b"sample").unwrap();
    assert!(load().contains("no longer available"));
    assert_eq!(fs::read_dir(&library).unwrap().count(), 0);
    let forbidden = root.join("User/cache");
    assert!(usb::prepare(&card, "Saved", &snapshot, 0, &forbidden).is_err());
    assert!(!forbidden.exists());
    fs::rename(&root, temp.path().join("unplugged")).unwrap();
    assert!(load().contains("disconnected"));
    assert!(!root.exists());
}

#[test]
fn audio_grid_selects_exact_kit_and_track_and_keeps_unlinked_instruments() {
    use digi_protocol::tonverk_project::RawRecord;
    let mut records = vec![];
    let mut put = |key: String, bytes: &[u8]| {
        records.push(RawRecord {
            key,
            value_hex: bytes.iter().map(|b| format!("{b:02x}")).collect(),
        })
    };
    put("/project/tag".into(), b"ProjectV19");
    put(
        "/project/data/signal_flow_version".into(),
        &59u32.to_le_bytes(),
    );
    put(
        "/project/data/samples/0000000001".into(),
        b"\x02\x0cUser/hit.wav",
    );
    for (id, name) in [(0, "Hit"), (1, "Alt"), (2, "Old")] {
        let mut mapping = vec![
            2, 1, 60, 0, 0, 112, 66, 1, 64, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 3,
        ];
        mapping.extend(name.as_bytes());
        put(format!("/project/data/sample_mappings/{id:010}"), &mapping);
    }
    for (slot, name) in [
        (0, "Intro"),
        (1, "  "),
        (2, "Drop"),
        (16, "Chorus"),
        (31, "Bridge"),
        (127, "Outro"),
    ] {
        let base = format!("/project/data/patterns/{slot:05}");
        put(format!("{base}/tag"), b"PatternV2");
        put(format!("{base}/data/metadata/tag"), b"PatternMetadataV2");
        put(format!("{base}/data/metadata/data/name"), name.as_bytes());
    }
    // A full bank alongside the sparse ones, all eight tracks in every slot.
    for slot in 32..48 {
        put(
            format!("/project/data/patterns/{slot:05}/tag"),
            b"PatternV2",
        );
        let kit = format!("/project/data/kits/{slot:05}");
        put(format!("{kit}/tag"), b"KitV2");
        for track in 1..=8 {
            let src = format!("{kit}/data/presets/{:05}", 100 * track + 4);
            put(format!("{src}/tag"), b"NodePresetV3");
            put(format!("{src}/data/parameters/00000"), &2f32.to_le_bytes());
            put(format!("{src}/data/parameters/00168"), &0f32.to_le_bytes());
        }
    }
    for kit in [0, 1, 2, 16, 31, 127, 5] {
        put(format!("/project/data/kits/{kit:05}/tag"), b"KitV2");
    }
    for (kit, track, selector, id) in [
        (0, 1, 2f32, 0f32),
        (0, 8, 2., 1.),
        (1, 1, 2., 0.),
        (1, 3, 0., 2.),
        (2, 4, 2., 1.),
        (16, 1, 2., 1.),
        (31, 2, 2., 1.),
        (127, 8, 2., 0.),
        (5, 2, 2., 0.),
    ] {
        let prefix = format!("/project/data/kits/{kit:05}");
        let src = format!("{prefix}/data/presets/{:05}", 100 * track + 4);
        put(format!("{src}/tag"), b"NodePresetV3");
        put(
            format!("{src}/data/parameters/00000"),
            &selector.to_le_bytes(),
        );
        put(format!("{src}/data/parameters/00168"), &id.to_le_bytes());
    }
    put("/project/data/kits/00126/tag".into(), b"KitV2");
    let snapshot = Arc::new(Snapshot::from_records(records).unwrap());
    let project = Catalogue::read("Test project".into(), snapshot).unwrap();
    assert_eq!(project.banks.len(), 5);
    assert_eq!(project.unlinked, vec![2]);
    let mut browser = Browser {
        project: Some(project),
        ..Default::default()
    };
    let session = Session::default();
    let ctx = egui::Context::default();
    let draw = |b: &mut Browser, width, events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 1000.),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                assert!(b.ui(ui, &session).is_none());
                assert!(
                    ui.min_rect().width() <= width + 1.,
                    "width {width} {:?}",
                    ui.min_rect()
                );
            },
        );
        out.textures_delta.clear();
        out.shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(t) => {
                    Some((t.galley.text().to_owned(), t.pos + t.galley.size() / 2.))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let labels = draw(&mut browser, 729., vec![]);
    for expected in [
        "T1",
        "T8",
        "A01",
        "A02",
        "A03",
        "Intro",
        "Drop",
        "A",
        "B",
        "H",
        "Other kits",
        "Single Player",
        "Other instruments",
    ] {
        assert!(
            labels.iter().any(|(s, _)| s == expected),
            "{expected} {labels:?}"
        );
    }
    assert!(!labels.iter().any(|(s, _)| s == "T9" || s == "Kit 128"));
    let hits: Vec<_> = labels.iter().filter(|(s, _)| s == "Hit").collect();
    assert_eq!(hits.len(), 2);
    assert!(hits[1].1.x > hits[0].1.x + 150.);
    let click = |b: &mut Browser, width, pos| {
        for pressed in [true, false] {
            draw(
                b,
                width,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        draw(b, width, vec![])
    };
    let point = |s: &str| labels.iter().find(|(text, _)| text == s).unwrap().1;
    assert!((point("Intro").x - point("A01").x).abs() < 2.);
    assert!((point("Drop").x - point("A03").x).abs() < 2.);
    assert!(point("Intro").y > point("A01").y && point("Intro").y < point("T1").y);
    let picked = click(&mut browser, 729., hits[1].1);
    assert!(picked.iter().any(|(s, _)| s == "A02  ·  T1"));
    assert_eq!(
        browser.selected,
        Some(Pick {
            id: 0,
            origin: Some((1, 1))
        })
    );
    let narrow = draw(&mut browser, 330., vec![]);
    assert!(narrow.iter().any(|(s, _)| s == "A02"));
    let next = narrow.iter().find(|(s, _)| s == "Next").unwrap().1;
    let last = click(&mut browser, 330., next);
    assert!(last.iter().any(|(s, _)| s == "A03"));
    assert!(browser.selected.is_none());
    draw(&mut browser, 729., vec![]);
    for (bank, expected, absent) in [
        ("B", vec!["B01", "B16", "Chorus", "Bridge"], "A01"),
        ("H", vec!["H16", "Outro"], "B16"),
        ("Other kits", vec!["Kit 6"], "A06"),
        ("A", vec!["A01", "A02", "A03"], "Kit 6"),
    ] {
        let page = click(&mut browser, 729., point(bank));
        for label in expected {
            assert!(
                page.iter().any(|(s, _)| s == label),
                "Missing {label} in {bank}: {page:?}"
            );
        }
        assert!(!page.iter().any(|(s, _)| s == absent));
    }

    let mut page = click(&mut browser, 729., point("C"));
    for start in [1, 5, 9, 13] {
        for index in start..start + 4 {
            assert!(page.iter().any(|(s, _)| *s == format!("C{index:02}")));
        }
        for track in 1..=8 {
            assert!(page.iter().any(|(s, _)| *s == format!("T{track}")));
        }
        assert_eq!(page.iter().filter(|(s, _)| s == "Hit").count(), 8 * 4);
        if start < 13 {
            let next = page.iter().find(|(s, _)| s == "Next").unwrap().1;
            page = click(&mut browser, 729., next);
        }
    }
    let last = page.iter().rev().find(|(s, _)| s == "Hit").unwrap().1;
    let picked = click(&mut browser, 729., last);
    assert!(picked.iter().any(|(s, _)| s == "C16  ·  T8"));
    let back = click(&mut browser, 729., point("A"));
    assert!(browser.selected.is_none());
    assert!(back.iter().any(|(s, _)| s == "A01"));
}
