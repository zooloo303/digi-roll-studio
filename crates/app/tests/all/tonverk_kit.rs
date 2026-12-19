use digi_core::{tonverk_kit::KitDraft, Session};
use digi_protocol::tonverk_instrument::{Instrument, InstrumentKind};
use digi_roll_studio::ui::{presets::PresetsPanel, tonverk_files::*, tracks::Selection};
use eframe::egui;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
};

const FIXTURE: &str =
    include_str!("../../../protocol/tests/fixtures/tonverk-synthetic-layered.eldrum");
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "drs-tonverk-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Independently constructed PCM RIFF with distinguishable channel data.
fn wave(channels: u16, bits: u16) -> Vec<u8> {
    let align = channels * bits / 8;
    let data: Vec<u8> = (0..32 * usize::from(align))
        .map(|i| (i * 7) as u8)
        .collect();
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36u32 + data.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&channels.to_le_bytes());
    wav.extend_from_slice(&48000u32.to_le_bytes());
    wav.extend_from_slice(&(48000u32 * u32::from(align)).to_le_bytes());
    wav.extend_from_slice(&align.to_le_bytes());
    wav.extend_from_slice(&bits.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
    wav.extend(data);
    wav
}

fn filesystem_fixture() -> String {
    // Windows forbids double quotes in filenames. The protocol tests retain
    // the original quoted filename; disk tests keep Unicode and spaces.
    FIXTURE.replace("café \"two\".wav", "café two.wav")
}

fn source(temp: &Temp) -> PathBuf {
    let dir = temp.0.join("source");
    fs::create_dir(&dir).unwrap();
    for (name, channels, bits) in [
        ("soft.wav", 1, 16),
        ("café two.wav", 2, 24),
        ("shared.wav", 2, 16),
    ] {
        fs::write(dir.join(name), wave(channels, bits)).unwrap();
    }
    fs::write(dir.join("original.eldrum"), filesystem_fixture()).unwrap();
    dir.join("original.eldrum")
}

#[test]
fn tonverk_bundle_is_portable_and_preserves_audio_layers_order_regions_and_labels() {
    let temp = Temp::new();
    let input = source(&temp);
    let mut draft = import_kit(&input).unwrap();
    draft.labels[0] = "Soft kick".into();
    assert!(diagnostics(&draft).is_empty());
    let dest = temp.0.join("bundle");
    export_bundle(&draft, &dest).unwrap();
    assert_eq!(fs::read_to_string(&input).unwrap(), filesystem_fixture());
    let mapping = fs::read_to_string(dest.join("Kit.eldrum")).unwrap();
    let exported = Instrument::parse(&mapping, InstrumentKind::Drum).unwrap();
    assert_eq!(exported.key_zones.len(), 2);
    assert_eq!(exported.key_zones[0].velocity_layers.len(), 2);
    assert_eq!(
        exported.key_zones[0].velocity_layers[0].sample_slots.len(),
        3
    );
    let mut expected = draft.instrument.clone();
    for (old, new) in expected
        .key_zones
        .iter_mut()
        .flat_map(|z| &mut z.velocity_layers)
        .flat_map(|l| &mut l.sample_slots)
        .zip(
            exported
                .key_zones
                .iter()
                .flat_map(|z| &z.velocity_layers)
                .flat_map(|l| &l.sample_slots),
        )
    {
        assert_eq!(
            fs::read(&draft.assets[&old.sample]).unwrap(),
            fs::read(dest.join(&new.sample)).unwrap()
        );
        old.sample = new.sample.clone();
    }
    assert_eq!(exported, expected);
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(dest.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["assets"].as_array().unwrap().len(), 3); // shared regions and cross-slot reuse
    assert_eq!(manifest["hardware_validated"], false);
    for asset in manifest["assets"].as_array().unwrap() {
        let bytes = fs::read(dest.join(asset["file"].as_str().unwrap())).unwrap();
        assert_eq!(asset["sha256"], format!("{:x}", Sha256::digest(&bytes)));
    }
    let moved = temp.0.join("moved kit");
    fs::rename(dest, &moved).unwrap();
    fs::remove_dir_all(input.parent().unwrap()).unwrap();
    let reopened = import_kit(&moved.join("Kit.drs-kit.json")).unwrap();
    assert_eq!(reopened.labels[0], "Soft kick");
    assert!(diagnostics(&reopened).is_empty());
    export_bundle(&reopened, &temp.0.join("again")).unwrap();
}

