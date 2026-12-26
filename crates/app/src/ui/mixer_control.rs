//! Working mixer gestures use channel CCs, never pattern/kit dump stores.
//! Receive-channel assignments are user-supplied device configuration, distinct
//! from the sequencer's outgoing note channels and the box's Auto Channel.

use super::mixer::{read_after_edit, read_mixer, MixerIo, MixerSnapshot, MixerTrack, ReadJob};
use digi_core::device::PortRef;
use digi_midi::ElektronDevice;
use digi_protocol::params::{
    param_by_name, param_table_for, track_level_midi, track_mute_midi, track_pattern_mute_midi,
};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MixerField {
    Level,
    Pan,
    PatternMute,
    GlobalMute,
    TrackMute,
}

impl MixerField {
    pub fn get(self, track: &MixerTrack) -> Option<u8> {
        match self {
            Self::Level => track.level,
            Self::Pan => track.pan,
            Self::PatternMute => track.pattern_muted.map(u8::from),
            Self::GlobalMute => track.global_muted.map(u8::from),
            Self::TrackMute => track.track_muted.map(u8::from),
        }
    }
    pub fn set(self, track: &mut MixerTrack, value: u8) {
        match self {
            Self::Level => track.level = Some(value),
            Self::Pan => track.pan = Some(value),
            Self::PatternMute => track.pattern_muted = Some(value != 0),
            Self::GlobalMute => track.global_muted = Some(value != 0),
            Self::TrackMute => track.track_muted = Some(value != 0),
        }
    }
    pub fn cc(self, kind: &str) -> Option<u8> {
        match (kind, self) {
            ("DN2" | "A4", Self::Level) => track_level_midi(kind)?.cc,
            ("DN2" | "A4", Self::Pan) => param_by_name(param_table_for(kind), "amp.pan")?.midi.cc,
            // DN2 manual Appendix C.12: CC110 / NRPN1:109, 0=off, 1=muted.
            // CC94 is GLOBAL mute and must never be used for this control.
            ("DN2", Self::PatternMute) => track_pattern_mute_midi(kind)?.cc,
            ("DN2" | "ST", Self::GlobalMute) => track_mute_midi(kind)?.cc,
            ("A4", Self::TrackMute) => Some(94),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MixerEdit {
    pub track: usize,
    pub field: MixerField,
    pub value: u8,
}

pub trait MixerControlIo: MixerIo {
    fn control_change(&mut self, channel: u8, cc: u8, value: u8) -> Result<(), String>;
}
impl MixerControlIo for ElektronDevice {
    fn control_change(&mut self, channel: u8, cc: u8, value: u8) -> Result<(), String> {
        self.send_control_change(channel, cc, value)
            .map_err(|e| e.to_string())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MixerRouting {
    /// One-based MIDI receive channels. None means OFF / not configured.
    pub channels: [Option<u8>; 16],
    pub auto_channel: Option<u8>,
    pub fx_channel: Option<u8>,
    #[serde(default)]
    pub performance_channel: Option<u8>,
    #[serde(default)]
    pub cv_channel: Option<u8>,
    #[serde(default)]
    pub a4_channels_confirmed: bool,
}
impl MixerRouting {
    pub fn channel_for(&self, kind: &str, track: usize) -> Result<u8, String> {
        if kind == "A4" && (!self.a4_channels_confirmed || track >= 4) {
            return Err(
                "Confirm the A4 receive channels and USB CC input under MIDI channels.".into(),
            );
        }
        if kind == "ST" && track >= 12 {
            return Err("Syntakt FX global mute is read-only.".into());
        }
        self.channel(track)
    }
    pub fn channel(&self, track: usize) -> Result<u8, String> {
        let ch = self
            .channels
            .get(track)
            .copied()
            .flatten()
            .ok_or("No dedicated MIDI channel. Set it under MIDI channels.")?;
        if !(1..=16).contains(&ch) {
            return Err("MIDI channel must be 1–16.".into());
        }
        if [
            self.auto_channel,
            self.fx_channel,
            self.performance_channel,
            self.cv_channel,
        ]
        .contains(&Some(ch))
        {
            return Err("This channel is reserved for Auto, FX, Performance or CV control.".into());
        }
        if self.channels.iter().filter(|&&v| v == Some(ch)).count() != 1 {
            return Err("Two tracks share this channel. Assign unique receive channels.".into());
        }
        Ok(ch - 1)
    }
}

/// Re-read before sending: a stale panel must not edit a different pattern or
/// silently overwrite an encoder change. Only the released value goes out.
/// The full mixer readback also detects common misrouting (another track moved).
pub fn apply_edit(
    io: &mut impl MixerControlIo,
    job: &ReadJob,
    expected: &MixerSnapshot,
    routing: &MixerRouting,
    edit: MixerEdit,
    cancelled: &AtomicBool,
) -> Result<MixerSnapshot, String> {
    let cc = edit
        .field
        .cc(job.kind)
        .ok_or("This mixer control has no verified readback; nothing sent.")?;
    let channel = routing.channel_for(job.kind, edit.track)?;
    if edit.value > 127
        || (matches!(
            edit.field,
            MixerField::PatternMute | MixerField::TrackMute | MixerField::GlobalMute
        ) && edit.value > 1)
    {
        return Err("Invalid mixer value; nothing sent.".into());
    }
    let original = expected
        .tracks
        .get(edit.track)
        .and_then(|t| edit.field.get(t))
        .ok_or("This value is unavailable; nothing sent.")?;
    let before = read_mixer(io, job)?;
    if before.tracks.len()
        != match job.kind {
            "A4" => 4,
            "ST" => 13,
            _ => 16,
        }
        || before.tracks.iter().enumerate().any(|(i, t)| {
            t.level.is_none()
                || (t.pan.is_none() && !(job.kind == "ST" && i == 12))
                || (matches!(job.kind, "DN2" | "ST") && t.pattern_muted.is_none())
                || (edit.field == MixerField::GlobalMute && t.global_muted.is_none())
        })
    {
        return Err("A complete mixer read is required before editing; nothing sent.".into());
    }
    if before.slot != expected.slot
        || before.tracks != expected.tracks
        || before.a4 != expected.a4
        || (edit.field == MixerField::GlobalMute
            && (before.digi.is_none() || before.digi != expected.digi))
    {
        return Err(
            "The box changed since the last read. Nothing sent; Read from box and try again."
                .into(),
        );
    }
    if cancelled.load(Ordering::SeqCst) {
        return Err("Mixer change cancelled; nothing sent.".into());
    }
    if original == edit.value {
        return Ok(before);
    }
    // Global mute's measured wire encoding is 127/0 on both gen-2 devices.
    // UI state stays boolean; DN2 pattern and A4 track mutes keep their verified 1/0.
    let wire_value = if edit.field == MixerField::GlobalMute && edit.value != 0 {
        127
    } else {
        edit.value
    };
    io.control_change(channel, cc, wire_value)?;
    std::thread::sleep(std::time::Duration::from_millis(40));
    let after = read_after_edit(io, job, &before, cancelled).map_err(|e| {
        format!(
            "Change sent once. Verification failed. {}. Use Read from box before editing again.",
            e.trim_end_matches('.')
        )
    })?;
    let mut wanted_a4 = before.a4;
    if let Some(state) = &mut wanted_a4 {
        if edit.field == MixerField::TrackMute {
            let mask = state
                .track_mute_mask
                .as_mut()
                .ok_or("A4 mute mask unavailable")?;
            if edit.value == 0 {
                *mask &= !(1 << edit.track);
            } else {
                *mask |= 1 << edit.track;
            }
        } else {
            let offset = match edit.field {
                MixerField::Level => 20 + edit.track * 2,
                MixerField::Pan => {
                    digi_protocol::a4_kit::SOUNDS_OFFSET
                        + edit.track * digi_protocol::a4_kit::SOUND_SIZE
                        + 124
                }
                MixerField::PatternMute | MixerField::TrackMute | MixerField::GlobalMute => {
                    unreachable!("mute is handled separately")
                }
            };
            state.kit[offset] = edit.value;
        }
    }
    let mut wanted = before.tracks;
    edit.field.set(&mut wanted[edit.track], edit.value);
    if after.slot != before.slot
        || after.tracks != wanted
        || after.a4 != wanted_a4
        || (edit.field == MixerField::GlobalMute && after.digi != before.digi)
    {
        return Err("Change sent, but the box did not match the requested result. Check RECEIVE CC/NRPN and MIDI channels, then Read from box. No retry was sent.".into());
    }
    Ok(after)
}

#[derive(Clone, Serialize, Deserialize)]
struct SavedRoute {
    #[serde(default = "legacy_route_kind")]
    kind: String,
    input: PortRef,
    output: PortRef,
    routing: MixerRouting,
}

fn legacy_route_kind() -> String {
    "DN2".into()
}

#[derive(Default)]
pub struct RoutingStore {
    loaded: bool,
    entries: Vec<SavedRoute>,
    pub error: Option<String>,
}
impl RoutingStore {
    fn path() -> Result<std::path::PathBuf, String> {
        digi_protocol::backup_stash::app_data_dir()
            .map(|p| p.join("mixer-midi-routes.json"))
            .map_err(|e| e.to_string())
    }
    pub fn load(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        let result = Self::path().and_then(|path| match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e.to_string()),
        });
        match result {
            Ok(entries) => self.entries = entries,
            Err(e) => self.error = Some(e),
        }
    }
    pub fn get(&self, job: &ReadJob) -> MixerRouting {
        self.entries
            .iter()
            .find(|e| e.kind == job.kind && e.input == job.input && e.output == job.output)
            .map(|e| e.routing.clone())
            .unwrap_or_default()
    }
    pub fn save(&mut self, job: &ReadJob, routing: MixerRouting) {
        self.entries
            .retain(|e| e.kind != job.kind || e.input != job.input || e.output != job.output);
        self.entries.push(SavedRoute {
            kind: job.kind.into(),
            input: job.input.clone(),
            output: job.output.clone(),
            routing,
        });
        let result = Self::path().and_then(|path| {
            let bytes = serde_json::to_vec_pretty(&self.entries).map_err(|e| e.to_string())?;
            std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
            // Distinct staging file per app instance; only complete JSON is installed.
            let temp = path.with_extension(format!("{}.tmp", std::process::id()));
            std::fs::write(&temp, bytes)
                .and_then(|_| std::fs::rename(&temp, &path))
                .map_err(|e| e.to_string())
        });
        self.error = result.err();
    }
}

pub fn routing_ui(ui: &mut egui::Ui, routing: &mut MixerRouting, kind: &str) -> bool {
    let before = routing.clone();
    egui::CollapsingHeader::new("MIDI channels").show(ui, |ui| {
        ui.label("Match MIDI CONFIG > CHANNELS on the box. OFF tracks remain read-only.");
        ui.horizontal(|ui| {
            ui.label("Auto");
            channel_picker(ui, "auto", &mut routing.auto_channel);
            ui.label("FX");
            channel_picker(ui, "fx", &mut routing.fx_channel);
        });
        if kind == "A4" {
            ui.horizontal(|ui| {
                ui.label("Performance");
                channel_picker(ui, "performance", &mut routing.performance_channel);
                ui.label("CV");
                channel_picker(ui, "cv", &mut routing.cv_channel);
            });
        }
        egui::Grid::new("mixer-receive-channels").show(ui, |ui| {
            for t in 0..match kind {
                "A4" => 4,
                "ST" => 12,
                _ => 16,
            } {
                ui.label(format!("T{}", t + 1));
                channel_picker(ui, t, &mut routing.channels[t]);
                if t % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        if kind == "A4" {
            // Editing any assignment invalidates the earlier physical-settings confirmation.
            let mut unchanged = routing.clone();
            unchanged.a4_channels_confirmed = before.a4_channels_confirmed;
            if unchanged != before {
                routing.a4_channels_confirmed = false;
            }
            ui.checkbox(
                &mut routing.a4_channels_confirmed,
                "Confirmed on A4: channels match; RECEIVE CC/NRPN on; INPUT FROM includes USB",
            );
        }
        ui.weak("Dedicated receive channels only. Separate from sequencer routing.");
        ui.weak("Auto, FX, Performance, CV and shared track channels are blocked.");
    });
    *routing != before
}
fn channel_picker(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut Option<u8>,
) {
    egui::ComboBox::from_id_salt(id)
        .width(48.0)
        .selected_text(value.map_or_else(|| "OFF".into(), |v| v.to_string()))
        .show_ui(ui, |ui| {
            ui.selectable_value(value, None, "OFF");
            for ch in 1..=16 {
                ui.selectable_value(value, Some(ch), ch.to_string());
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use digi_core::device::{Device, A4, DN2};

    #[test]
    fn legacy_dn2_routes_do_not_enable_a4_on_the_same_ports() {
        let old = r#"[{"input":{"id":"in","name":"port"},"output":{"id":"out","name":"port"},"routing":{"channels":[1,2,3,4,null,null,null,null,null,null,null,null,null,null,null,null],"auto_channel":11,"fx_channel":9}}]"#;
        let entries: Vec<SavedRoute> = serde_json::from_str(old).unwrap();
        let store = RoutingStore {
            loaded: true,
            entries,
            error: None,
        };
        for model in [&DN2, &A4] {
            let mut device = Device::new(model.key, model, 16);
            device.io.input = Some(PortRef {
                id: "in".into(),
                name: "port".into(),
            });
            device.io.output = Some(PortRef {
                id: "out".into(),
                name: "port".into(),
            });
            let route = store.get(&ReadJob::for_device(&device).unwrap());
            if model.key == "DN2" {
                assert_eq!(route.channels[0], Some(1));
            } else {
                assert_eq!(route, MixerRouting::default());
            }
        }
    }
}
