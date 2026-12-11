//! Verify three reversible DN2 working-mixer gestures, restoring each one.
//! Usage: <exact port name> <track 1-16> <receive channel 1-16> <capture dir>
//!        --apply-and-restore
//! Uses the app's actual guarded write/readback path, not a separate sender.
use digi_core::device::{Device, PortRef, DN2};
use digi_midi::{list_inputs, list_outputs, ElektronDevice, PortBinding};
use digi_protocol::device::DeviceIdentity;
use digi_roll_studio::ui::mixer::{read_mixer, MixerIo, ReadJob};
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
    fn project_settings(&mut self, family: u8) -> Result<Vec<u8>, String> {
        let result = self
            .device
            .fetch_dump(
                family,
                digi_protocol::protocol::DUMP_PROJECT_SETTINGS_REQUEST,
                0,
            )
            .map_err(|e| e.to_string())?
            .payload;
        self.save("project-settings", &result)?;
        Ok(result)
    }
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
    fn track_sound(&mut self, track: u8) -> Result<Vec<u8>, String> {
        let result = self
            .device
            .fetch_kit_track_sound(track)
            .map_err(|e| e.to_string())?;
        self.save(&format!("sound-t{}", track + 1), &result)?;
        Ok(result)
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
fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 5 || args[4] != "--apply-and-restore" {
        return Err(
            "usage: <exact port> <track 1-16> <channel 1-16> <capture dir> --apply-and-restore"
                .into(),
        );
    }
    let track: usize = args[1].parse().map_err(|_| "invalid track")?;
    let channel: u8 = args[2].parse().map_err(|_| "invalid channel")?;
    if !(1..=16).contains(&track) || !(1..=16).contains(&channel) {
        return Err("track/channel outside 1-16".into());
    }
    let inputs = list_inputs().map_err(|e| e.to_string())?;
    let outputs = list_outputs().map_err(|e| e.to_string())?;
    let input = inputs
        .iter()
        .find(|p| p.name == args[0])
        .ok_or("input not found")?;
    let output = outputs
        .iter()
        .find(|p| p.name == args[0])
        .ok_or("output not found")?;
    let dir = PathBuf::from(&args[3]);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut model = Device::new("DN2", &DN2, 16);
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
    std::fs::write(io.dir.join("baseline.txt"), format!("{baseline:#?}"))
        .map_err(|e| e.to_string())?;
    let mut routing = MixerRouting::default();
    routing.channels[track - 1] = Some(channel);
    for field in [MixerField::Level, MixerField::Pan, MixerField::PatternMute] {
        let original = field
            .get(&baseline.tracks[track - 1])
            .ok_or("unavailable value")?;
        let value = match field {
            MixerField::Level => {
                if original < 127 {
                    original + 1
                } else {
                    126
                }
            }
            MixerField::Pan => {
                if original != 54 {
                    54
                } else {
                    64
                }
            }
            MixerField::PatternMute | MixerField::TrackMute | MixerField::GlobalMute => {
                1 - original
            }
        };
        let edit = MixerEdit {
            track: track - 1,
            field,
            value,
        };
        let after = apply_edit(
            &mut io,
            &job,
            &baseline,
            &routing,
            edit,
            &AtomicBool::new(false),
        )?;
        std::fs::write(
            io.dir.join(format!("after-{field:?}.txt")),
            format!("{after:#?}"),
        )
        .map_err(|e| e.to_string())?;
        println!("T{track} {field:?}: {original} -> {value}, verified");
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
            return Err("restore differs from baseline; stopped".into());
        }
        println!("T{track} {field:?}: restored {original}; all mixer values match baseline");
    }
    std::fs::write(io.dir.join("PASSED.txt"), "Level, pan and pattern mute each changed and restored through the app's apply_edit. All 16 tracks matched the baseline after every restore.\n").map_err(|e| e.to_string())?;
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("STOPPED: {e}");
        std::process::exit(1);
    }
}