#[test]
fn tonverk_missing_assets_are_repairable_and_failed_exports_leave_no_bundle() {
    let temp = Temp::new();
    let input = source(&temp);
    fs::remove_file(input.parent().unwrap().join("shared.wav")).unwrap();
    let mut draft = import_kit(&input).unwrap();
    assert!(diagnostics(&draft).iter().any(|e| e.contains("shared.wav")));
    let dest = temp.0.join("missing");
    assert!(export_bundle(&draft, &dest).is_err());
    assert!(!dest.exists());
    let replacement = temp.0.join("replacement.wav");
    fs::write(&replacement, wave(2, 24)).unwrap();
    draft.assets.insert("shared.wav".into(), replacement);
    export_bundle(&draft, &dest).unwrap();
    fs::write(dest.join("sentinel"), b"keep").unwrap();
    assert!(export_bundle(&draft, &dest).is_err());
    assert_eq!(fs::read(dest.join("sentinel")).unwrap(), b"keep");
}

#[test]
fn tonverk_paths_cannot_escape_the_selected_kit_folder() {
    let temp = Temp::new();
    for reference in [
        "../outside.wav",
        "/outside.wav",
        "C:\\outside.wav",
        "\\\\server\\audio.wav",
    ] {
        fs::write(
            temp.0.join("bad.eldrum"),
            FIXTURE.replace("soft.wav", reference),
        )
        .unwrap();
        assert!(import_kit(&temp.0.join("bad.eldrum")).is_err());
    }
    #[cfg(unix)]
    {
        let outside = Temp::new();
        fs::write(outside.0.join("audio.wav"), wave(1, 16)).unwrap();
        std::os::unix::fs::symlink(&outside.0, temp.0.join("link")).unwrap();
        fs::write(
            temp.0.join("bad.eldrum"),
            FIXTURE.replace("soft.wav", "link/audio.wav"),
        )
        .unwrap();
        assert!(import_kit(&temp.0.join("bad.eldrum")).is_err());
    }
}

#[test]
fn tonverk_audio_headers_are_checked_without_converting_or_normalizing() {
    let temp = Temp::new();
    let path = temp.0.join("test.wav");
    for (channels, bits) in [(1, 16), (2, 16), (1, 24), (2, 24)] {
        fs::write(&path, wave(channels, bits)).unwrap();
        let info = inspect_wave(&path).unwrap();
        assert_eq!(
            (info.channels, info.bits, info.frames),
            (channels, bits, 32)
        );
    }
    for bytes in [
        wave(3, 16),
        wave(1, 8),
        wave(1, 32),
        wave(1, 16)[..45].to_vec(),
        b"not a WAV".to_vec(),
    ] {
        fs::write(&path, bytes).unwrap();
        assert!(inspect_wave(&path).is_err());
    }
    let mut wrong_rate = wave(1, 16);
    wrong_rate[24..28].copy_from_slice(&44100u32.to_le_bytes());
    fs::write(&path, wrong_rate).unwrap();
    assert!(inspect_wave(&path).unwrap_err().contains("48 kHz"));
}

#[test]
fn tonverk_invalid_trim_offsets_refuse_export_without_touching_source() {
    let temp = Temp::new();
    let input = source(&temp);
    fs::write(
        &input,
        filesystem_fixture().replace("trim-end = 16", "trim-end = 9999"),
    )
    .unwrap();
    let draft = import_kit(&input).unwrap();
    let destination = temp.0.join("invalid");
    assert!(export_bundle(&draft, &destination)
        .unwrap_err()
        .contains("outside"));
    assert!(!destination.exists());
    assert!(fs::read_to_string(input).unwrap().contains("9999"));
}

