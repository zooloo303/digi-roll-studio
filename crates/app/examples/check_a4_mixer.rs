//! Read-only by default. Capture one A4 baseline, or apply ONE level/pan/mute
//! gesture through the real mixer safeguards, pause for visual inspection,
//! then restore it through the same safeguards. Never stores a kit/pattern.
//!
//! check_a4_mixer <new capture dir>
//! check_a4_mixer <new capture dir> <confirmed route.json> <track 1-4>
//!                 <level|pan|mute> <value 0-127> --apply-and-restore
//! --restore-unmuted instead permits only mute 0, for returning to a known
//! unmuted baseline after a physical mute-discovery probe.
use digi_core::device::{Device, PortRef, A4};
use digi_midi::{list_inputs, list_outputs, ElektronDevice, PortBinding};
use digi_protocol::device::DeviceIdentity;
use digi_roll_studio::ui::mixer::{read_mixer, MixerIo, MixerSnapshot, ReadJob};
use digi_roll_studio::ui::mixer_control::{
    apply_edit, MixerControlIo, MixerEdit, MixerField, MixerRouting,
};
use std::{path::PathBuf, sync::atomic::AtomicBool};

struct Capture {
    device: ElektronDevice,
    dir: PathBuf,
    sequence: usize,
}
impl Capture {
    fn save(&mut self, label: &str, bytes: &[u8]) -> Result<(), String> {
        self.sequence += 1;
        std::fs::write(
            self.dir.join(format!("{:03}-{label}.bin", self.sequence)),
            bytes,
        )
        .map_err(|e| e.to_string())
    }
}
impl MixerIo for Capture {
    fn identify(&mut self) -> Result<DeviceIdentity, String> {
        self.device.identify().map_err(|e| e.to_string())
    }
    fn working(&mut self, family: u8, request: u8) -> Result<(u8, Vec<u8>), String> {
        let result = self
            .device
            .fetch_working_state(family, request)
            .map_err(|e| e.to_string())?;
        self.save(
            &format!("working-{request:02x}-slot-{}", result.0),
            &result.1,
        )?;
        Ok(result)
    }
    fn track_sound(&mut self, _: u8) -> Result<Vec<u8>, String> {
        Err("A4 must read embedded kit sounds".into())
    }
}
impl MixerControlIo for Capture {
    fn control_change(&mut self, channel: u8, cc: u8, value: u8) -> Result<(), String> {
        self.save("outgoing-cc", &[0xb0 | channel, cc, value])?;
        self.device
            .send_control_change(channel, cc, value)
            .map_err(|e| e.to_string())
    }
}
fn summary(snapshot: &MixerSnapshot) -> String {
    let mut text = format!(
        "A4 OS {}, pattern {}, kit index {}\n",
        snapshot.version,
        digi_protocol::pattern::bank_name(snapshot.slot as usize),
        snapshot.a4.as_ref().unwrap().kit_slot
    );
    for (t, track) in snapshot.tracks.iter().enumerate() {
        text.push_str(&format!(
            "T{} {}: level {:?}, pan {:?}; track mute {:?}\n",
            t + 1,
            track.patch_name.as_deref().unwrap_or(""),
            track.level,
            track.pan,
            track.track_muted
        ));
    }
    text
}
fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 1
        && !(args.len() == 6
            && matches!(
                args[5].as_str(),
                "--apply-and-restore" | "--restore-unmuted"
            ))
    {
        return Err(
            "usage: <new dir> [<route.json> <track 1-4> <level|pan|mute> <value> --apply-and-restore]"
                .into(),
        );
    }
    let restore_unmuted = args.last().is_some_and(|arg| arg == "--restore-unmuted");
    let edit = if args.len() == 6 {
        let routing: MixerRouting =
            serde_json::from_slice(&std::fs::read(&args[1]).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let track: usize = args[2].parse().map_err(|_| "invalid track")?;
        if !(1..=4).contains(&track) {
            return Err("track must be 1–4".into());
        }
        routing.channel_for("A4", track - 1)?;
        let field = match args[3].as_str() {
            "level" => MixerField::Level,
            "pan" => MixerField::Pan,
            "mute" => MixerField::TrackMute,
            _ => return Err("only level, pan and track mute supported".into()),
        };
        let value: u8 = args[4].parse().map_err(|_| "invalid value")?;
        if value > 127 || (field == MixerField::TrackMute && value > 1) {
            return Err("value must be 0–127, or 0/1 for mute".into());
        }
        if restore_unmuted && (field != MixerField::TrackMute || value != 0) {
            return Err("--restore-unmuted only permits track mute value 0".into());
        }
        Some((
            routing,
            MixerEdit {
                track: track - 1,
                field,
                value,
            },
        ))
    } else {
        None
    };
    let dir = PathBuf::from(&args[0]);
    // Refuse reusing a capture directory: each baseline remains recoverable.
    std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let inputs = list_inputs().map_err(|e| e.to_string())?;
    let outputs = list_outputs().map_err(|e| e.to_string())?;
    let name = "Elektron Analog Four";
    let input = inputs
        .iter()
        .find(|p| p.name == name)
        .ok_or("dedicated A4 input missing")?;
    let output = outputs
        .iter()
        .find(|p| p.name == name)
        .ok_or("dedicated A4 output missing")?;
    let mut model = Device::new("A4", &A4, 16);
    model.io.input = Some(PortRef {
        id: input.id.clone(),
        name: input.name.clone(),
    });
    model.io.output = Some(PortRef {
        id: output.id.clone(),
        name: output.name.clone(),
    });
    std::fs::write(
        dir.join("connection.json"),
        serde_json::to_vec_pretty(&model.io).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    let job = ReadJob::for_device(&model)?;
    let device = ElektronDevice::open(&PortBinding::from(input), &PortBinding::from(output))
        .map_err(|e| e.to_string())?;
    let mut io = Capture {
        device,
        dir,
        sequence: 0,
    };
    let baseline = read_mixer(&mut io, &job)?;
    let text = summary(&baseline);
    std::fs::write(io.dir.join("baseline.txt"), &text).map_err(|e| e.to_string())?;
    println!("{text}");
    let Some((routing, edit)) = edit else {
        return Ok(());
    };
    let original = edit
        .field
        .get(&baseline.tracks[edit.track])
        .ok_or("value unavailable")?;
    if original == edit.value {
        return Err("requested value equals baseline; no check performed".into());
    }
    let intent = if restore_unmuted {
        format!(
            "T{}: restore the original pre-probe unmuted state (mute 0).\n",
            edit.track + 1
        )
    } else {
        format!(
            "T{} {:?}: baseline {original}, temporary {}. Restore to {original}.\n",
            edit.track + 1,
            edit.field,
            edit.value
        )
    };
    std::fs::write(io.dir.join("restore-instructions.txt"), &intent).map_err(|e| e.to_string())?;
    println!("{intent}");
    let after = apply_edit(
        &mut io,
        &job,
        &baseline,
        &routing,
        edit,
        &AtomicBool::new(false),
    )?;
    if restore_unmuted {
        std::fs::write(io.dir.join("RESTORED-UNMUTED.txt"), summary(&after))
            .map_err(|e| e.to_string())?;
        println!("Restored the original unmuted state after the manual mute probe; verified by readback.");
        return Ok(());
    }
    // A logging failure after sending must not skip restoration.
    let report = std::fs::write(io.dir.join("changed.txt"), summary(&after));
    println!("Readback verified only the requested mixer value changed. Check the A4 screen; press Return to restore.");
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    let restored = apply_edit(
        &mut io,
        &job,
        &after,
        &routing,
        MixerEdit {
            value: original,
            ..edit
        },
        &AtomicBool::new(false),
    )?;
    if restored != baseline {
        return Err("restored snapshot differs from baseline".into());
    }
    std::fs::write(
        io.dir.join("RESTORED.txt"),
        "Full working kit/pattern payloads and all six track-mute bits match baseline.\n",
    )
    .map_err(|e| e.to_string())?;
    println!("Restored {original}; full kit/pattern bytes and mute mask match baseline.");
    report.map_err(|e| format!("Restored successfully, but changed-state log failed: {e}"))?;
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("STOPPED: {e}. If a change was sent, inspect restore-instructions.txt; no blind retry or dump store is sent.");
        std::process::exit(1);
    }
}
