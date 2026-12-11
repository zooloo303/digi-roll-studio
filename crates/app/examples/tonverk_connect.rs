//! Named-port connection check. Sends nothing by default; --identity sends one
//! standard MIDI identity inquiry; --note sends one brief note with its note-off.
//! No transport, CCs, dumps, sample assignment or stored-pattern writes.
use digi_core::{device::PortRef, Project, Session};
use digi_midi::{list_inputs, list_outputs, ElektronDevice, PortBinding};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let inputs = list_inputs()?;
    let outputs = list_outputs()?;
    let candidates: Vec<_> = inputs
        .iter()
        .filter(|p| p.slug == Some("tonverk"))
        .collect();
    if candidates.len() != 1 {
        return Err("Expected exactly one Tonverk input port".into());
    }
    let input = candidates[0];
    let matching: Vec<_> = outputs.iter().filter(|p| p.name == input.name).collect();
    if matching.len() != 1 {
        return Err("Expected exactly one matching Tonverk output port".into());
    }
    let output = matching[0];
    let connection = ElektronDevice::open(&PortBinding::from(input), &PortBinding::from(output))?;
    let mut session = Session::default();
    let id = session.connect_tonverk_ports(
        PortRef {
            id: input.id.clone(),
            name: input.name.clone(),
        },
        PortRef {
            id: output.id.clone(),
            name: output.name.clone(),
        },
    )?;
    let device = session.device(id).unwrap();
    println!(
        "Opened {} (input {}, output {})",
        input.name, input.id, output.id
    );
    println!(
        "DRS: {} physical tracks, {} note tracks; clock {}, pattern transfer {}",
        device.model.num_tracks,
        device.model.note_tracks,
        device.io.takes_clock,
        device.model.can_fetch_patterns()
    );
    println!("Identity/OS not read; this is an OS-named MIDI connection.");
    if let Some(pair) = args.windows(2).find(|w| w[0] == "--session") {
        let path = std::path::Path::new(&pair[1]);
        use std::io::Write;
        let mut file = std::fs::File::create_new(path)?;
        file.write_all(Project::new(session).to_json_pretty()?.as_bytes())?;
        println!("Saved isolated connection session: {}", path.display());
    }
    drop(connection);
    if args.iter().any(|a| a == "--identity") {
        let mut inbox = digi_midi::SysExInbox::open(&input.name)?;
        let mut port = digi_midi::open_output_by_name(&output.name)?;
        port.send(&[0xf0, 0x7e, 0x7f, 0x06, 0x01, 0xf7])?;
        std::thread::sleep(std::time::Duration::from_secs(2));
        let frames = inbox.drain();
        println!(
            "Standard identity inquiry: {} response frame(s)",
            frames.len()
        );
        for frame in frames {
            println!("{:02x?}", frame);
        }
    }
    if let Some(pair) = args.windows(3).find(|w| w[0] == "--note") {
        let channel: u8 = pair[1].parse()?;
        let pitch: u8 = pair[2].parse()?;
        if !(1..=16).contains(&channel) || pitch > 127 {
            return Err("Use channel 1–16 and pitch 0–127".into());
        }
        let mut port = digi_midi::open_output_by_name(&output.name)?;
        port.send(&[0x90 | (channel - 1), pitch, 64])?;
        std::thread::sleep(std::time::Duration::from_millis(150));
        port.send(&[0x80 | (channel - 1), pitch, 0])?;
        println!("Sent note {pitch}, velocity 64, on channel {channel}, followed by note-off after 150 ms. Audible response requires user confirmation.");
    }
    Ok(())
}