#[test]
fn tonverk_workspace_renders_without_devices_and_keeps_drafts_stable() {
    for fixture in [
        FIXTURE,
        include_str!("../../../protocol/tests/fixtures/tonverk-os151-layered-roundtrip.eldrum"),
    ] {
        for width in [330.0, 640.0, 1100.0] {
            let mut panel = PresetsPanel::default();
            let session = Session {
                tonverk_kit: Some(Arc::new(KitDraft {
                    instrument: Instrument::parse(fixture, InstrumentKind::Drum).unwrap(),
                    ..KitDraft::default()
                })),
                ..Session::default()
            };
            let ctx = egui::Context::default();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 1200.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let out = panel.ui(ui, &session, Selection::default(), false);
                assert!(
                    out.tonverk_kit.is_none(),
                    "Drawing must not edit or quantize imported centres"
                );
                assert!(
                    ui.min_rect().width() <= width,
                    "workspace overflow at {width}: {:?}",
                    ui.min_rect()
                );
                if width >= 1100.0 {
                    assert!(
                        ui.min_rect().height() < 750.0,
                        "Velocity tester must not be pushed below the editing area: {:?}",
                        ui.min_rect()
                    );
                }
            });
            output.textures_delta.clear();
        }
    }
}

mod multisample {
    use super::*;
    use digi_roll_studio::ui::tonverk_multi::Source;

    const SINGLE: &str =
        "<region> sample=..\\My Keys.wav lokey=0 hikey=127 pitch_keycenter=60 end=32";

    fn fixture(temp: &Temp, text: &str) -> PathBuf {
        let presets = temp.0.join("presets");
        fs::create_dir(&presets).unwrap();
        let path = presets.join("Keys.sfz");
        fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn portable_export_passes_through_48k_and_refuses_overwrite_or_changed_sfz() {
        let temp = Temp::new();
        let path = fixture(&temp, SINGLE);
        let original = wave(1, 16);
        fs::write(temp.0.join("My Keys.wav"), &original).unwrap();
        let source = Source::open(&temp.0, &path).unwrap();
        let out = temp.0.join("output");
        assert_eq!(source.export("Keys", &out).unwrap()["converted"], 0);
        assert!(source.export("Keys", &out).is_err());
        let native = Instrument::parse(
            &fs::read_to_string(out.join("Keys.elmulti")).unwrap(),
            InstrumentKind::Multi,
        )
        .unwrap();
        let slot = &native.key_zones[0].velocity_layers[0].sample_slots[0];
        assert_eq!(fs::read(out.join(&slot.sample)).unwrap(), original);
        fs::write(path, "changed").unwrap();
        let second = temp.0.join("second");
        assert!(source
            .export("Keys", &second)
            .unwrap_err()
            .contains("SFZ changed"));
        assert!(!second.exists());
    }

    #[test]
    fn failed_second_asset_removes_partial_output_and_leaves_source_intact() {
        let temp = Temp::new();
        let path = fixture(
            &temp,
            &format!(
                "{}\n<region> sample=..\\Other.wav lokey=61 hikey=127 pitch_keycenter=61 end=33",
                SINGLE.replace("hikey=127", "hikey=60")
            ),
        );
        let first = temp.0.join("My Keys.wav");
        fs::write(&first, wave(2, 24)).unwrap();
        let source = Source::open(&temp.0, &path).unwrap();
        let out = temp.0.join("output");
        assert!(source.export("Keys", &out).is_err());
        assert!(!out.exists());
        fs::write(temp.0.join("Other.wav"), wave(1, 16)).unwrap();
        assert!(source.export("Keys", &out).unwrap_err().contains("end 33"));
        assert!(!out.exists());
        assert_eq!(fs::read(first).unwrap(), wave(2, 24));
    }

    #[test]
    fn reject_escaping_relative_and_symlink_paths() {
        let temp = Temp::new();
        let path = fixture(&temp, SINGLE);
        let out = temp.0.join("output");
        fs::write(temp.0.join("My Keys.wav"), wave(1, 16)).unwrap();
        let root = path.parent().unwrap();
        let source = Source::open(root, &path).unwrap();
        assert!(source
            .export("Keys", &out)
            .unwrap_err()
            .contains("inside the library"));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(temp.0.join("My Keys.wav"), root.join("link.wav")).unwrap();
            fs::write(&path, SINGLE.replace("..\\My Keys.wav", "link.wav")).unwrap();
            let source = Source::open(root, &path).unwrap();
            assert!(source
                .export("Keys", &out)
                .unwrap_err()
                .contains("inside the library"));
        }
        assert!(!out.exists());
    }

