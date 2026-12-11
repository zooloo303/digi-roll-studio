//! Creates local hardware acceptance material through the production kit codec.
//! No MIDI is opened or sent. Open a generated session in the app to play it.
use digi_core::{model::Note, session::PatternRef, tonverk_kit::KitDraft, Project, Session};
use digi_protocol::tonverk_instrument::{SampleSlot, VelocityLayer, DRUM_PITCHES};
use digi_roll_studio::ui::tonverk_files::{diagnostics, export_bundle, import_kit};
use std::{fs, io::Write, path::Path, sync::Arc};

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    fs::File::create_new(path)?.write_all(bytes)?;
    Ok(())
}

fn tone(path: &Path, frequency: f64) -> Result<(), Box<dyn std::error::Error>> {
    let frames = 9_600u32;
    let size = frames * 2;
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes()); // PCM
    wav.extend(1u16.to_le_bytes()); // mono
    wav.extend(48_000u32.to_le_bytes());
    wav.extend(96_000u32.to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(size.to_le_bytes());
    for i in 0..frames {
        let t = f64::from(i) / 48_000.0;
        let envelope = (t / 0.005).min(1.0) * ((0.2 - t) / 0.03).clamp(0.0, 1.0);
        let sample =
            (0.16 * envelope * (std::f64::consts::TAU * frequency * t).sin() * f64::from(i16::MAX))
                as i16;
        wav.extend(sample.to_le_bytes());
    }
    write_new(path, &wav)
}

fn session_file(
    root: &Path,
    base: &Session,
    name: &str,
    track: usize,
    notes: Vec<Note>,
    kit: Option<Arc<KitDraft>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut session = base.clone();
    session.name = name.into();
    session.tempo_bpm = 90.0;
    session.tonverk_kit = kit;
    let id = session.devices[0].id;
    let pattern = session.device_mut(id).unwrap().pattern_mut(0).unwrap();
    let row = pattern.track_mut(track).unwrap();
    row.length_steps = 128;
    row.notes = notes;
    session.set_slot_in_scene(0, id, PatternRef::from_slot(0));
    let project = Project::new(session);
    let json = project.to_json_pretty()?;
    Project::from_json(&json)?;
    write_new(&root.join(format!("{name}.json")), json.as_bytes())?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 3 {
        return Err("Usage: tonverk_acceptance CONNECTION_SESSION NEW_DIRECTORY".into());
    }
    let base = Project::from_json(&fs::read_to_string(&args[1])?)?.session;
    if base.devices.len() != 1
        || base.devices[0].model.key != "TV"
        || base.devices[0].io.takes_clock
        || base.devices[0]
            .patterns
            .iter()
            .any(|p| p.tracks().iter().any(|t| !t.notes.is_empty()))
    {
        return Err("Use a blank Tonverk-only connection session with clock off".into());
    }
    let root = Path::new(&args[2]);
    fs::create_dir(root)?;
    let root = root.canonicalize()?;
    let sources = root.join("sources");
    fs::create_dir(&sources)?;
    let mut draft = KitDraft::default();
    draft.instrument.name = "DRS Layer RR Check".into();
    for slot in 0..8 {
        draft.labels[slot] = format!("Tone {}", slot + 1);
        for (layer_index, velocity) in [32u8, 112].into_iter().enumerate() {
            let mut layer = VelocityLayer::new(f64::from(velocity) / 127.0);
            for (variation, ratio) in [1.0, 1.25, 1.5].into_iter().enumerate() {
                let frequency =
                    220.0 * 2f64.powf(slot as f64 / 12.0) * (layer_index + 1) as f64 * ratio;
                let path = sources.join(format!(
                    "Slot{}-Layer{}-RR{}.wav",
                    slot + 1,
                    layer_index + 1,
                    variation + 1
                ));
                tone(&path, frequency)?;
                let reference = draft.add_asset(path);
                layer.sample_slots.push(SampleSlot::new(reference));
            }
            draft.zone_mut(slot).velocity_layers.push(layer);
        }
    }
    let bundle = root.join("DRS-Layer-RR-Check");
    export_bundle(&draft, &bundle)?;
    let reopened = import_kit(&bundle.join("Kit.eldrum"))?;
    let portable = import_kit(&bundle.join("Kit.drs-kit.json"))?;
    if reopened.instrument != portable.instrument || !diagnostics(&portable).is_empty() {
        return Err("Exported native mapping and portable draft failed verification".into());
    }
    let kit = Some(Arc::new(portable));
    session_file(
        &root,
        &base,
        "01-sequencer-track1",
        0,
        (0..4)
            .map(|i| Note::new(f64::from(i * 4), 60, 0.9, 64, 0.0))
            .collect(),
        None,
    )?;
    session_file(
        &root,
        &base,
        "02-kit-track8-slots",
        7,
        DRUM_PITCHES
            .iter()
            .enumerate()
            .flat_map(|(i, &pitch)| {
                [32, 112].into_iter().enumerate().map(move |(j, velocity)| {
                    Note::new((i * 8 + j * 4) as f64, pitch, 1.5, velocity, 0.0)
                })
            })
            .collect(),
        kit.clone(),
    )?;
    session_file(
        &root,
        &base,
        "03-kit-track8-round-robin",
        7,
        (0..12)
            .map(|i| Note::new(f64::from(i * 4), 60, 1.5, if i < 6 { 32 } else { 112 }, 0.0))
            .collect(),
        kit,
    )?;
    write_new(&root.join("README.txt"), b"DRS Tonverk hardware acceptance material\n\nGenerated tones: 48 kHz, mono PCM16, 200 ms, peak 0.16.\n8 subtracks; each has centres 32/127 and 112/127, 3 Forward variations.\nLow layer: root, major third, fifth. High layer: the same an octave higher.\nEach successive subtrack starts one semitone higher.\n\n01: four equal notes on channel 1 at 90 BPM; then silence until 128-step loop.\n02: channel 8, subtracks 1-8, low then high velocity on each.\n03: channel 8, subtrack 1, six low notes then six high notes.\nAll sessions use 128-step loops; STOP after the test passage. Clock is off.\n\nLoad the entire DRS-Layer-RR-Check folder on Tonverk before tests 02/03.\nAssign Kit.eldrum to the user-designated track 8. Hardware acceptance pending.\nDo not overwrite a sound you need. These sessions never send stored patterns.\n")?;
    println!(
        "Prepared and reopened 8 slots / 16 layers / 48 WAVs at {}",
        root.display()
    );
    Ok(())
}
