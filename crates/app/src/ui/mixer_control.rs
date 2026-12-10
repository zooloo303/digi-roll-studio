//! Working mixer gestures use channel CCs, never pattern/kit dump stores.
//! Receive-channel assignments are user-supplied device configuration, distinct
//! from the sequencer's outgoing note channels and the box's Auto Channel.

use super::mixer::{read_mixer, MixerIo, MixerSnapshot, MixerTrack, ReadJob};
use digi_core::device::PortRef;
use digi_midi::ElektronDevice;
use digi_protocol::params::{param_by_name, param_table_for, track_level_midi};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MixerField {
    Level,
    Pan,
    PatternMute,
}

impl MixerField {
    pub fn get(self, track: &MixerTrack) -> Option<u8> {
        match self {
            Self::Level => track.level,
            Self::Pan => track.pan,
            Self::PatternMute => track.pattern_muted.map(u8::from),
        }
    }
    pub fn set(self, track: &mut MixerTrack, value: u8) {
        match self {
            Self::Level => track.level = Some(value),
            Self::Pan => track.pan = Some(value),
            Self::PatternMute => track.pattern_muted = Some(value != 0),
        }
    }
    pub fn cc(self) -> u8 {
        match self {
            Self::Level => track_level_midi("DN2").unwrap().cc.unwrap(),
            Self::Pan => param_by_name(param_table_for("DN2"), "amp.pan")
                .unwrap()
                .midi
                .cc
                .unwrap(),
            // DN2 manual Appendix C.12: CC110 / NRPN1:109, 0=off, 1=muted.
            // CC94 is GLOBAL mute and must never be used for this control.
            Self::PatternMute => 110,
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
}
impl MixerRouting {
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
        if self.auto_channel == Some(ch) || self.fx_channel == Some(ch) {
            return Err("This channel is reserved for Auto or FX control.".into());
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
    if job.kind != "DN2" {
        return Err("Mixer editing is currently available for Digitone II only.".into());
    }
    let channel = routing.channel(edit.track)?;
    if edit.value > 127 || (edit.field == MixerField::PatternMute && edit.value > 1) {
        return Err("Invalid mixer value; nothing sent.".into());
    }
    let original = expected
        .tracks
        .get(edit.track)
        .and_then(|t| edit.field.get(t))
        .ok_or("This value is unavailable; nothing sent.")?;
    let before = read_mixer(io, job)?;
    if before.tracks.len() != 16
        || before
            .tracks
            .iter()
            .any(|t| t.level.is_none() || t.pan.is_none() || t.pattern_muted.is_none())
    {
        return Err(
            "A complete Digitone mixer read is required before editing; nothing sent.".into(),
        );
    }
    if before.slot != expected.slot || before.tracks != expected.tracks {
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
    io.control_change(channel, edit.field.cc(), edit.value)?;
    std::thread::sleep(std::time::Duration::from_millis(40));
    let after = read_mixer(io, job).map_err(|e| {
        format!("Change sent, but readback failed: {e}. Read from box to check its state.")
    })?;
    let mut wanted = before.tracks;
    edit.field.set(&mut wanted[edit.track], edit.value);
    if after.slot != before.slot || after.tracks != wanted {
        return Err("Change sent, but the box did not match the requested result. Check RECEIVE CC/NRPN and MIDI channels, then Read from box. No retry was sent.".into());
    }
    Ok(after)
}

#[derive(Clone, Serialize, Deserialize)]
struct SavedRoute {
    input: PortRef,
    output: PortRef,
    routing: MixerRouting,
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
            .find(|e| e.input == job.input && e.output == job.output)
            .map(|e| e.routing.clone())
            .unwrap_or_default()
    }
    pub fn save(&mut self, job: &ReadJob, routing: MixerRouting) {
        self.entries
            .retain(|e| e.input != job.input || e.output != job.output);
        self.entries.push(SavedRoute {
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

pub fn routing_ui(ui: &mut egui::Ui, routing: &mut MixerRouting) -> bool {
    let before = routing.clone();
    egui::CollapsingHeader::new("MIDI channels").show(ui, |ui| {
        ui.label("Match MIDI CONFIG > CHANNELS on the Digitone. OFF tracks remain read-only.");
        ui.horizontal(|ui| {
            ui.label("Auto");
            channel_picker(ui, "auto", &mut routing.auto_channel);
            ui.label("FX");
            channel_picker(ui, "fx", &mut routing.fx_channel);
        });
        egui::Grid::new("mixer-receive-channels").show(ui, |ui| {
            for t in 0..16 {
                ui.label(format!("T{}", t + 1));
                channel_picker(ui, t, &mut routing.channels[t]);
                if t % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        ui.weak("Use dedicated track channels; Auto, FX and shared channels are blocked.");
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