    #[test]
    fn mono_pcm16_resampling_pads_odd_data_and_rejects_clipping() {
        let temp = Temp::new();
        let path = fixture(&temp, SINGLE);
        let mut wav = wave(1, 16);
        wav[24..28].copy_from_slice(&44100u32.to_le_bytes());
        wav[28..32].copy_from_slice(&88200u32.to_le_bytes());
        wav[44..].fill(0);
        wav[44..46].copy_from_slice(&(-2048i16).to_le_bytes());
        let input = temp.0.join("My Keys.wav");
        fs::write(&input, &wav).unwrap();
        let out = temp.0.join("output");
        let source = Source::open(&temp.0, &path).unwrap();
        source.export("Keys", &out).unwrap();
        let target = out.join("Key-060.wav");
        let info = inspect_wave(&target).unwrap();
        assert_eq!((info.frames, info.channels, info.bits), (35, 1, 24));
        let bytes = fs::read(target).unwrap();
        assert_eq!(bytes.len(), 44 + 35 * 3 + 1);
        assert_eq!(&bytes[44..47], &[0, 0, 248]);
        for sample in wav[44..].chunks_exact_mut(2) {
            sample.copy_from_slice(&i16::MAX.to_le_bytes());
        }
        fs::write(&input, &wav).unwrap();
        let second = temp.0.join("second");
        assert!(source.export("Keys", &second).unwrap_err().contains("clip"));
        assert!(!second.exists());
    }

    #[test]
    fn stereo_resample_matches_analytic_sines_without_phase_shift_or_gain_change() {
        let temp = Temp::new();
        let path = fixture(&temp, &SINGLE.replace("end=32", "end=1470"));
        let mut wav = wave(2, 24);
        wav.truncate(44);
        for (offset, v) in [
            (4, 36u32 + 1470 * 6),
            (24, 44100),
            (28, 44100 * 6),
            (40, 1470 * 6),
        ] {
            wav[offset..offset + 4].copy_from_slice(&v.to_le_bytes());
        }
        let signal = |i: usize, rate: f64, frequency: f64| {
            (2.0 * std::f64::consts::PI * frequency * i as f64 / rate).sin() * 2_000_000.0
        };
        for i in 0..1470 {
            for hz in [440.0, 12000.0] {
                wav.extend_from_slice(&(signal(i, 44100.0, hz).round() as i32).to_le_bytes()[..3]);
            }
        }
        let input = temp.0.join("My Keys.wav");
        fs::write(&input, &wav).unwrap();
        assert!(inspect_wave(&input).is_err());
        let out = temp.0.join("output");
        let source = Source::open(&temp.0, &path).unwrap();
        assert_eq!(source.export("Keys", &out).unwrap()["converted"], 1);
        let target = out.join("Key-060.wav");
        let info = inspect_wave(&target).unwrap();
        assert_eq!(
            (info.frames, info.sample_rate, info.channels, info.bits),
            (1600, 48000, 2, 24)
        );
        let bytes = fs::read(target).unwrap();
        for i in 80..1520 {
            for (channel, hz) in [440.0, 12000.0].into_iter().enumerate() {
                let j = 44 + 6 * i + channel * 3;
                let sample = i32::from_le_bytes([0, bytes[j], bytes[j + 1], bytes[j + 2]]) >> 8;
                assert!((sample as f64 - signal(i, 48000.0, hz)).abs() < 20.0);
            }
        }
        assert_eq!(fs::read(input).unwrap(), wav);
    }
}

mod multi_editor {
    use super::*;
    use digi_core::{tonverk_multi::MultiDraft, Project};
    use digi_roll_studio::ui::{
        recovery::Recovery,
        tonverk_multi::{diagnostics, export_instrument, import_instrument, Source},
    };
    const MULTI: &str =
        include_str!("../../../protocol/tests/fixtures/tonverk-synthetic-pitched.elmulti");

