//! Inspect an extracted ProjectV19 snapshot. File reads and stdout only; no MIDI.
use digi_protocol::tonverk_project::{
    EventShape, GridPosition, Snapshot, SrcMachineCandidate, MAX_SNAPSHOT_BYTES,
};
use std::{collections::BTreeMap, fs::File, io::Read, path::PathBuf};

fn display(value: Option<impl std::fmt::Display>) -> String {
    value
        .map(|v| v.to_string())
        .unwrap_or_else(|| "unresolved".into())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut input = None;
    let mut json = false;
    let mut ticks_per_step = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--json" => json = true,
            "--ticks-per-step" => {
                let ticks = args
                    .next()
                    .ok_or("Missing ticks per step")?
                    .parse::<u32>()?;
                if ticks == 0 {
                    return Err("Ticks per step must be positive".into());
                }
                ticks_per_step = Some(ticks);
            }
            "--help" | "-h" => {
                println!("Usage: tonverk_project_inspect RECORDS.json [--json] [--ticks-per-step N]\nReads an extracted key/value snapshot, not a native project directory.\nNo import, playback or hardware access. Grid conversion is an explicit assumption.");
                return Ok(());
            }
            value if !value.starts_with('-') && input.is_none() => {
                input = Some(PathBuf::from(value))
            }
            _ => return Err(format!("Unknown or extra argument: {arg}").into()),
        }
    }
    let input = input.ok_or("Choose RECORDS.json; use --help for usage")?;
    if json && ticks_per_step.is_some() {
        return Err("JSON inventory preserves raw ticks; omit --ticks-per-step".into());
    }
    let mut text = String::new();
    File::open(input)?
        .take(MAX_SNAPSHOT_BYTES as u64 + 1)
        .read_to_string(&mut text)?;
    let snapshot = Snapshot::from_json(&text)?;
    let inventory = snapshot.inspect();
    if json {
        println!("{}", serde_json::to_string_pretty(&inventory)?);
        return Ok(());
    }
    println!("Tonverk saved-project inventory — observed subset, read-only");
    println!(
        "Schema: {}; {} raw records retained",
        inventory.schema.as_deref().unwrap_or("missing"),
        inventory.record_count
    );
    println!(
        "{} patterns; {} sequences; {} kit records; {} mappings; {} sample records",
        inventory.patterns.len(),
        inventory.sequences.len(),
        inventory.kits.len(),
        inventory.mapping_ids.len(),
        inventory.samples.len()
    );
    println!("All associations and compact event interpretations below are candidates.\nUnsupported modifiers and mapping bodies remain opaque. This inventory is not playable.\n");
    if let Some(ticks) = ticks_per_step {
        println!("Display assumption: {ticks} ticks/step. Step numbers below are one-based; source ticks remain unchanged.\n");
    }
    for pattern in &inventory.patterns {
        println!(
            "Pattern {} {:?}: length {} ticks, kit candidate {}",
            pattern.id,
            pattern.name.as_deref().unwrap_or("<undecoded>"),
            display(pattern.length_ticks),
            display(pattern.kit_candidate)
        );
        let kit = pattern
            .kit_candidate
            .and_then(|id| inventory.kits.iter().find(|k| k.id == id));
        for track in &pattern.tracks {
            let parent = kit.and_then(|k| {
                k.src_nodes
                    .iter()
                    .find(|n| n.physical_track_candidate == track.physical_index + 1)
            });
            println!(
                "  Track {}: sequence candidate {}; speed candidate {}; machine {}; mapping candidate {}",
                track.physical_index + 1,
                display(track.sequence_candidate),
                display(track.speed_candidate),
                parent
                    .map(|n| match n.machine_candidate {
                        Some(SrcMachineCandidate::SinglePlayer) => "Single Player candidate".into(),
                        Some(SrcMachineCandidate::MultiPlayer) => "Multi Player candidate".into(),
                        Some(SrcMachineCandidate::Subtracks) => "Subtracks candidate".into(),
                        None => n
                            .machine_selector_raw
                            .map(|raw| format!("unresolved (raw {raw})"))
                            .unwrap_or_else(|| "unresolved".into()),
                    })
                    .unwrap_or_else(|| "unresolved".into()),
                display(parent.and_then(|n| n.mapping_candidate))
            );
        }
    }
    for sequence in &inventory.sequences {
        let mut pitches = BTreeMap::<u8, usize>::new();
        let mut modifier_pitches = BTreeMap::new();
        let (mut unresolved, mut locks) = (0, 0);
        for event in &sequence.events {
            match event.candidate.as_ref().map(|c| &c.shape) {
                Some(EventShape::NoteCandidate {
                    explicit_pitch: Some(pitch),
                    ..
                }) => *pitches.entry(*pitch).or_default() += 1,
                Some(EventShape::LockOnlyCandidate) => locks += 1,
                Some(EventShape::NoteCandidate { .. }) => {
                    if let Some(pitch) = event.modifier_pitch_candidate {
                        modifier_pitches.insert(event.id, pitch);
                    } else {
                        unresolved += 1;
                    }
                }
                None => unresolved += 1,
            }
        }
        println!(
            "Sequence {}: length {} ticks; {} events / {} tick records; default note {}; raw default velocity {}; default duration {} ticks",
            sequence.id,
            display(sequence.length_ticks),
            sequence.events.len(),
            sequence.ticks.len(),
            display(sequence.default_note),
            display(sequence.default_velocity_raw),
            display(sequence.default_note_duration_ticks)
        );
        if !sequence.event_modifier_ids.is_empty() || !sequence.group_modifier_ids.is_empty() {
            println!(
                "  Modifier records by event {:?}, by group {:?}",
                sequence.event_modifier_ids, sequence.group_modifier_ids
            );
        }
        for pan in &sequence.group_pan_candidates {
            println!(
                "  Group {}: AMP PAN candidate, raw {}",
                pan.group, pan.raw_value
            );
        }
        for note in &sequence.group_note_candidates {
            println!(
                "  Group {}: raw duration candidate {}, raw velocity candidate {}",
                note.group,
                display(note.duration_raw),
                display(note.velocity_raw)
            );
        }
        if !sequence.events.is_empty() {
            println!("  Explicit pitch candidates: {pitches:?}; unresolved pitch/layout: {unresolved}; lock-only candidates: {locks}");
            if !modifier_pitches.is_empty() {
                println!("  Modifier pitch candidates by event: {modifier_pitches:?}");
            }
            for tick in &sequence.ticks {
                if tick.event_ids.as_ref().is_some_and(|ids| !ids.is_empty()) {
                    let grid = ticks_per_step
                        .map(|n| GridPosition::from_ticks(tick.position_ticks, n).unwrap());
                    let display = grid
                        .map(|g| {
                            format!(
                                " (step {}, remainder {} ticks)",
                                u64::from(g.step_index) + 1,
                                g.remainder_ticks
                            )
                        })
                        .unwrap_or_default();
                    println!(
                        "  tick {}{display}: events {:?}",
                        tick.position_ticks,
                        tick.event_ids.as_ref().unwrap()
                    );
                }
            }
        }
    }
    println!("\nDiagnostics ({}):", inventory.diagnostics.len());
    for d in &inventory.diagnostics {
        println!("  {} — {}: {}", d.code, d.key, d.message);
    }
    Ok(())
}
