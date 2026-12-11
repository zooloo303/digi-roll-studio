//! Prepare the remaining Tonverk kit checks. Never opens or sends MIDI.
use digi_core::{model::Note, session::PatternRef, tonverk_kit::KitDraft, Project, Session};
use digi_protocol::tonverk_instrument::DRUM_PITCHES;
use digi_roll_studio::ui::tonverk_files::{diagnostics, export_bundle, import_kit};
use std::{fs, io::Write, path::Path, sync::Arc};

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    fs::File::create_new(path)?.write_all(bytes)?;
    Ok(())
}

fn save_passage(
    root: &Path,
    base: &Session,
    kit: &KitDraft,
    name: &str,
    events: &[(u8, u8)],
) -> Result<(), Box<dyn std::error::Error>> {
    let mut session = base.clone();
    session.name = name.into();
    session.tempo_bpm = 90.0;
    session.tonverk_kit = Some(Arc::new(kit.clone()));
    let id = session.devices[0].id;
    let pattern = session.device_mut(id).unwrap().pattern_mut(0).unwrap();
    let row = pattern.track_mut(7).unwrap();
    row.channel = 7; // Stored MIDI channels are zero-based: wire channel 8.
    row.length_steps = 128;
    row.notes = events
        .iter()
        .enumerate()
        .map(|(i, &(pitch, velocity))| {
            let length = if kit.instrument.name == "DRS Spoken Acceptance" {
                3.0
            } else {
                1.5
            };
            Note::new((i * 4) as f64, pitch, length, velocity, 0.0)
        })
        .collect();
    session.set_slot_in_scene(0, id, PatternRef::from_slot(0));
    let json = Project::new(session).to_json_pretty()?;
    Project::from_json(&json)?;
    write_new(&root.join(format!("{name}.json")), json.as_bytes())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 4 && args.len() != 5 {
        return Err(
            "Usage: tonverk_acceptance_followup TONVERK_SESSION REEXPORTED_KIT NEW_DIRECTORY [SPEECH_FOLDER]"
                .into(),
        );
    }
    let mut base = Project::from_json(&fs::read_to_string(&args[1])?)?.session;
    if base.devices.len() != 1
        || base.devices[0].model.key != "TV"
        || base.devices[0].io.takes_clock
    {
        return Err("Use a Tonverk-only session with clock off".into());
    }
    // Build isolated passages; no notes from the user's working session survive.
    for pattern in &mut base.devices[0].patterns {
        let pattern = Arc::make_mut(pattern);
        for index in 0..pattern.tracks().len() {
            pattern.track_mut(index).unwrap().notes.clear();
        }
    }
    let captured = import_kit(Path::new(&args[2]))?;
    let layers = &captured
        .zone(0)
        .ok_or("Missing diagnostic subtrack 1")?
        .velocity_layers;
    if layers.len() != 2 || layers.iter().any(|layer| layer.sample_slots.len() != 3) {
        return Err("Expected the two-layer, three-variation diagnostic kit".into());
    }
    let root = Path::new(&args[3]);
    fs::create_dir(root)?;
    let root = root.canonicalize()?;
    let mut draft = captured.clone();
    draft.instrument.name = "DRS Modes and Boundaries".into();
    let speech = args.get(4).map(|folder| {
        draft.instrument.name = "DRS Spoken Acceptance".into();
        ["one", "two", "three", "low", "high"]
            .map(|word| draft.add_asset(Path::new(folder).join(format!("{word}-spoken.wav"))))
    });
    let modes = ["Forward", "PingPong", "Reverse", "Random", "RandomNoRepeat"];
    for (slot, mode) in modes.iter().enumerate() {
        let mut layer = layers[0].clone();
        layer.strategy = (*mode).into();
        if let Some(ref refs) = speech {
            for (sample, reference) in layer.sample_slots.iter_mut().zip(refs.iter()) {
                sample.sample = reference.clone();
            }
        }
        draft.zone_mut(slot).velocity_layers = vec![layer];
        draft.labels[slot] = (*mode).into();
    }
    for slot in 5..8 {
        let mut pair = layers.clone();
        for layer in &mut pair {
            layer.sample_slots.truncate(1);
            layer.strategy = "Forward".into();
        }
        if let Some(ref refs) = speech {
            pair[0].sample_slots[0].sample = refs[3].clone();
            pair[1].sample_slots[0].sample = refs[4].clone();
        }
        if slot != 6 {
            pair[0].velocity = 32.0 / 127.0;
            pair[1].velocity = if slot == 5 {
                112.0 / 127.0
            } else {
                96.0 / 127.0
            };
        }
        draft.zone_mut(slot).velocity_layers = pair;
    }
    draft.labels[5] = "Authored midpoint 72".into();
    draft.labels[6] = "Native midpoint ~71.72".into();
    draft.labels[7] = "Authored midpoint 64".into();
    let bundle = root.join(if speech.is_some() {
        "DRS-Spoken-Acceptance"
    } else {
        "DRS-Modes-Boundaries"
    });
    export_bundle(&draft, &bundle)?;
    let portable = import_kit(&bundle.join("Kit.drs-kit.json"))?;
    let native = import_kit(&bundle.join("Kit.eldrum"))?;
    if portable.instrument != native.instrument || !diagnostics(&portable).is_empty() {
        return Err("Bundle did not reopen cleanly".into());
    }
    save_passage(
        &root,
        &base,
        &captured,
        "07-reexport-reload",
        &DRUM_PITCHES
            .iter()
            .flat_map(|&pitch| [(pitch, 32), (pitch, 112)])
            .collect::<Vec<_>>(),
    )?;
    for (slot, mode) in modes.iter().enumerate() {
        let count = if slot >= 3 { 24 } else { 12 };
        save_passage(
            &root,
            &base,
            &portable,
            &format!("{:02}-{mode}", slot + 8),
            &vec![(DRUM_PITCHES[slot], 64); count],
        )?;
    }
    for (slot, velocities, name) in [
        (
            5,
            vec![32, 112, 70, 71, 72, 73, 74, 72, 72, 72, 72, 72],
            "13-authored-boundary-72",
        ),
        (
            6,
            vec![32, 112, 70, 71, 72, 73, 74, 72, 72, 72, 72, 72],
            "14-native-boundary",
        ),
        (
            7,
            vec![32, 96, 62, 63, 64, 65, 66, 64, 64, 64, 64, 64],
            "15-authored-boundary-64",
        ),
    ] {
        save_passage(
            &root,
            &base,
            &portable,
            name,
            &velocities
                .into_iter()
                .map(|v| (DRUM_PITCHES[slot], v))
                .collect::<Vec<_>>(),
        )?;
    }
    save_passage(
        &root,
        &base,
        &portable,
        "16-forward-reset-four-notes",
        &[(60, 64); 4],
    )?;
    let edges: Vec<_> = [(69, 72, 73), (71, 72, 73), (72, 64, 65)]
        .into_iter()
        .flat_map(|(pitch, low, high)| (0..3).flat_map(move |_| [(pitch, low), (pitch, high)]))
        .collect();
    save_passage(&root, &base, &portable, "17-boundary-edge-pairs", &edges)?;
    if speech.is_some() {
        for (name, pitch, low, high) in [
            ("20-authored-edge", 69, 71, 72),
            ("21-native-edge", 71, 71, 72),
            ("22-authored-64-edge", 72, 63, 64),
        ] {
            let events: Vec<_> = (0..4).flat_map(|_| [(pitch, low), (pitch, high)]).collect();
            save_passage(&root, &base, &portable, name, &events)?;
        }
    }
    let sounds = if speech.is_some() {
        "Spoken samples: slots 1-5 say one/two/three; slots 6-8 say low/high. Notes last 500 ms."
    } else {
        "Tone samples: slots 1-5 use low/middle/high; slots 6-8 use low/octave-high. Notes last 250 ms."
    };
    let instructions = format!(
        r#"Tonverk follow-up acceptance: channel 8, clock off, 90 BPM.
{sounds}

07 uses the original DRS-Reexport-Hardware kit: eight low/high pairs.
08-17 use {bundle_name}/Kit.eldrum.
Slots 1-5: Forward, PingPong, Reverse, Random, RandomNoRepeat.
08-10: 12 notes; 11-12: 24 notes.
13 (slot 6): 32,112,70,71,72,73,74,72,72,72,72,72.
14 (slot 7): same velocities, captured native centres.
15 (slot 8): 32,96,62,63,64,65,66,64,64,64,64,64.
16: four Forward notes; compare after pause and after instrument reload.
17: three pairs of 72/73 on slot 6, then slot 7, then 64/65 on slot 8.
Spoken mode also creates 20/21: four pairs of 71/72 on slots 6/7;
22: four pairs of 63/64 on slot 8.

Use tonverk_play_passage --play-track8 SESSION for a finite note-only passage.
If using the app sequencer, STOP before its 128-step loop repeats (~21.3s).
Hardware must be idle/not recording. No hardware transport reset is tested.
Midpoint probes are candidate ties only. Capture native exports and observed
results; do not infer hardware conversion or tie-breaking from DRS math.
All results remain PENDING until observed.
"#,
        bundle_name = bundle.file_name().unwrap().to_string_lossy()
    );
    write_new(&root.join("README.txt"), instructions.as_bytes())?;
    println!(
        "Prepared and reopened follow-up bundle and passages at {}. No MIDI sent.",
        root.display()
    );
    Ok(())
}