    #[test]
    fn portable_native_draft_and_recovery_keep_loops_centres_and_both_instruments() {
        let temp = Temp::new();
        let path = temp.0.join("test.elmulti");
        // Fit the native loop inside the 32-frame test WAV on LF and CRLF checkouts.
        let mapping = MULTI
            .replace("loop-start = 100", "loop-start = 10")
            .replace("loop-end = 300", "loop-end = 30");
        fs::write(&path, &mapping).unwrap();
        for key in [47, 48] {
            fs::write(temp.0.join(format!("Key-{key:03}.wav")), wave(2, 24)).unwrap();
        }
        let draft = import_instrument(&path).unwrap();
        let issues = diagnostics(&draft);
        assert!(issues.is_empty(), "{issues:?}");
        let crlf = mapping.lines().collect::<Vec<_>>().join("\r\n");
        fs::write(&path, crlf).unwrap();
        assert_eq!(import_instrument(&path).unwrap(), draft);
        let dir = temp.0.join("portable");
        export_instrument(&draft, &dir).unwrap();
        assert!(export_instrument(&draft, &dir).is_err());
        let moved = temp.0.join("moved");
        fs::rename(dir, &moved).unwrap();
        for ext in ["elmulti", "drs-multi.json"] {
            let reimport = import_instrument(&moved.join(format!("Two keys.{ext}"))).unwrap();
            assert_eq!(reimport.instrument, draft.instrument);
            assert!(reimport
                .assets
                .values()
                .all(|p| p.starts_with(moved.canonicalize().unwrap())));
            assert!(diagnostics(&reimport).is_empty());
        }
        let session = Session {
            tonverk_kit: Some(Arc::new(KitDraft::default())),
            tonverk_multi: Some(Arc::new(draft)),
            ..Default::default()
        };
        let recovery = Recovery::at(temp.0.join("recovery"));
        recovery.write(&session, None).unwrap();
        let found = recovery.find().unwrap().unwrap();
        assert_eq!(Project::from_json(&found.json).unwrap().session, session);
    }

    #[test]
    fn sfz_zone_edit_export_reimport_retains_intent_and_detects_replaced_audio() {
        let temp = Temp::new();
        let path = temp.0.join("Simple.sfz");
        fs::write(
            &path,
            "<region> sample=one.wav lokey=0 hikey=127 pitch_keycenter=60 end=32 volume=-6",
        )
        .unwrap();
        let wav = temp.0.join("one.wav");
        let mut bytes = wave(1, 16);
        bytes[44..].fill(0);
        bytes[24..28].copy_from_slice(&44100u32.to_le_bytes());
        bytes[28..32].copy_from_slice(&88200u32.to_le_bytes());
        fs::write(&wav, &bytes).unwrap();
        let mut d = Source::open(&temp.0, &path)
            .unwrap()
            .draft("Simple")
            .unwrap();
        d.move_zone(60, 72).unwrap();
        let out = temp.0.join("converted");
        export_instrument(&d, &out).unwrap();
        let again = import_instrument(&out.join("Simple.drs-multi.json")).unwrap();
        assert_eq!(again.sources["Key-072.wav"].root, 60);
        assert_eq!(again.instrument.key_zones[0].pitch, 72);
        assert_eq!(again.omitted, d.omitted);
        assert_eq!(inspect_wave(&out.join("Key-072.wav")).unwrap().frames, 35);
        export_instrument(&again, &temp.0.join("again")).unwrap();
        bytes[44] ^= 1;
        fs::write(&wav, bytes).unwrap();
        let changed = temp.0.join("changed");
        assert!(export_instrument(&d, &changed)
            .unwrap_err()
            .contains("changed since import"));
        assert!(!changed.exists());
    }

    #[test]
    fn native_missing_or_invalid_samples_are_repairable_but_cannot_export() {
        let temp = Temp::new();
        let path = temp.0.join("test.elmulti");
        for invalid in ["../escape.wav", "/tmp/escape.wav", "C:\\other.wav"] {
            fs::write(&path, MULTI.replace("Key-047.wav", invalid)).unwrap();
            assert!(import_instrument(&path).is_err());
        }
        fs::write(&path, MULTI).unwrap();
        let draft = import_instrument(&path).unwrap();
        assert_eq!(diagnostics(&draft).len(), 2);
        fs::write(temp.0.join("Key-047.wav"), wave(1, 16)).unwrap();
        let dest = temp.0.join("invalid");
        assert!(export_instrument(&draft, &dest).is_err());
        assert!(!dest.exists());
    }

