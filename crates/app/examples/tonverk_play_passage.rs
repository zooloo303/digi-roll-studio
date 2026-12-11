//! Finite, note-only channel-8 playback for the isolated acceptance passages.
//! Requires --play-track8 explicitly; no clock, transport, CC or stored writes.
use digi_core::Project;
use std::{
    fs,
    time::{Duration, Instant},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 3 || args[1] != "--play-track8" {
        return Err(
            "Usage: tonverk_play_passage --play-track8 ISOLATED_SESSION (hardware must be idle)"
                .into(),
        );
    }
    let session = Project::from_json(&fs::read_to_string(&args[2])?)?.session;
    if session.devices.len() != 1
        || session.devices[0].model.key != "TV"
        || session.devices[0].io.takes_clock
        || session.tempo_bpm != 90.0
    {
        return Err("Expected isolated Tonverk acceptance session: clock off, 90 BPM".into());
    }
    let device = &session.devices[0];
    for (p, pattern) in device.patterns.iter().enumerate() {
        for (t, track) in pattern.tracks().iter().enumerate() {
            if (p != 0 || t != 7) && !track.notes.is_empty() {
                return Err("Notes outside pattern 0 / track 8".into());
            }
        }
    }
    let track = device.patterns[0].track(7).ok_or("Missing track 8")?;
    if track.channel != 7 || track.notes.is_empty() || track.notes.len() > 24 {
        return Err("Expected 1-24 notes on zero-based channel 7 (wire channel 8)".into());
    }
    for (i, note) in track.notes.iter().enumerate() {
        if note.step != (i * 4) as f64
            || ![1.5, 3.0].contains(&note.len)
            || note.micro != 0.0
            || note.pitch > 127
            || note.velocity == 0
            || note.velocity > 127
            || note.prob.is_some()
            || note.cond.is_some()
            || note.fill.is_some()
        {
            return Err("Expected evenly spaced unconditional diagnostic notes".into());
        }
    }
    let outputs = digi_midi::list_outputs()?;
    let ports: Vec<_> = outputs
        .iter()
        .filter(|p| p.name == "Elektron Tonverk")
        .collect();
    if ports.len() != 1 {
        return Err("Expected exactly one Elektron Tonverk output".into());
    }
    let mut port = digi_midi::open_output_by_name(&ports[0].name)?;
    println!(
        "Playing {}: {} notes, MIDI channel 8; no clock/transport/CC. Finite passage.",
        session.name,
        track.notes.len()
    );
    let start = Instant::now();
    for (i, note) in track.notes.iter().enumerate() {
        let onset = Duration::from_secs_f64(i as f64 * 2.0 / 3.0);
        if let Some(wait) = onset.checked_sub(start.elapsed()) {
            std::thread::sleep(wait);
        }
        port.send(&[0x97, note.pitch, note.velocity])?;
        std::thread::sleep(Duration::from_secs_f64(note.len / 6.0));
        port.send(&[0x87, note.pitch, 0])?;
        println!(
            "{}: pitch {}, velocity {}; note-off sent",
            i + 1,
            note.pitch,
            note.velocity
        );
    }
    println!("Completed; all note-offs sent. Audible result requires user confirmation.");
    Ok(())
}
