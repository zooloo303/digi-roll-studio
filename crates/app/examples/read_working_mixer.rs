// read_working_mixer — what a Digitone II or a Syntakt says its mixer is right
// now: each track's LEVEL, PAN and PATTERN mute, unsaved edits included.
//
//   cargo run -p digi_roll_studio --example read_working_mixer -- "Syntakt" [dir]
//
// **Read-only.** One identity request, one `0x6b` per track (its sound, for
// the pan), the working kit (`0x6a`, for the levels) and the working pattern
// (`0x69`, for the pattern mutes). Every request goes through
// `fetch_dump_matching`, whose `assert_request_opcode` refuses an opcode that
// stores. With a `dir`, the raw replies are written there, to compare a read
// before and after turning one thing on the box.

use std::path::PathBuf;

use digi_midi::{list_inputs, list_outputs, ElektronDevice, PortBinding};
use digi_protocol::params::{sound_pan, sound_pan_tracks};
use digi_protocol::protocol::{DUMP_WORKING_KIT_REQUEST, DUMP_WORKING_PATTERN_REQUEST};
use digi_protocol::working::{kit_levels, pattern_mutes};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let part = args.first().map(String::as_str).unwrap_or_else(|| {
        eprintln!("usage: <port name part> [dir]");
        std::process::exit(2);
    });
    let dir = args.get(1).map(PathBuf::from);
    if let Some(dir) = &dir {
        std::fs::create_dir_all(dir).expect("make the dir");
    }
    let inputs = list_inputs().expect("MIDI would not start");
    let outputs = list_outputs().expect("MIDI would not start");
    let input = inputs.iter().find(|p| p.name.contains(part)).unwrap_or_else(|| panic!("no MIDI in matching {part:?}"));
    let output = outputs.iter().find(|p| p.name == input.name).expect("no matching MIDI out");
    let mut device = ElektronDevice::open(&PortBinding::from(input), &PortBinding::from(output)).expect("open");
    let identity = device.identify().expect("identify");
    let family = identity.family.expect("a family byte");
    let kind = match identity.slug.as_str() {
        "digitone2" => "DN2",
        "syntakt" => "ST",
        other => {
            eprintln!("{other}: only the Digitone II and the Syntakt have a measured layout");
            std::process::exit(1);
        }
    };
    println!("{} — build {}, version {}", identity.name, identity.build, identity.version);
    let save = |name: &str, bytes: &[u8]| {
        if let Some(dir) = &dir {
            std::fs::write(dir.join(name), bytes).expect("write");
        }
    };

    let pans: Vec<Option<u8>> = (0..sound_pan_tracks(kind))
        .map(|t| {
            let payload = device.fetch_kit_track_sound(t as u8).ok()?;
            save(&format!("0x6b-t{}.bin", t + 1), &payload);
            sound_pan(kind, &payload)
        })
        .collect();
    let levels = device.fetch_working_state(family, DUMP_WORKING_KIT_REQUEST).ok().and_then(|(_, kit)| {
        save("0x6a-working-kit.bin", &kit);
        kit_levels(kind, &kit)
    });
    let (slot, mutes) = match device.fetch_working_state(family, DUMP_WORKING_PATTERN_REQUEST) {
        Ok((index, pattern)) => {
            save("0x69-working-pattern.bin", &pattern);
            (Some(index), pattern_mutes(kind, &pattern))
        }
        Err(_) => (None, None),
    };

    if let Some(slot) = slot {
        println!("working pattern: slot index {slot}");
    }
    let tracks = levels.as_ref().map_or(0, Vec::len).max(mutes.as_ref().map_or(0, Vec::len)).max(pans.len());
    println!("track  level  pan   pattern mute");
    for t in 0..tracks {
        let level = levels.as_ref().and_then(|l| l.get(t)).map_or("?".to_owned(), u8::to_string);
        let pan = pans.get(t).copied().flatten().map_or("—".to_owned(), |p| match p {
            64 => "C".to_owned(),
            p if p < 64 => format!("L{}", 64 - p),
            p => format!("R{}", p - 64),
        });
        let mute = mutes.as_ref().and_then(|m| m.get(t)).map_or("?", |&m| if m { "MUTED" } else { "" });
        println!("T{:<5} {level:>5}  {pan:<4}  {mute}", t + 1);
    }
}