    #[test]
    fn multi_panel_keeps_large_mappings_unchanged_at_all_widths() {
        let mut d = MultiDraft::default();
        for note in 24..=111 {
            d.add_zone(note).unwrap();
            let key =
                d.add_asset(format!("/test/{note}-long-filename example for layout.wav").into());
            let layer = &mut d.instrument.key_zones.last_mut().unwrap().velocity_layers[0];
            layer.velocity = 0.49411768;
            layer
                .sample_slots
                .push(digi_protocol::tonverk_instrument::SampleSlot::new(key));
        }
        let s = Session {
            tonverk_multi: Some(Arc::new(d)),
            ..Default::default()
        };
        for width in [330., 640., 700., 1100.] {
            let mut panel = PresetsPanel::default();
            panel.tonverk_tab = digi_roll_studio::ui::presets::TonverkTab::Multi;
            let ctx = egui::Context::default();
            for _ in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 1200.),
                    )),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    let out = panel.ui(ui, &s, Selection::default(), false);
                    assert!(out.tonverk_kit.is_none() && out.tonverk_multi.is_none());
                    assert!(
                        ui.min_rect().width() <= width,
                        "overflow at {width}: {:?}",
                        ui.min_rect()
                    );
                    if width >= 700. {
                        assert!(ui.min_rect().height() <= 760., "height {:?}", ui.min_rect());
                    }
                });
                output.textures_delta.clear();
            }
        }
    }
}

#[test]
fn kit_builder_routes_only_tv_to_instrument_tabs_with_or_without_midi() {
    use digi_core::device::{Device, A4, DN2, TONVERK};
    use digi_protocol::preset_index::PresetIndex;
    use std::collections::HashMap;

    for with_tv in [true, false] {
        let mut session = Session::default();
        session.add_device(Device::new("DN2", &DN2, 16));
        session.add_device(Device::new("A4", &A4, 16));
        if with_tv {
            session.add_device(Device::new("TV", &TONVERK, 16));
        }
        let temp = Temp::new();
        let mut panel = PresetsPanel::with_store(PresetIndex::at(&temp.0));
        let ctx = egui::Context::default();
        let mut selection = Selection {
            device: 0,
            track: 12,
        };
        let mut frame = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1050., 980.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let out = panel.ui(ui, &session, selection, false);
                    assert!(out.tonverk_kit.is_none() && out.tonverk_multi.is_none());
                    if let Some(next) = out.selection {
                        selection = next;
                    }
                },
            );
            output.textures_delta.clear();
            let labels = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => {
                        Some((t.galley.text().to_owned(), t.pos + t.galley.size() / 2.))
                    }
                    _ => None,
                })
                .collect::<HashMap<_, _>>();
            (labels, selection)
        };
        let (mut labels, _) = frame(vec![]);
        assert!(labels.contains_key("Kit Builder") && labels.contains_key("Kit tracks"));
        assert!(!labels.contains_key("Device presets") && !labels.contains_key("Multi Player"));
        for (button, expected, device) in [
            ("TV", "Create kit", if with_tv { 2 } else { 0 }),
            (
                "Multi Player",
                "Build a Multi Player instrument",
                if with_tv { 2 } else { 0 },
            ),
            (
                "Project instruments",
                "From Tonverk",
                if with_tv { 2 } else { 0 },
            ),
            ("DN2", "Kit tracks", 0),
            ("A4", "Kit tracks", 1),
            ("TV", "From Tonverk", if with_tv { 2 } else { 1 }),
            ("Tonverk kit", "Create kit", if with_tv { 2 } else { 1 }),
        ] {
            let pos = labels[button];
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
            let (next, focus) = frame(vec![]);
            labels = next;
            assert_eq!(focus.device, device, "{button}");
            if button == "A4" {
                assert_eq!(focus.track, 5);
            }
            assert!(
                labels.contains_key(expected),
                "missing {expected} after {button}"
            );
            let tv = expected != "Kit tracks";
            assert_eq!(labels.contains_key("Kit tracks"), !tv);
            assert_eq!(labels.contains_key("Project instruments"), tv);
            assert_eq!(
                labels.contains_key("Send to Tonverk…"),
                tv && expected != "From Tonverk"
            );
        }
    }
}
