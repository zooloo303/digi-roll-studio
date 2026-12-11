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
            panel.tonverk_visible = true;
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
