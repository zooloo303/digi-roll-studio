//! Read-only A4 mute investigation: capture working kit, pattern, project
//! settings and global settings twice. No CC, store or save operation exists.
//! Usage: read_a4_mute_state <new capture directory>
use digi_midi::{list_inputs, list_outputs, ElektronDevice, PortBinding};
use std::path::PathBuf;
fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 1 {
        return Err("usage: <new capture directory>".into());
    }
    let dir = PathBuf::from(&args[0]);
    std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let inputs = list_inputs().map_err(|e| e.to_string())?;
    let outputs = list_outputs().map_err(|e| e.to_string())?;
    let name = "Elektron Analog Four";
    let input = inputs
        .iter()
        .find(|p| p.name == name)
        .ok_or("A4 input missing")?;
    let output = outputs
        .iter()
        .find(|p| p.name == name)
        .ok_or("A4 output missing")?;
    let mut device = ElektronDevice::open(&PortBinding::from(input), &PortBinding::from(output))
        .map_err(|e| e.to_string())?;
    let identity = device.identify().map_err(|e| e.to_string())?;
    if identity.slug != "analogfour" {
        return Err("not an A4".into());
    }
    std::fs::write(dir.join("identity.txt"), format!("{identity:#?}"))
        .map_err(|e| e.to_string())?;
    let family = identity.family.ok_or("no family")?;
    let mut previous = Vec::new();
    for round in 0..2 {
        for (i, request) in [0x68, 0x6a, 0x6c, 0x6d].into_iter().enumerate() {
            let (slot, bytes) = device
                .fetch_working_state(family, request)
                .map_err(|e| e.to_string())?;
            std::fs::write(
                dir.join(format!("round{round}-{request:02x}-slot{slot}.bin")),
                &bytes,
            )
            .map_err(|e| e.to_string())?;
            if round == 0 {
                println!("{request:02x}: slot {slot}, {} bytes", bytes.len());
                previous.push((slot, bytes));
            } else if previous[i] != (slot, bytes.clone()) {
                let changed: Vec<_> = previous[i]
                    .1
                    .iter()
                    .zip(&bytes)
                    .enumerate()
                    .filter_map(|(at, (a, b))| (a != b).then_some((at, *a, *b)))
                    .collect();
                println!(
                    "{request:02x}: slot {} -> {slot}; changed bytes {changed:?}",
                    previous[i].0
                );
            }
        }
    }
    println!("Both rounds captured; any changing bytes are reported above. No changes sent.");
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("STOPPED: {e}");
        std::process::exit(1);
    }
}
