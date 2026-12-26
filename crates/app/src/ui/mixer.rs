//! Snapshots and verified controls for a box's working mixer. Observations are not
//! session Track values: importing a hardware mute into Track::mute would mute
//! the app's sequencer, and a hardware pattern need not be the scene on screen.

use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

use digi_core::device::{Device, PortRef};
use digi_core::{DeviceId, Session};
use digi_midi::{ElektronDevice, PortBinding};
use digi_protocol::device::DeviceIdentity;
use digi_protocol::params::{sound_pan, sound_pan_tracks};
use digi_protocol::pattern::bank_name;
use digi_protocol::protocol::{
    DUMP_PROJECT_SETTINGS_REQUEST, DUMP_WORKING_KIT_REQUEST, DUMP_WORKING_PATTERN_REQUEST,
};
use digi_protocol::sound::{decode_sound_dump, SOUND_WRAPPER};
use digi_protocol::working::{
    a4_track_mute_mask, global_mutes, kit_levels, pattern_mutes, DUMP_A4_SETTINGS_WORKING_REQUEST,
};
use egui::{self, Ui};

use super::mixer_control::{
    self, MixerControlIo, MixerEdit, MixerField, MixerRouting, RoutingStore,
};
use super::tracks::Selection;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadJob {
    device: DeviceId,
    pub(super) kind: &'static str,
    slug: &'static str,
    pub(super) input: PortRef,
    pub(super) output: PortRef,
    build: Option<String>,
}

impl ReadJob {
    pub fn for_device(device: &Device) -> Result<Self, String> {
        let slug =
            match device.model.key {
                "DN2" => "digitone2",
                "ST" => "syntakt",
                "A4" => "analogfour",
                _ => return Err(
                    "Working mixer reads are available for Digitone II, Analog Four and Syntakt."
                        .into(),
                ),
            };
        Ok(Self {
            device: device.id,
            kind: device.model.key,
            slug,
            input: device
                .io
                .input
                .clone()
                .ok_or("Choose a MIDI input in Setup.")?,
            output: device
                .io
                .output
                .clone()
                .ok_or("Choose a MIDI output in Setup.")?,
            build: device.io.build.clone(),
        })
    }

    fn still_matches(&self, session: &Session, inputs: &[PortRef], outputs: &[PortRef]) -> bool {
        session
            .device(self.device)
            .and_then(|d| Self::for_device(d).ok())
            .as_ref()
            == Some(self)
            && inputs.contains(&self.input)
            && outputs.contains(&self.output)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MixerTrack {
    pub patch_name: Option<String>,
    pub level: Option<u8>,
    pub pan: Option<u8>,
    pub pattern_muted: Option<bool>,
    pub global_muted: Option<bool>,
    /// A4 sequencer-track mute, persistent across patterns.
    pub track_muted: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct A4MixerState {
    pub track_mute_mask: Option<u8>,
    pub kit_slot: u8,
    pub kit: Vec<u8>,
    pub pattern: Vec<u8>,
}

/// Preserve the full objects when verifying a global mute: neither may change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DigiMixerState {
    pub kit_slot: u8,
    pub kit: Vec<u8>,
    pub pattern: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MixerSnapshot {
    pub slot: u8,
    pub version: String,
    pub tracks: Vec<MixerTrack>,
    pub warnings: Vec<String>,
    pub a4: Option<A4MixerState>,
    pub digi: Option<DigiMixerState>,
}

/// The test seam exposes reads only. Production uses the guarded transport
/// from PR #12; fake devices exercise the same orchestration without MIDI.
pub trait MixerIo {
    fn identify(&mut self) -> Result<DeviceIdentity, String>;
    fn working(&mut self, family: u8, request: u8) -> Result<(u8, Vec<u8>), String>;
    fn track_sound(&mut self, track: u8) -> Result<Vec<u8>, String>;
    /// Gen-2 project settings, with an echoed index of zero. Never used for A4.
    fn project_settings(&mut self, _family: u8) -> Result<Vec<u8>, String> {
        Err("Project settings unavailable".into())
    }
}

impl MixerIo for ElektronDevice {
    fn project_settings(&mut self, family: u8) -> Result<Vec<u8>, String> {
        self.fetch_dump(family, DUMP_PROJECT_SETTINGS_REQUEST, 0)
            .map(|reply| reply.payload)
            .map_err(|e| e.to_string())
    }
    fn identify(&mut self) -> Result<DeviceIdentity, String> {
        ElektronDevice::identify(self).map_err(|e| e.to_string())
    }
    fn working(&mut self, family: u8, request: u8) -> Result<(u8, Vec<u8>), String> {
        self.fetch_working_state(family, request)
            .map_err(|e| e.to_string())
    }
    fn track_sound(&mut self, track: u8) -> Result<Vec<u8>, String> {
        self.fetch_kit_track_sound(track).map_err(|e| e.to_string())
    }
}

fn mixer_identity(device: &mut impl MixerIo, job: &ReadJob) -> Result<(u8, String), String> {
    let identity = device.identify()?;
    if identity.slug != job.slug {
        return Err(format!(
            "Expected {}, but these ports answer as {}. Check Setup.",
            job.slug, identity.name
        ));
    }
    let family = identity
        .family
        .ok_or("The box did not identify its protocol.")?;
    Ok((family, identity.version))
}

pub fn read_mixer(device: &mut impl MixerIo, job: &ReadJob) -> Result<MixerSnapshot, String> {
    if job.kind == "A4" {
        return read_a4_mixer(device, job).map_err(String::from);
    }
    let (family, version) = mixer_identity(device, job)?;
    let settings = device.project_settings(family);
    let global = settings
        .as_ref()
        .ok()
        .and_then(|s| global_mutes(job.kind, s));
    let (slot, pattern) = device.working(family, DUMP_WORKING_PATTERN_REQUEST)?;
    if slot >= 128 {
        return Err("The box returned an unknown pattern slot.".into());
    }
    let kit = device.working(family, DUMP_WORKING_KIT_REQUEST)?;
    let levels = kit_levels(job.kind, &kit.1);
    let mutes = pattern_mutes(job.kind, &pattern);
    let sounds = sound_pan_tracks(job.kind);
    let mut warnings = Vec::new();
    if global.is_none() {
        warnings.push(match settings {
            Err(error) => format!("Global mutes unavailable: {error}"),
            Ok(_) => "Global mutes unavailable on this settings layout.".into(),
        });
    }
    if levels.is_none() {
        warnings.push("Levels unavailable on this firmware.".into());
    }
    if mutes.is_none() {
        warnings.push("Pattern mutes unavailable on this firmware.".into());
    }
    let mut tracks = Vec::new();
    // Syntakt's FX track has a level and mute, but no track sound/pan.
    for t in 0..if job.kind == "ST" { 13 } else { sounds } {
        let (pan, patch_name) = if t < sounds {
            let payload = device
                .track_sound(t as u8)
                .map_err(|e| format!("T{} pan read failed: {e}", t + 1))?;
            let offset = if job.kind == "DN2" { SOUND_WRAPPER } else { 0 };
            let name = decode_sound_dump(payload.get(offset..).unwrap_or_default())
                .ok()
                .map(|sound| sound.name)
                .filter(|name| !name.trim().is_empty());
            (sound_pan(job.kind, &payload), name)
        } else {
            (None, None)
        };
        if t < sounds && pan.is_none() {
            warnings.push(format!("T{} pan unavailable on this firmware.", t + 1));
        }
        tracks.push(MixerTrack {
            patch_name,
            level: levels.as_ref().and_then(|v| v.get(t)).copied(),
            pan,
            pattern_muted: mutes.as_ref().and_then(|v| v.get(t)).copied(),
            global_muted: global.as_ref().and_then(|v| v.get(t)).copied(),
            track_muted: None,
        });
    }
    // Sequential reads are not an atomic snapshot. Bracket them with both
    // objects so a pattern/kit change during the read cannot be presented as
    // one coherent mixer. A change away and back cannot be detected by this.
    let after_kit = device.working(family, DUMP_WORKING_KIT_REQUEST)?;
    let after_pattern = device.working(family, DUMP_WORKING_PATTERN_REQUEST)?;
    let after_global = device
        .project_settings(family)
        .ok()
        .and_then(|s| global_mutes(job.kind, &s));
    if kit != after_kit
        || slot != after_pattern.0
        || pattern != after_pattern.1
        || global != after_global
    {
        return Err(
            "The pattern, kit or global mutes changed during the read. Keep the box steady and read again."
                .into(),
        );
    }
    Ok(MixerSnapshot {
        slot,
        version,
        tracks,
        warnings,
        a4: None,
        digi: Some(DigiMixerState {
            kit_slot: kit.0,
            kit: kit.1,
            pattern,
        }),
    })
}

enum A4ReadError {
    Unstable(&'static str),
    Failed(String),
}

impl From<String> for A4ReadError {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

impl From<A4ReadError> for String {
    fn from(error: A4ReadError) -> Self {
        match error {
            A4ReadError::Unstable(part) => format!("The A4 {part} changed during the read."),
            A4ReadError::Failed(message) => message,
        }
    }
}

/// A CC can take effect between the two samples of a working object. Only
/// after sending, allow one fresh, independently bracketed A4 read. The
/// caller still verifies the full result against the original preflight.
pub(super) fn read_after_edit(
    io: &mut impl MixerIo,
    job: &ReadJob,
    before: &MixerSnapshot,
    cancelled: &AtomicBool,
) -> Result<MixerSnapshot, String> {
    if job.kind == "A4" {
        match read_a4_mixer(io, job) {
            Err(A4ReadError::Unstable(_)) => {}
            Ok(snapshot) if &snapshot == before => {}
            result => return result.map_err(String::from),
        }
        if cancelled.load(Ordering::SeqCst) {
            return Err("Verification cancelled.".into());
        }
    }
    read_mixer(io, job)
}

fn read_a4_mixer(io: &mut impl MixerIo, job: &ReadJob) -> Result<MixerSnapshot, A4ReadError> {
    use digi_protocol::{a4_kit, a4_pattern};
    let (family, version) = mixer_identity(io, job)?;
    let settings = io.working(family, DUMP_A4_SETTINGS_WORKING_REQUEST)?;
    let mute_mask = a4_track_mute_mask(&settings.1);
    let pattern = io.working(family, a4_pattern::DUMP_A4_PATTERN_WORKING_REQUEST)?;
    if pattern.0 >= 128 || pattern.1.len() != a4_pattern::PAYLOAD_LEN {
        return Err(A4ReadError::Failed(
            "Unknown A4 working pattern shape or slot.".into(),
        ));
    }
    let kit = io.working(family, a4_kit::DUMP_A4_KIT_WORKING_REQUEST)?;
    let names = a4_kit::read_kit(kit.0, &kit.1)?;
    let values = a4_kit::mixer_values(&kit.1);
    let tracks = (0..4)
        .map(|t| MixerTrack {
            patch_name: names
                .sound_name(t)
                .filter(|n| !n.is_empty())
                .map(str::to_owned),
            level: values.map(|v| v[t].0),
            pan: values.map(|v| v[t].1),
            pattern_muted: None,
            global_muted: None,
            track_muted: mute_mask.map(|mask| mask & (1 << t) != 0),
        })
        .collect();
    let after_kit = io.working(family, a4_kit::DUMP_A4_KIT_WORKING_REQUEST)?;
    let after_pattern = io.working(family, a4_pattern::DUMP_A4_PATTERN_WORKING_REQUEST)?;
    let after_settings = io.working(family, DUMP_A4_SETTINGS_WORKING_REQUEST)?;
    if kit.0 != after_kit.0 || pattern.0 != after_pattern.0 || settings.0 != after_settings.0 {
        return Err(A4ReadError::Failed(
            "The A4 slot changed during the read.".into(),
        ));
    }
    let after_mask = a4_track_mute_mask(&after_settings.1);
    if kit.1.len() != after_kit.1.len()
        || pattern.1.len() != after_pattern.1.len()
        || mute_mask.is_some() != after_mask.is_some()
    {
        return Err(A4ReadError::Failed(
            "The A4 reply layout changed during the read.".into(),
        ));
    }
    if kit.1 != after_kit.1 {
        return Err(A4ReadError::Unstable("kit"));
    }
    if pattern.1 != after_pattern.1 {
        return Err(A4ReadError::Unstable("pattern"));
    }
    if mute_mask != after_mask {
        return Err(A4ReadError::Unstable("track mute state"));
    }
    let mut warnings = vec!["FX/CV mixer controls are not supported.".into()];
    if mute_mask.is_none() {
        warnings.push("Track mute unavailable on this A4 settings layout.".into());
    }
    if values.is_none() {
        warnings.push("Levels and pans unavailable on this A4 kit/sound layout.".into());
    }
    Ok(MixerSnapshot {
        slot: pattern.0,
        version,
        tracks,
        warnings,
        digi: None,
        a4: Some(A4MixerState {
            track_mute_mask: mute_mask,
            kit_slot: kit.0,
            kit: kit.1,
            pattern: pattern.1,
        }),
    })
}

struct Reading {
    job: ReadJob,
    snapshot: MixerSnapshot,
    at: Instant,
}

struct Pending {
    job: ReadJob,
    epoch: u64,
    discarded: bool,
    receiver: Receiver<Result<MixerSnapshot, String>>,
    cancelled: Arc<AtomicBool>,
    editing: bool,
}

#[derive(Default)]
pub struct MixerPanel {
    readings: HashMap<DeviceId, Reading>,
    errors: HashMap<DeviceId, (ReadJob, String)>,
    pending: Option<Pending>,
    epoch: u64,
    routes: RoutingStore,
}

impl MixerPanel {
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    /// A loaded/new session must not inherit observations, even if its IDs
    /// happen to match. Keep the worker busy until it actually releases MIDI.
    pub fn reset(&mut self) {
        if let Some(pending) = &self.pending {
            pending.cancelled.store(true, Ordering::SeqCst);
        }
        self.epoch = self.epoch.wrapping_add(1);
        self.readings.clear();
        self.errors.clear();
    }

    pub fn tick(
        &mut self,
        session: &Session,
        inputs: &[PortRef],
        outputs: &[PortRef],
        ctx: &egui::Context,
    ) {
        self.readings
            .retain(|_, r| r.job.still_matches(session, inputs, outputs));
        self.errors
            .retain(|_, (job, _)| job.still_matches(session, inputs, outputs));
        let Some(pending) = &mut self.pending else {
            return;
        };
        pending.discarded |=
            pending.epoch != self.epoch || !pending.job.still_matches(session, inputs, outputs);
        if pending.discarded {
            pending.cancelled.store(true, Ordering::SeqCst);
        }
        let result = match pending.receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(50));
                return;
            }
            Err(TryRecvError::Disconnected) => {
                Err("The mixer read stopped unexpectedly. Read again.".into())
            }
        };
        let pending = self.pending.take().unwrap();
        if pending.discarded {
            return;
        }
        let id = pending.job.device;
        match result {
            Ok(snapshot) => {
                let name = &session.device(id).unwrap().name;
                super::console::post(
                    ctx,
                    format!(
                        "{name}: {} working mixer on {}",
                        if pending.editing {
                            "verified change to"
                        } else {
                            "read"
                        },
                        bank_name(snapshot.slot as usize)
                    ),
                );
                self.errors.remove(&id);
                self.readings.insert(
                    id,
                    Reading {
                        job: pending.job,
                        snapshot,
                        at: Instant::now(),
                    },
                );
            }
            Err(error) => {
                if pending.editing {
                    self.readings.remove(&id);
                }
                super::console::post(ctx, format!("Mixer: {error}"));
                self.errors.insert(id, (pending.job, error));
            }
        }
        ctx.request_repaint();
    }

    fn start<D: MixerControlIo + Send + 'static>(
        &mut self,
        job: ReadJob,
        ctx: &egui::Context,
        edit: Option<(MixerSnapshot, MixerRouting, MixerEdit)>,
        open: impl FnOnce(&ReadJob) -> Result<D, String> + Send + 'static,
    ) {
        let (tx, receiver) = channel();
        let worker_job = job.clone();
        let ctx = ctx.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = cancelled.clone();
        let editing = edit.is_some();
        std::thread::spawn(move || {
            let result = open(&worker_job).and_then(|mut d| match edit {
                Some((snapshot, routing, edit)) => mixer_control::apply_edit(
                    &mut d,
                    &worker_job,
                    &snapshot,
                    &routing,
                    edit,
                    &worker_cancelled,
                ),
                None => read_mixer(&mut d, &worker_job),
            });
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        self.errors.remove(&job.device);
        self.pending = Some(Pending {
            job,
            epoch: self.epoch,
            discarded: false,
            receiver,
            cancelled,
            editing,
        });
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        session: &Session,
        selection: Selection,
        blocked: bool,
        inputs: &[PortRef],
        outputs: &[PortRef],
    ) -> super::tools::Outcome {
        self.routes.load();
        self.ui_with(ui, session, selection, blocked, inputs, outputs, |job| {
            let binding = |p: &PortRef| PortBinding {
                id: p.id.clone(),
                name: p.name.clone(),
            };
            ElektronDevice::open(&binding(&job.input), &binding(&job.output))
                .map_err(|e| e.to_string())
        })
    }

    fn ui_with<D: MixerControlIo + Send + 'static>(
        &mut self,
        ui: &mut Ui,
        session: &Session,
        mut selection: Selection,
        blocked: bool,
        inputs: &[PortRef],
        outputs: &[PortRef],
        open: impl FnOnce(&ReadJob) -> Result<D, String> + Send + 'static,
    ) -> super::tools::Outcome {
        let mut open = Some(open);
        let close = super::panel_header(ui, "Mix");
        let mut out = super::tools::Outcome {
            close,
            ..Default::default()
        };
        if super::device_focus::ui(ui, session, &mut selection) {
            out.selection = Some(selection);
        }
        let Some(device) = session.devices.get(selection.device) else {
            ui.weak("Connect a Digitone II, Analog Four or Syntakt in Setup.");
            return out;
        };
        if device.model.key == "ST" {
            ui.label("The box's working levels, pans and pattern mutes.");
        }
        let job = ReadJob::for_device(device);
        let reason = match &job {
            Err(error) => Some(error.clone()),
            Ok(job) if !job.still_matches(session, inputs, outputs) => {
                Some("MIDI ports unavailable. Check the connection in Setup.".into())
            }
            _ if blocked => Some("Another device read or transfer is running.".into()),
            _ => None,
        };
        let label = if self.pending.as_ref().is_some_and(|p| p.editing) {
            "Applying and checking…"
        } else if self.busy() {
            "Reading…"
        } else {
            "Read from box"
        };
        if ui.add_enabled(reason.is_none() && !self.busy(), egui::Button::new(label))
            .on_hover_text("Read-only. Leaves your session and the box unchanged. Keep the pattern and kit steady during the read.")
            .clicked() {
            self.start(job.clone().unwrap(), ui.ctx(), None, open.take().unwrap());
        }
        // Do not send channel CCs into a port shared with another session device.
        let shared_output = device.io.output.as_ref().is_some_and(|port| {
            session
                .devices
                .iter()
                .any(|d| d.id != device.id && d.io.output.as_ref() == Some(port))
        });
        if shared_output {
            ui.weak("Mixer controls disabled: this output is shared with another device. Use a dedicated port in Setup.");
        }
        let can_edit = !shared_output
            && reason.is_none()
            && !self.busy()
            && matches!(device.model.key, "DN2" | "A4" | "ST");
        let mut routing = job.as_ref().map(|j| self.routes.get(j)).unwrap_or_default();
        if matches!(device.model.key, "DN2" | "A4" | "ST")
            && ui
                .add_enabled_ui(reason.is_none() && !self.busy(), |ui| {
                    mixer_control::routing_ui(ui, &mut routing, device.model.key)
                })
                .inner
        {
            if let Ok(job) = &job {
                self.routes.save(job, routing.clone());
            }
        }
        if let Some(error) = &self.routes.error {
            ui.colored_label(
                super::CAUTION,
                format!("MIDI channel settings could not be saved/loaded: {error}"),
            );
        }
        if let Some(reason) = reason {
            ui.label(egui::RichText::new(reason).weak());
        }
        if let Some((_, error)) = self.errors.get(&device.id) {
            ui.colored_label(super::CAUTION, error);
        }
        ui.add_space(6.0);
        let mut requested_edit = None;
        if let Some(reading) = self.readings.get(&device.id) {
            let snapshot = &reading.snapshot;
            ui.strong(format!(
                "{} · {}",
                device.name,
                bank_name(snapshot.slot as usize)
            ));
            ui.weak(format!(
                "Last successful read: {}s ago · OS {}",
                reading.at.elapsed().as_secs(),
                snapshot.version
            ));
            if reading.job.kind == "DN2" {
                ui.label("Release a slider to apply; M = pattern mute, G = global mute.");
                ui.weak("Unassigned tracks are read-only. Refresh after box changes.");
            } else if reading.job.kind == "A4" {
                ui.label("Release a slider to apply; G toggles global track mute.");
                ui.weak("Track mutes carry across patterns; live notes still play.");
            } else {
                ui.label("G toggles global mute; levels, pan and pattern mutes are read-only.");
                ui.weak("Global mutes carry across patterns. FX global mute is read-only.");
            }
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
                .id_salt("working-mixer")
                .show(ui, |ui| {
                    for (t, values) in snapshot.tracks.iter().enumerate() {
                        ui.push_id((device.id, t), |ui| {
                            let channel = routing.channel_for(reading.job.kind, t);
                            if let Some(edit) = track_card(
                                ui,
                                t,
                                reading.job.kind,
                                reading.job.kind == "ST" && t == 12,
                                values,
                                can_edit && channel.is_ok(),
                                channel.as_ref().err().map(String::as_str),
                            ) {
                                requested_edit =
                                    Some((reading.job.clone(), snapshot.clone(), edit));
                            }
                        });
                        ui.add_space(5.0);
                    }
                    for warning in &snapshot.warnings {
                        ui.colored_label(super::CAUTION, warning);
                    }
                });
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        } else {
            ui.weak("No mixer snapshot yet.");
        }
        if let Some((job, snapshot, edit)) = requested_edit {
            self.start(
                job,
                ui.ctx(),
                Some((snapshot, routing, edit)),
                open.take().unwrap(),
            );
        }
        out
    }
}

const PATTERN_MUTE_COLOR: egui::Color32 = egui::Color32::from_rgb(220, 145, 225);
const GLOBAL_MUTE_COLOR: egui::Color32 = egui::Color32::from_rgb(125, 205, 150);

fn track_card(
    ui: &mut Ui,
    track: usize,
    kind: &str,
    fx: bool,
    values: &MixerTrack,
    editable: bool,
    reason: Option<&str>,
) -> Option<MixerEdit> {
    let mut edit = None;
    let controls = editable && matches!(kind, "DN2" | "A4");
    let has_global = matches!(kind, "DN2" | "ST");
    egui::Frame::new()
        .fill(super::PANEL_BG_RAISED)
        .stroke(egui::Stroke::new(1.0, super::PANEL_BORDER))
        .corner_radius(5)
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_sized(
                    [36.0, 26.0],
                    egui::Label::new(
                        egui::RichText::new(if fx {
                            "FX".into()
                        } else {
                            format!("{:02}", track + 1)
                        })
                        .monospace()
                        .color(super::TEXT_SECONDARY),
                    ),
                )
                .on_hover_text(reason.unwrap_or("Dedicated track receive channel configured."));
                let name = values.patch_name.as_deref().unwrap_or(if fx {
                    "Effects"
                } else {
                    "No patch name"
                });
                let pan_width = 126.0;
                let name_width = (ui.available_width()
                    - pan_width
                    - if has_global {
                        64.0 + 3.0 * ui.spacing().item_spacing.x
                    } else {
                        32.0 + 2.0 * ui.spacing().item_spacing.x
                    })
                .max(1.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(name_width, 26.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(name_width);
                        ui.add(egui::Label::new(egui::RichText::new(name).strong()).truncate())
                            .on_hover_text(name);
                    },
                );
                ui.allocate_ui_with_layout(
                    egui::vec2(pan_width, 26.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(pan_width);
                        if let Some(value) =
                            snapshot_slider(ui, "Pan", values.pan, true, fx, controls)
                        {
                            edit = Some(MixerEdit {
                                track,
                                field: MixerField::Pan,
                                value,
                            });
                        }
                    },
                );
                let a4 = kind == "A4";
                let mute = if a4 {
                    values.track_muted
                } else {
                    values.pattern_muted
                };
                let mute_color = if a4 {
                    GLOBAL_MUTE_COLOR
                } else {
                    PATTERN_MUTE_COLOR
                };
                let muted = mute == Some(true);
                let (fill, ink) = if muted {
                    (mute_color, super::PANEL_BG)
                } else {
                    (super::PANEL_BG, super::TEXT_SECONDARY)
                };
                ui.add_sized(
                    [32.0, 26.0],
                    egui::Button::new(
                        egui::RichText::new(if a4 { "G" } else { "M" })
                            .strong()
                            .color(ink),
                    )
                    .fill(fill)
                    .stroke(egui::Stroke::new(
                        1.0,
                        if muted {
                            mute_color
                        } else {
                            super::PANEL_BORDER
                        },
                    ))
                    .sense(if controls && mute.is_some() {
                        egui::Sense::click()
                    } else {
                        egui::Sense::hover()
                    }),
                )
                .on_hover_text(match mute {
                    Some(true) if controls && a4 => {
                        "Unmute this track across patterns (sequencer trigs only)"
                    }
                    Some(false) if controls && a4 => {
                        "Mute this track across patterns (sequencer trigs only)"
                    }
                    Some(true) if controls => "Unmute this pattern's track on the box",
                    Some(false) if controls => "Mute this pattern's track on the box",
                    Some(_) => reason.unwrap_or("Read-only while another operation is running"),
                    None => "Mute readback unavailable; control disabled",
                })
                .clicked()
                .then(|| {
                    edit = Some(MixerEdit {
                        track,
                        field: if a4 {
                            MixerField::TrackMute
                        } else {
                            MixerField::PatternMute
                        },
                        value: u8::from(!muted),
                    });
                });
                if has_global {
                    let muted = values.global_muted == Some(true);
                    let known = values.global_muted.is_some();
                    let enabled = editable && !fx && known;
                    let color = GLOBAL_MUTE_COLOR;
                    if ui
                        .add_sized(
                            [32.0, 26.0],
                            egui::Button::new(
                                egui::RichText::new(if known { "G" } else { "?" })
                                    .strong()
                                    .color(if muted {
                                        super::PANEL_BG
                                    } else {
                                        super::TEXT_SECONDARY
                                    }),
                            )
                            .fill(if muted { color } else { super::PANEL_BG })
                            .sense(if enabled {
                                egui::Sense::click()
                            } else {
                                egui::Sense::hover()
                            }),
                        )
                        .on_hover_text(if !known {
                            "Global mute readback unavailable; control disabled"
                        } else if fx {
                            "FX global mute is read-only"
                        } else if !enabled {
                            reason.unwrap_or("Read-only while another operation is running")
                        } else if muted {
                            "Unmute this track globally (across patterns)"
                        } else {
                            "Mute this track globally (across patterns)"
                        })
                        .clicked()
                    {
                        edit = Some(MixerEdit {
                            track,
                            field: MixerField::GlobalMute,
                            value: u8::from(!muted),
                        });
                    }
                }
            });
            ui.add_space(2.0);
            if let Some(value) = snapshot_slider(ui, "Level", values.level, false, false, controls)
            {
                edit = Some(MixerEdit {
                    track,
                    field: MixerField::Level,
                    value,
                });
            }
        });
    edit
}

/// Keep the drag preview separate from the observed snapshot. Commit only on
/// release, then the worker checks the box before and after one CC.
fn snapshot_slider(
    ui: &mut Ui,
    label: &str,
    value: Option<u8>,
    pan: bool,
    unavailable: bool,
    editable: bool,
) -> Option<u8> {
    let mut committed = None;
    ui.horizontal(|ui| {
        ui.add_sized(
            [if pan { 24.0 } else { 40.0 }, 23.0],
            egui::Label::new(
                egui::RichText::new(label)
                    .small()
                    .color(super::TEXT_SECONDARY),
            ),
        );
        let value_width = if pan { 28.0 } else { 42.0 };
        let width = (ui.available_width() - value_width - ui.spacing().item_spacing.x).max(20.0);
        let enabled = editable && !unavailable && value.is_some();
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(width, 23.0),
            if enabled {
                egui::Sense::click_and_drag()
            } else {
                egui::Sense::hover()
            },
        );
        let mut shown = value;
        if enabled {
            let id = response.id.with("drag-value");
            if response.drag_started() {
                ui.data_mut(|d| d.insert_temp(id, value.unwrap()));
            }
            if response.dragged() || response.clicked() || response.drag_stopped() {
                let last = ui.data(|d| d.get_temp::<u8>(id)).unwrap_or(value.unwrap());
                let draft = ui
                    .input(|i| i.pointer.interact_pos())
                    .map(|p| {
                        (((p.x - rect.left() - 6.0) / (rect.width() - 12.0).max(1.0))
                            .clamp(0.0, 1.0)
                            * 127.0)
                            .round() as u8
                    })
                    .unwrap_or(last);
                ui.data_mut(|d| d.insert_temp(id, draft));
                shown = Some(draft);
                if (response.clicked() || response.drag_stopped()) && Some(draft) != value {
                    committed = Some(draft);
                }
            }
            if response.has_focus() {
                let delta = ui.input(|i| {
                    i.num_presses(egui::Key::ArrowRight) as i16
                        - i.num_presses(egui::Key::ArrowLeft) as i16
                });
                if delta != 0 {
                    committed = Some((i16::from(value.unwrap()) + delta).clamp(0, 127) as u8);
                }
            }
        }
        let text = if unavailable {
            "—".into()
        } else if pan {
            pan_label(shown)
        } else {
            shown.map_or_else(|| "?".into(), |v| v.to_string())
        };
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Label,
                true,
                format!(
                    "{label}: {text}{}",
                    if enabled { "" } else { " (read-only)" }
                ),
            )
        });
        response.on_hover_text(if enabled {
            "Drag and release to change the box; arrows adjust by one. The result is read back."
        } else {
            "Read-only. Configure a dedicated MIDI channel, or wait for the current operation."
        });
        let painter = ui.painter_at(rect);
        let left = rect.left() + 6.0;
        let right = rect.right() - 6.0;
        let y = rect.center().y;
        let center = egui::lerp(left..=right, 64.0 / 127.0);
        painter.line_segment(
            [egui::pos2(left, y), egui::pos2(right, y)],
            egui::Stroke::new(4.0, super::PANEL_BORDER),
        );
        if pan && !unavailable {
            painter.line_segment(
                [egui::pos2(center, y - 6.0), egui::pos2(center, y + 6.0)],
                egui::Stroke::new(1.0, super::TEXT_DIM),
            );
        }
        if let Some(value) = shown.filter(|_| !unavailable) {
            let x = egui::lerp(left..=right, f32::from(value) / 127.0);
            painter.line_segment(
                [
                    egui::pos2(if pan { center } else { left }, y),
                    egui::pos2(x, y),
                ],
                egui::Stroke::new(4.0, super::CYAN),
            );
            painter.circle_filled(egui::pos2(x, y), 5.0, super::TEXT_BRIGHT);
        }
        ui.add_sized(
            [value_width, 23.0],
            egui::Label::new(egui::RichText::new(text).monospace()),
        );
    });
    committed
}

fn pan_label(pan: Option<u8>) -> String {
    match pan {
        None => "?".into(),
        Some(64) => "-".into(),
        Some(p) if p < 64 => format!("L{}", 64 - p),
        Some(p) => format!("R{}", p - 64),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use digi_core::device::{DeviceModel, DN2, SYNTAKT};
    use digi_protocol::device::{identity_from_responses, DeviceResponse};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    struct ControlledFake {
        reader: Fake,
        sounds: Vec<Vec<u8>>,
        sent: Vec<[u8; 3]>,
        ignore: bool,
        wrong_track: bool,
        fail_after_send: bool,
        unrelated: u8,
    }
    impl ControlledFake {
        fn new() -> Self {
            Self::for_kind("DN2")
        }
        fn for_kind(kind: &str) -> Self {
            let reader = Fake::new(kind);
            Self {
                sounds: vec![reader.sound.clone(); 16],
                reader,
                sent: vec![],
                ignore: false,
                wrong_track: false,
                fail_after_send: false,
                unrelated: 0,
            }
        }
    }
    impl MixerIo for ControlledFake {
        fn project_settings(&mut self, family: u8) -> Result<Vec<u8>, String> {
            self.reader.project_settings(family)
        }
        fn identify(&mut self) -> Result<DeviceIdentity, String> {
            if self.fail_after_send && !self.sent.is_empty() {
                return Err("unplugged".into());
            }
            self.reader.identify()
        }
        fn working(&mut self, family: u8, request: u8) -> Result<(u8, Vec<u8>), String> {
            self.reader.working(family, request)
        }
        fn track_sound(&mut self, track: u8) -> Result<Vec<u8>, String> {
            Ok(self.sounds[usize::from(track)].clone())
        }
    }
    impl MixerControlIo for ControlledFake {
        fn control_change(&mut self, channel: u8, cc: u8, value: u8) -> Result<(), String> {
            self.sent.push([0xb0 | channel, cc, value]);
            if self.ignore {
                return Ok(());
            }
            let t = usize::from(channel) + usize::from(self.wrong_track);
            match cc {
                94 => {
                    let bytes = &mut self.reader.settings[12..14];
                    let old = u16::from_be_bytes([bytes[0], bytes[1]]);
                    let new = if value == 0 {
                        old & !(1 << t)
                    } else {
                        old | (1 << t)
                    };
                    bytes.copy_from_slice(&new.to_be_bytes());
                    match self.unrelated {
                        1 => self.reader.kit[1500] ^= 1,
                        2 => self.reader.pattern[1500] ^= 1,
                        3 => self.reader.settings[13] ^= 1 << 7,
                        _ => {}
                    }
                }
                95 => self.reader.kit[28 + t * 2] = value,
                89 => self.sounds[t][223] = value,
                110 => {
                    let bytes = &mut self.reader.pattern[88804..88806];
                    let old = u16::from_be_bytes([bytes[0], bytes[1]]);
                    let new = if value == 0 {
                        old & !(1 << t)
                    } else {
                        old | (1 << t)
                    };
                    bytes.copy_from_slice(&new.to_be_bytes());
                }
                _ => panic!("unexpected CC {cc}"),
            }
            Ok(())
        }
    }

    #[test]
    fn global_mute_round_trips_use_cc94_127_and_preserve_pattern_mute_and_raw_objects() {
        for model in [&DN2, &SYNTAKT] {
            let (_, job, _, _) = desk(model);
            for track in [0, 7, 8, if model.key == "DN2" { 15 } else { 11 }] {
                let mut io = ControlledFake::for_kind(model.key);
                let before = read_mixer(&mut io, &job).unwrap();
                let mut route = MixerRouting::default();
                route.channels[track] = Some(track as u8 + 1);
                let edit = MixerEdit {
                    track,
                    field: MixerField::GlobalMute,
                    value: 1,
                };
                let after = mixer_control::apply_edit(
                    &mut io,
                    &job,
                    &before,
                    &route,
                    edit,
                    &AtomicBool::new(false),
                )
                .unwrap();
                let mut wanted = before.clone();
                wanted.tracks[track].global_muted = Some(true);
                assert_eq!(after, wanted);
                assert_eq!(io.sent, [[0xb0 | track as u8, 94, 127]]);
                let restored = mixer_control::apply_edit(
                    &mut io,
                    &job,
                    &after,
                    &route,
                    MixerEdit { value: 0, ..edit },
                    &AtomicBool::new(false),
                )
                .unwrap();
                assert_eq!(restored, before);
                assert_eq!(io.sent[1], [0xb0 | track as u8, 94, 0]);
            }
        }
    }

    #[test]
    fn global_read_brackets_mutes_ignores_clock_and_keeps_missing_state_unknown() {
        for model in [&DN2, &SYNTAKT] {
            let (_, job, _, _) = desk(model);
            let mut io = Fake::new(model.key);
            io.tempo_drift = true;
            assert!(read_mixer(&mut io, &job).is_ok());
            assert_eq!(io.settings_reads, 2);
            io.mute_drift = true;
            assert!(read_mixer(&mut io, &job)
                .unwrap_err()
                .contains("changed during"));
            for failure in 0..3 {
                let mut io = Fake::new(model.key);
                match failure {
                    0 => io.settings[3] = 99,
                    1 => io.settings.truncate(10),
                    _ => io.fail_settings = true,
                }
                let snapshot = read_mixer(&mut io, &job).unwrap();
                assert!(snapshot.tracks.iter().all(|t| t.global_muted.is_none()));
                assert!(snapshot.tracks[0].pattern_muted.is_some());
                assert!(snapshot
                    .warnings
                    .iter()
                    .any(|w| w.contains("Global mutes unavailable")));
            }
        }
    }

    #[test]
    fn global_write_refuses_stale_unknown_cancelled_invalid_and_unconfigured_before_sending() {
        for model in [&DN2, &SYNTAKT] {
            let (_, job, _, _) = desk(model);
            for mode in 0..9 {
                let mut io = ControlledFake::for_kind(model.key);
                let mut before = read_mixer(&mut io, &job).unwrap();
                let mut route = test_routing();
                let mut edit = MixerEdit {
                    track: 0,
                    field: MixerField::GlobalMute,
                    value: 1,
                };
                match mode {
                    0 => io.reader.settings[13] ^= 2,
                    1 => io.reader.settings[3] = 99,
                    2 => before.tracks[0].global_muted = None,
                    3 => io.reader.kit[1500] ^= 1,
                    4 => io.reader.pattern[1500] ^= 1,
                    5 => route.channels[0] = Some(11),
                    6 => route.channels[0] = Some(2),
                    7 => edit.value = 127,
                    _ => {}
                }
                assert!(
                    mixer_control::apply_edit(
                        &mut io,
                        &job,
                        &before,
                        &route,
                        edit,
                        &AtomicBool::new(mode == 8)
                    )
                    .is_err(),
                    "{} mode {mode}",
                    model.key
                );
                assert!(io.sent.is_empty());
            }
        }
        assert_eq!(MixerField::GlobalMute.cc("A4"), None);
        assert_eq!(MixerField::PatternMute.cc("ST"), None);
        assert_eq!(MixerField::Level.cc("ST"), None);
        let (_, job, _, _) = desk(&SYNTAKT);
        let mut io = ControlledFake::for_kind("ST");
        let before = read_mixer(&mut io, &job).unwrap();
        let mut route = MixerRouting::default();
        route.channels[12] = Some(13);
        assert!(mixer_control::apply_edit(
            &mut io,
            &job,
            &before,
            &route,
            MixerEdit {
                track: 12,
                field: MixerField::GlobalMute,
                value: 1
            },
            &AtomicBool::new(false)
        )
        .is_err());
        assert!(io.sent.is_empty());
    }

    #[test]
    fn global_write_never_reports_success_or_retries_a_wrong_or_unverified_result() {
        for model in [&DN2, &SYNTAKT] {
            let (_, job, _, _) = desk(model);
            for mode in 0..6 {
                let mut io = ControlledFake::for_kind(model.key);
                let before = read_mixer(&mut io, &job).unwrap();
                match mode {
                    0 => io.ignore = true,
                    1 => io.wrong_track = true,
                    2 => io.fail_after_send = true,
                    _ => io.unrelated = mode - 2,
                }
                assert!(mixer_control::apply_edit(
                    &mut io,
                    &job,
                    &before,
                    &test_routing(),
                    MixerEdit {
                        track: 0,
                        field: MixerField::GlobalMute,
                        value: 1
                    },
                    &AtomicBool::new(false)
                )
                .is_err());
                assert_eq!(io.sent, [[0xb0, 94, 127]], "no automatic retry");
            }
        }
    }

    #[test]
    fn global_button_is_distinct_and_syntakt_other_controls_remain_read_only() {
        for kind in ["DN2", "ST"] {
            for (available, fx, enabled) in [
                (true, false, true),
                (false, false, true),
                (true, true, true),
                (true, false, false),
            ] {
                let ctx = egui::Context::default();
                let values = MixerTrack {
                    patch_name: Some("A long patch name".into()),
                    level: Some(60),
                    pan: Some(64),
                    pattern_muted: Some(true),
                    global_muted: available.then_some(false),
                    track_muted: None,
                };
                let frame = |events| {
                    let mut edit = None;
                    let mut out = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(360.0, 150.0),
                            )),
                            events,
                            ..Default::default()
                        },
                        |ui| {
                            edit = track_card(ui, 0, kind, fx, &values, enabled, None);
                        },
                    );
                    out.textures_delta.clear();
                    (edit, out)
                };
                let (_, out) = frame(vec![]);
                let locate = |label: &str| {
                    out.shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::epaint::Shape::Text(t) if t.galley.text() == label => {
                                Some(t.pos + t.galley.size() * 0.5)
                            }
                            _ => None,
                        })
                        .unwrap()
                };
                let click = |pos| {
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers: egui::Modifiers::NONE,
                        },
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ]
                };
                let global = locate(if available { "G" } else { "?" });
                assert!(global.x < 360.0, "controls fit narrow panel");
                assert_eq!(
                    frame(click(global)).0,
                    (available && !fx && enabled).then_some(MixerEdit {
                        track: 0,
                        field: MixerField::GlobalMute,
                        value: 1
                    })
                );
                if kind == "ST" {
                    assert!(frame(click(locate("M"))).0.is_none());
                }
            }
        }
    }

    fn test_routing() -> MixerRouting {
        let mut r = MixerRouting::default();
        for t in 0..8 {
            r.channels[t] = Some(t as u8 + 1);
        }
        r.auto_channel = Some(11);
        r.fx_channel = Some(9);
        r
    }

    #[test]
    fn mixer_edits_send_exact_ccs_and_verify_only_the_requested_change() {
        let (_, job, _, _) = desk(&DN2);
        for (field, value, cc) in [
            (MixerField::Level, 73, 95),
            (MixerField::Pan, 64, 89),
            (MixerField::PatternMute, 1, 110),
        ] {
            let mut io = ControlledFake::new();
            let before = read_mixer(&mut io, &job).unwrap();
            let after = mixer_control::apply_edit(
                &mut io,
                &job,
                &before,
                &test_routing(),
                MixerEdit {
                    track: 1,
                    field,
                    value,
                },
                &AtomicBool::new(false),
            )
            .unwrap();
            assert_eq!(io.sent, vec![[0xb1, cc, value]]);
            let mut wanted = before.clone();
            field.set(&mut wanted.tracks[1], value);
            wanted.digi = after.digi.clone();
            assert_eq!(after, wanted);
            let restored = mixer_control::apply_edit(
                &mut io,
                &job,
                &after,
                &test_routing(),
                MixerEdit {
                    track: 1,
                    field,
                    value: field.get(&before.tracks[1]).unwrap(),
                },
                &AtomicBool::new(false),
            )
            .unwrap();
            assert_eq!(restored, before);
        }
    }

    #[test]
    fn mixer_writes_refuse_stale_cancelled_unknown_and_unsafe_routes() {
        let (_, job, _, _) = desk(&DN2);
        let mut io = ControlledFake::new();
        let before = read_mixer(&mut io, &job).unwrap();
        let edit = MixerEdit {
            track: 0,
            field: MixerField::Level,
            value: 73,
        };
        for route in [
            MixerRouting::default(),
            {
                let mut r = test_routing();
                r.channels[0] = Some(11);
                r
            },
            {
                let mut r = test_routing();
                r.channels[0] = Some(9);
                r
            },
            {
                let mut r = test_routing();
                r.channels[0] = Some(2);
                r
            },
        ] {
            assert!(mixer_control::apply_edit(
                &mut io,
                &job,
                &before,
                &route,
                edit,
                &AtomicBool::new(false)
            )
            .is_err());
        }
        assert!(mixer_control::apply_edit(
            &mut io,
            &job,
            &before,
            &test_routing(),
            edit,
            &AtomicBool::new(true)
        )
        .is_err());
        let mut stale = before.clone();
        stale.slot = 0;
        assert!(mixer_control::apply_edit(
            &mut io,
            &job,
            &stale,
            &test_routing(),
            edit,
            &AtomicBool::new(false)
        )
        .is_err());
        stale = before.clone();
        stale.tracks[0].level = None;
        assert!(mixer_control::apply_edit(
            &mut io,
            &job,
            &stale,
            &test_routing(),
            edit,
            &AtomicBool::new(false)
        )
        .is_err());
        io.reader.kit[28] = 72;
        assert!(mixer_control::apply_edit(
            &mut io,
            &job,
            &before,
            &test_routing(),
            edit,
            &AtomicBool::new(false)
        )
        .is_err());
        assert!(io.sent.is_empty());
    }

    #[test]
    fn ignored_misrouted_or_unverified_writes_are_never_reported_as_success_or_retried() {
        let (_, job, _, _) = desk(&DN2);
        for mode in 0..3 {
            let mut io = ControlledFake::new();
            let before = read_mixer(&mut io, &job).unwrap();
            io.ignore = mode == 0;
            io.wrong_track = mode == 1;
            io.fail_after_send = mode == 2;
            let error = mixer_control::apply_edit(
                &mut io,
                &job,
                &before,
                &test_routing(),
                MixerEdit {
                    track: 0,
                    field: MixerField::Pan,
                    value: 64,
                },
                &AtomicBool::new(false),
            )
            .unwrap_err();
            assert!(error.contains("Change sent"));
            assert_eq!(io.sent.len(), 1);
        }
    }

    #[test]
    fn sliders_commit_on_release_and_m_button_requests_the_correct_mute_scope() {
        for a4 in [false, true] {
            let ctx = egui::Context::default();
            super::super::install_style(&ctx);
            let values = MixerTrack {
                patch_name: Some("TEST SOUND".into()),
                level: Some(60),
                pan: Some(64),
                pattern_muted: (!a4).then_some(false),
                global_muted: (!a4).then_some(false),
                track_muted: a4.then_some(false),
            };
            let frame = |events, enabled| {
                let mut result = None;
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(420.0, 150.0),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        result = track_card(
                            ui,
                            0,
                            if a4 { "A4" } else { "DN2" },
                            false,
                            &values,
                            enabled,
                            None,
                        );
                    },
                );
                output.textures_delta.clear();
                (result, output)
            };
            let (_, output) = frame(vec![], true);
            let bars: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::epaint::Shape::LineSegment { points, stroke }
                        if stroke.width == 4.0 && stroke.color == super::super::PANEL_BORDER =>
                    {
                        Some(*points)
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(bars.len(), 2);
            let pointer = |pos, pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            };
            for (index, field) in [(0, MixerField::Pan), (1, MixerField::Level)] {
                let [left, right] = bars[index];
                let start = left.lerp(right, 0.5);
                let finish = left.lerp(right, 0.75);
                assert!(frame(
                    vec![egui::Event::PointerMoved(start), pointer(start, true)],
                    true
                )
                .0
                .is_none());
                assert!(frame(vec![egui::Event::PointerMoved(finish)], true)
                    .0
                    .is_none());
                let edit = frame(vec![pointer(finish, false)], true).0.unwrap();
                assert_eq!(
                    edit,
                    MixerEdit {
                        track: 0,
                        field,
                        value: 95
                    }
                );
            }
            let m = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::epaint::Shape::Text(t)
                        if t.galley.text() == if a4 { "G" } else { "M" } =>
                    {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .unwrap();
            assert_eq!(
                frame(
                    vec![
                        egui::Event::PointerMoved(m),
                        pointer(m, true),
                        pointer(m, false)
                    ],
                    true
                )
                .0,
                Some(MixerEdit {
                    track: 0,
                    field: if a4 {
                        MixerField::TrackMute
                    } else {
                        MixerField::PatternMute
                    },
                    value: 1
                })
            );
            frame(vec![], false);
            assert!(frame(
                vec![
                    egui::Event::PointerMoved(m),
                    pointer(m, true),
                    pointer(m, false)
                ],
                false
            )
            .0
            .is_none());
            assert_eq!(values.level, Some(60));
            assert_eq!(values.pan, Some(64));
            assert_eq!(values.pattern_muted, (!a4).then_some(false));
            assert_eq!(values.track_muted, a4.then_some(false));
        }
    }

    #[derive(Clone)]
    struct Fake {
        identity: DeviceIdentity,
        pattern: Vec<u8>,
        kit: Vec<u8>,
        sound: Vec<u8>,
        settings: Vec<u8>,
        settings_reads: usize,
        mute_drift: bool,
        tempo_drift: bool,
        fail_settings: bool,
        calls: Vec<String>,
        change_slot: bool,
        change_kit: bool,
        fail_pan: bool,
    }

    impl Fake {
        fn new(kind: &str) -> Self {
            let (product_id, pattern, kit, sound): (u8, &[u8], &[u8], &[u8]) = if kind == "ST" {
                (30,
                    include_bytes!("../../../protocol/tests/fixtures/syntakt-os142-0x69-working-pattern-t1-ptn-muted.bin"),
                    include_bytes!("../../../protocol/tests/fixtures/syntakt-os142-0x6a-working-kit.bin"),
                    include_bytes!("../../../protocol/tests/fixtures/syntakt-os140-0x6b-t1-pan-C.bin"))
            } else {
                (43,
                    include_bytes!("../../../protocol/tests/fixtures/digitone2-os111-0x69-working-pattern-t3-muted.bin"),
                    include_bytes!("../../../protocol/tests/fixtures/digitone2-os111-0x6a-working-kit-t2-60.bin"),
                    include_bytes!("../../../protocol/tests/fixtures/digitone2-os111-0x6b-t1-pan-L10.bin"))
            };
            Self {
                identity: identity_from_responses(
                    &DeviceResponse {
                        product_id,
                        supported_ids: vec![],
                        reported_name: String::new(),
                    },
                    "fixture".into(),
                    "fixture".into(),
                ),
                pattern: pattern.to_vec(),
                kit: kit.to_vec(),
                sound: sound.to_vec(),
                settings: if kind == "ST" {
                    include_bytes!(
                        "../../../protocol/tests/fixtures/syntakt-os142-0x64-settings.bin"
                    )
                    .to_vec()
                } else {
                    include_bytes!(
                        "../../../protocol/tests/fixtures/digitone2-os111-0x64-settings.bin"
                    )
                    .to_vec()
                },
                settings_reads: 0,
                mute_drift: false,
                tempo_drift: false,
                fail_settings: false,
                calls: vec![],
                change_slot: false,
                change_kit: false,
                fail_pan: false,
            }
        }
    }

    impl MixerIo for Fake {
        fn project_settings(&mut self, family: u8) -> Result<Vec<u8>, String> {
            assert_eq!(Some(family), self.identity.family);
            self.settings_reads += 1;
            if self.fail_settings {
                return Err("settings timed out".into());
            }
            let mut settings = self.settings.clone();
            if self.mute_drift && self.settings_reads % 2 == 0 {
                settings[13] ^= 1;
            }
            if self.tempo_drift {
                settings[5] = settings[5].wrapping_add(self.settings_reads as u8);
            }
            Ok(settings)
        }
        fn identify(&mut self) -> Result<DeviceIdentity, String> {
            Ok(self.identity.clone())
        }
        fn working(&mut self, family: u8, request: u8) -> Result<(u8, Vec<u8>), String> {
            assert_eq!(Some(family), self.identity.family);
            let name = format!("{request:02x}");
            let second = self.calls.contains(&name);
            self.calls.push(name);
            match request {
                DUMP_WORKING_PATTERN_REQUEST => Ok((
                    if second && self.change_slot { 16 } else { 15 },
                    self.pattern.clone(),
                )),
                DUMP_WORKING_KIT_REQUEST => {
                    let mut kit = self.kit.clone();
                    if second && self.change_kit {
                        kit[28] ^= 1;
                    }
                    Ok((12, kit))
                }
                _ => panic!("unexpected request: {request:02x}"),
            }
        }
        fn track_sound(&mut self, track: u8) -> Result<Vec<u8>, String> {
            self.calls.push(format!("sound:{track}"));
            if self.fail_pan {
                Err("disconnected".into())
            } else {
                Ok(self.sound.clone())
            }
        }
    }

    impl MixerControlIo for Fake {
        fn control_change(&mut self, _: u8, _: u8, _: u8) -> Result<(), String> {
            panic!("read-only fixture must not send a CC")
        }
    }

    fn desk(model: &'static DeviceModel) -> (Session, ReadJob, Vec<PortRef>, Vec<PortRef>) {
        let mut session = Session::default();
        let mut device = Device::new(model.key, model, 16);
        device.io.input = Some(PortRef {
            id: "in".into(),
            name: "input".into(),
        });
        device.io.output = Some(PortRef {
            id: "out".into(),
            name: "output".into(),
        });
        let job = ReadJob::for_device(&device).unwrap();
        let inputs = vec![job.input.clone()];
        let outputs = vec![job.output.clone()];
        session.add_device(device);
        (session, job, inputs, outputs)
    }

    #[test]
    fn real_captures_supply_all_values_and_the_boxs_slot_not_the_scene_slot() {
        for model in [&DN2, &SYNTAKT] {
            let (session, job, _, _) = desk(model);
            let before = serde_json::to_value(&session).unwrap();
            let mut fake = Fake::new(model.key);
            let snapshot = read_mixer(&mut fake, &job).unwrap();
            assert_eq!(snapshot.slot, 15);
            assert_eq!(
                session.current_pattern(job.device).unwrap().num_tracks(),
                model.num_tracks
            );
            assert_eq!(
                snapshot.tracks.len(),
                if model.key == "DN2" { 16 } else { 13 }
            );
            assert!(snapshot.warnings.is_empty());
            if model.key == "DN2" {
                assert_eq!(snapshot.tracks[0].patch_name.as_deref(), Some("OH ICE"));
                assert_eq!(snapshot.tracks[1].level, Some(60));
                assert_eq!(snapshot.tracks[0].pan, Some(54));
                assert_eq!(snapshot.tracks[2].pattern_muted, Some(true));
                assert_eq!(snapshot.tracks[1].pattern_muted, Some(false));
            } else {
                assert_eq!(snapshot.tracks[0].patch_name.as_deref(), Some("TWAH"));
                assert_eq!(snapshot.tracks[12].patch_name, None);
                assert_eq!(snapshot.tracks[0].level, Some(26));
                assert_eq!(snapshot.tracks[0].pan, Some(64));
                assert_eq!(snapshot.tracks[0].pattern_muted, Some(true));
                assert!(snapshot.tracks[12].level.is_some());
                assert_eq!(snapshot.tracks[12].pan, None);
            }
            let sound_calls: Vec<_> = fake
                .calls
                .iter()
                .filter(|c| c.starts_with("sound:"))
                .cloned()
                .collect();
            assert_eq!(
                sound_calls,
                (0..sound_pan_tracks(model.key))
                    .map(|t| format!("sound:{t}"))
                    .collect::<Vec<_>>()
            );
            assert_eq!(&fake.calls[..2], ["69", "6a"]);
            assert_eq!(&fake.calls[fake.calls.len() - 2..], ["6a", "69"]);
            assert_eq!(serde_json::to_value(&session).unwrap(), before);
        }
    }

    #[test]
    fn unknown_fields_stay_unknown_instead_of_becoming_defaults() {
        let (_, job, _, _) = desk(&DN2);
        let mut fake = Fake::new("DN2");
        fake.kit[7] = 99;
        fake.pattern[3] = 99;
        fake.sound[12] = 99;
        let snapshot = read_mixer(&mut fake, &job).unwrap();
        assert!(snapshot
            .tracks
            .iter()
            .all(|t| t.level.is_none() && t.pan.is_none() && t.pattern_muted.is_none()));
        assert!(!snapshot.warnings.is_empty());
        assert_eq!(pan_label(None), "?");
    }

    #[test]
    fn wrong_box_is_refused_before_any_dump_and_failures_are_not_hidden() {
        let (_, job, _, _) = desk(&DN2);
        let mut fake = Fake::new("ST");
        assert!(read_mixer(&mut fake, &job)
            .unwrap_err()
            .contains("Expected"));
        assert!(fake.calls.is_empty());
        let mut fake = Fake::new("DN2");
        fake.fail_pan = true;
        assert!(read_mixer(&mut fake, &job)
            .unwrap_err()
            .contains("T1 pan read failed: disconnected"));
    }

    #[test]
    fn moving_the_box_during_a_read_refuses_the_mixed_snapshot() {
        let (_, job, _, _) = desk(&DN2);
        for kit in [false, true] {
            let mut fake = Fake::new("DN2");
            fake.change_kit = kit;
            fake.change_slot = !kit;
            assert!(read_mixer(&mut fake, &job)
                .unwrap_err()
                .contains("changed during the read"));
        }
    }

    fn pending(
        panel: &mut MixerPanel,
        job: ReadJob,
    ) -> std::sync::mpsc::Sender<Result<MixerSnapshot, String>> {
        let (tx, receiver) = channel();
        panel.pending = Some(Pending {
            job,
            epoch: panel.epoch,
            discarded: false,
            receiver,
            cancelled: Arc::new(AtomicBool::new(false)),
            editing: false,
        });
        tx
    }

    #[test]
    fn results_survive_focus_changes_but_not_rebinding_disconnect_or_session_reload() {
        let (mut session, job, inputs, outputs) = desk(&DN2);
        session.add_device(Device::new("Other DN2", &DN2, 16));
        let snapshot = read_mixer(&mut Fake::new("DN2"), &job).unwrap();
        let ctx = egui::Context::default();
        let mut panel = MixerPanel::default();
        let tx = pending(&mut panel, job.clone());
        tx.send(Ok(snapshot.clone())).unwrap();
        panel.tick(&session, &inputs, &outputs, &ctx);
        assert!(panel.readings.contains_key(&job.device));
        assert_eq!(panel.readings.len(), 1);
        panel.tick(&session, &[], &outputs, &ctx);
        assert!(panel.readings.is_empty(), "disconnect clears observations");
        let tx = pending(&mut panel, job.clone());
        session.device_mut(job.device).unwrap().io.output = None;
        panel.tick(&session, &inputs, &outputs, &ctx);
        session.device_mut(job.device).unwrap().io.output = Some(job.output.clone());
        tx.send(Ok(snapshot.clone())).unwrap();
        panel.tick(&session, &inputs, &outputs, &ctx);
        assert!(
            panel.readings.is_empty(),
            "a temporarily rebound job remains invalid"
        );
        let tx = pending(&mut panel, job.clone());
        panel.reset();
        assert!(
            panel.busy(),
            "reset must not release a worker still using MIDI"
        );
        tx.send(Ok(snapshot)).unwrap();
        panel.tick(&session, &inputs, &outputs, &ctx);
        assert!(!panel.busy());
        assert!(panel.readings.is_empty());
    }

    #[test]
    fn failed_refresh_keeps_a_labelled_previous_read_and_worker_exit_releases_busy() {
        let (session, job, inputs, outputs) = desk(&DN2);
        let ctx = egui::Context::default();
        let mut panel = MixerPanel::default();
        let tx = pending(&mut panel, job.clone());
        tx.send(Ok(read_mixer(&mut Fake::new("DN2"), &job).unwrap()))
            .unwrap();
        panel.tick(&session, &inputs, &outputs, &ctx);
        let tx = pending(&mut panel, job.clone());
        tx.send(Err("unplugged".into())).unwrap();
        panel.tick(&session, &inputs, &outputs, &ctx);
        assert_eq!(panel.errors[&job.device].1, "unplugged");
        assert!(panel.readings.contains_key(&job.device));
        drop(pending(&mut panel, job.clone()));
        panel.tick(&session, &inputs, &outputs, &ctx);
        assert!(!panel.busy());
        assert!(panel.errors[&job.device].1.contains("stopped unexpectedly"));
    }

    #[test]
    fn the_real_button_starts_the_worker_and_draws_values_without_editing_the_session() {
        let (session, job, inputs, outputs) = desk(&DN2);
        let before = serde_json::to_value(&session).unwrap();
        let ctx = egui::Context::default();
        super::super::install_style(&ctx);
        let calls = Arc::new(AtomicUsize::new(0));
        let mut panel = MixerPanel::default();
        let frame = |panel: &mut MixerPanel, events, blocked| {
            let calls = calls.clone();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(330.0, 900.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let calls = calls.clone();
                    let out = panel.ui_with(
                        ui,
                        &session,
                        Selection::default(),
                        blocked,
                        &inputs,
                        &outputs,
                        move |_| {
                            calls.fetch_add(1, Ordering::SeqCst);
                            Ok(Fake::new("DN2"))
                        },
                    );
                    assert!(!out.edited && !out.stepped && !out.reloaded && !out.settings);
                    assert!(
                        ui.min_rect().width() <= 330.0,
                        "panel must fit its allocated width"
                    );
                },
            );
            output.textures_delta.clear();
            output
        };
        let output = frame(&mut panel, vec![], false);
        let pos = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == "Read from box" => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap();
        let click = || {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        frame(&mut panel, click(), true);
        assert!(!panel.busy(), "a busy transfer blocks the button");
        frame(&mut panel, vec![], false);
        frame(&mut panel, click(), false);
        assert!(panel.busy());
        for _ in 0..200 {
            panel.tick(&session, &inputs, &outputs, &ctx);
            if !panel.busy() {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(!panel.busy());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(panel.readings[&job.device].snapshot.slot, 15);
        let output = frame(&mut panel, vec![], false);
        let text: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::epaint::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        for value in [
            "DN2 · A16",
            "60",
            "L10",
            "M",
            "OH ICE",
            "Release a slider to apply; M = pattern mute, G = global mute.",
        ] {
            assert!(
                text.iter().any(|s| s == value),
                "missing visible {value}: {text:?}"
            );
        }
        assert_eq!(serde_json::to_value(&session).unwrap(), before);
    }
    struct A4Fake {
        kit_replies: std::collections::VecDeque<Vec<u8>>,
        mute_change_during_read: bool,
        tempo_drift: bool,
        settings: Vec<u8>,
        kit: Vec<u8>,
        pattern: Vec<u8>,
        sent: Vec<[u8; 3]>,
        calls: Vec<u8>,
        kit_slot: u8,
        wrong_track: bool,
        unrelated: bool,
        ignore: bool,
        disconnect: bool,
        change_during_read: bool,
    }
    impl A4Fake {
        fn new() -> Self {
            let decode = |b: &[u8]| {
                digi_protocol::protocol::parse_sysex(b)
                    .dump
                    .unwrap()
                    .payload
            };
            Self {
                kit_replies: Default::default(),
                mute_change_during_read: false,
                tempo_drift: false,
                settings: include_bytes!(
                    "../../../protocol/tests/fixtures/analogfour-os156-mixer-unmuted-settings.bin"
                )
                .to_vec(),
                kit: decode(include_bytes!(
                    "../../../protocol/tests/fixtures/analogfour-kit-00-working-2026-08-31.syx"
                )),
                pattern: decode(include_bytes!(
                    "../../../protocol/tests/fixtures/analogfour-A16-clear-2026-08-31.syx"
                )),
                sent: vec![],
                calls: vec![],
                kit_slot: 2,
                wrong_track: false,
                unrelated: false,
                ignore: false,
                disconnect: false,
                change_during_read: false,
            }
        }
    }
    impl MixerIo for A4Fake {
        fn project_settings(&mut self, _: u8) -> Result<Vec<u8>, String> {
            panic!("A4 must never receive the gen-2 0x64 settings request")
        }
        fn identify(&mut self) -> Result<DeviceIdentity, String> {
            if self.disconnect && !self.sent.is_empty() {
                return Err("unplugged".into());
            }
            Ok(identity_from_responses(
                &DeviceResponse {
                    product_id: 4,
                    supported_ids: vec![],
                    reported_name: String::new(),
                },
                "0204".into(),
                "1.56".into(),
            ))
        }
        fn working(&mut self, family: u8, request: u8) -> Result<(u8, Vec<u8>), String> {
            assert_eq!(family, 6);
            self.calls.push(request);
            match request {
                0x6c => {
                    if self.tempo_drift {
                        self.settings[5] = self.settings[5].wrapping_add(1);
                    }
                    let mut settings = self.settings.clone();
                    if self.mute_change_during_read && self.calls.len() > 1 {
                        settings[13] ^= 1;
                    }
                    Ok((0, settings))
                }
                0x68 => Ok((
                    self.kit_slot,
                    self.kit_replies
                        .pop_front()
                        .unwrap_or_else(|| self.kit.clone()),
                )),
                0x6a => Ok((
                    if self.change_during_read && self.calls.len() > 2 {
                        16
                    } else {
                        15
                    },
                    self.pattern.clone(),
                )),
                _ => panic!("A4 must not use gen-2 request {request:02x}"),
            }
        }
        fn track_sound(&mut self, _: u8) -> Result<Vec<u8>, String> {
            panic!("A4 sounds are embedded in the kit, never fetched with 0x6b")
        }
    }
    impl MixerControlIo for A4Fake {
        fn control_change(&mut self, channel: u8, cc: u8, value: u8) -> Result<(), String> {
            self.sent.push([0xb0 | channel, cc, value]);
            if self.ignore {
                return Ok(());
            }
            let track = usize::from(channel - 11) + usize::from(self.wrong_track);
            if cc == 94 {
                if value == 0 {
                    self.settings[13] &= !(1 << track);
                } else {
                    self.settings[13] |= 1 << track;
                }
                if self.unrelated {
                    self.settings[13] ^= 1 << 4;
                }
                return Ok(());
            }
            let at = match cc {
                95 => 20 + track * 2,
                10 => 32 + track * 350 + 124,
                _ => panic!("unexpected A4 CC"),
            };
            self.kit[at] = value;
            if self.unrelated {
                self.kit[1500] ^= 1;
            }
            Ok(())
        }
    }
    fn a4_routing() -> MixerRouting {
        let mut r = MixerRouting {
            auto_channel: Some(11),
            fx_channel: Some(9),
            performance_channel: Some(10),
            cv_channel: Some(16),
            a4_channels_confirmed: true,
            ..Default::default()
        };
        for t in 0..4 {
            r.channels[t] = Some(12 + t as u8);
        }
        r
    }
    #[test]
    fn a4_reads_kit_embedded_sounds_and_brackets_its_own_requests() {
        let (_, job, _, _) = desk(&digi_core::device::A4);
        let mut io = A4Fake::new();
        let snapshot = read_mixer(&mut io, &job).unwrap();
        assert_eq!(io.calls, [0x6c, 0x6a, 0x68, 0x68, 0x6a, 0x6c]);
        assert_eq!(snapshot.slot, 15);
        assert_eq!(snapshot.a4.as_ref().unwrap().kit_slot, 2);
        assert_eq!(snapshot.tracks[0].patch_name.as_deref(), Some("ARPME"));
        assert_eq!(snapshot.tracks[0].level, Some(81));
        assert_eq!(snapshot.tracks[0].pan, Some(63));
        assert!(snapshot.tracks.iter().all(|t| t.pattern_muted.is_none()));
        io.change_during_read = true;
        io.calls.clear();
        assert!(read_mixer(&mut io, &job)
            .unwrap_err()
            .contains("changed during"));
    }
    #[test]
    fn a4_pan_accepts_a_settled_read_without_resending_the_edit() {
        let (_, job, _, _) = desk(&digi_core::device::A4);
        for late_replies in [1, 2] {
            let mut io = A4Fake::new();
            let before = read_mixer(&mut io, &job).unwrap();
            io.calls.clear();
            // The first two kits are the preflight. After CC10, the old
            // value persists for one reply (split read) or the whole pair.
            for _ in 0..2 + late_replies {
                io.kit_replies.push_back(io.kit.clone());
            }
            let after = mixer_control::apply_edit(
                &mut io,
                &job,
                &before,
                &a4_routing(),
                MixerEdit {
                    track: 0,
                    field: MixerField::Pan,
                    value: 80,
                },
                &AtomicBool::new(false),
            )
            .unwrap();
            assert_eq!(after.tracks[0].pan, Some(80));
            assert_eq!(io.sent, [[0xbb, 10, 80]]);
            assert_eq!(io.calls, [0x6c, 0x6a, 0x68, 0x68, 0x6a, 0x6c].repeat(3));
        }
    }

    #[test]
    fn a4_split_preflight_blocks_the_cc_and_unstable_readback_is_bounded() {
        let (_, job, _, _) = desk(&digi_core::device::A4);
        let mut io = A4Fake::new();
        let before = read_mixer(&mut io, &job).unwrap();
        let edit = MixerEdit {
            track: 0,
            field: MixerField::Pan,
            value: 80,
        };
        let apply = |io: &mut A4Fake| {
            mixer_control::apply_edit(
                io,
                &job,
                &before,
                &a4_routing(),
                edit,
                &AtomicBool::new(false),
            )
        };
        let old = io.kit.clone();
        let mut new = old.clone();
        new[156] = 80;
        io.calls.clear();
        io.kit_replies.extend([old.clone(), new.clone()]);
        assert!(apply(&mut io).unwrap_err().contains("kit changed during"));
        assert!(io.sent.is_empty());
        assert_eq!(io.calls.len(), 6);

        io.calls.clear();
        io.kit_replies
            .extend([old.clone(), old.clone(), old.clone(), new, old]);
        let err = apply(&mut io).unwrap_err();
        assert!(err.contains("Change sent once") && err.contains("kit changed during"));
        assert_eq!(io.sent, [[0xbb, 10, 80]]);
        assert_eq!(io.calls.len(), 18);
    }

    #[test]
    fn a4_verification_stops_on_cancellation_or_a_slot_change() {
        let (_, job, _, _) = desk(&digi_core::device::A4);
        let mut io = A4Fake::new();
        let before = read_mixer(&mut io, &job).unwrap();
        io.calls.clear();
        let err = read_after_edit(&mut io, &job, &before, &AtomicBool::new(true)).unwrap_err();
        assert!(err.contains("cancelled"));
        assert_eq!(io.calls.len(), 6);

        io.calls.clear();
        io.change_during_read = true;
        let err = read_after_edit(&mut io, &job, &before, &AtomicBool::new(false)).unwrap_err();
        assert!(err.contains("slot changed"));
        assert_eq!(io.calls.len(), 6);
        assert!(io.sent.is_empty());
    }

    #[test]
    fn a4_fresh_read_still_rejects_an_unrelated_kit_change() {
        let (_, job, _, _) = desk(&digi_core::device::A4);
        let mut io = A4Fake::new();
        let before = read_mixer(&mut io, &job).unwrap();
        io.calls.clear();
        io.kit_replies
            .extend([io.kit.clone(), io.kit.clone(), io.kit.clone()]);
        io.unrelated = true;
        let err = mixer_control::apply_edit(
            &mut io,
            &job,
            &before,
            &a4_routing(),
            MixerEdit {
                track: 0,
                field: MixerField::Level,
                value: 60,
            },
            &AtomicBool::new(false),
        )
        .unwrap_err();
        assert!(err.contains("did not match"));
        assert_eq!(io.sent, [[0xbb, 95, 60]]);
        assert_eq!(io.calls.len(), 18);
    }

    #[test]
    fn a4_controls_use_dedicated_channels_and_restore_the_full_baseline() {
        let (_, job, _, _) = desk(&digi_core::device::A4);
        for track in 0..4 {
            for (field, cc) in [
                (MixerField::Level, 95),
                (MixerField::Pan, 10),
                (MixerField::TrackMute, 94),
            ] {
                let mut io = A4Fake::new();
                let before = read_mixer(&mut io, &job).unwrap();
                let edit = MixerEdit {
                    track,
                    field,
                    value: if field == MixerField::TrackMute {
                        1
                    } else {
                        54
                    },
                };
                let after = mixer_control::apply_edit(
                    &mut io,
                    &job,
                    &before,
                    &a4_routing(),
                    edit,
                    &AtomicBool::new(false),
                )
                .unwrap();
                assert_eq!(io.sent, [[0xbb + track as u8, cc, edit.value]]);
                let restored = mixer_control::apply_edit(
                    &mut io,
                    &job,
                    &after,
                    &a4_routing(),
                    MixerEdit {
                        value: field.get(&before.tracks[track]).unwrap(),
                        ..edit
                    },
                    &AtomicBool::new(false),
                )
                .unwrap();
                assert_eq!(restored, before);
            }
        }
    }
    #[test]
    fn a4_rejects_stale_kit_slots_hidden_changes_mute_and_reserved_channels() {
        let (_, job, _, _) = desk(&digi_core::device::A4);
        let mut io = A4Fake::new();
        let before = read_mixer(&mut io, &job).unwrap();
        let edit = MixerEdit {
            track: 0,
            field: MixerField::Level,
            value: 80,
        };
        let apply = |io: &mut A4Fake, route: &MixerRouting, edit, cancel| {
            mixer_control::apply_edit(io, &job, &before, route, edit, &AtomicBool::new(cancel))
        };
        for channel in [9, 10, 11, 13, 16] {
            let mut r = a4_routing();
            r.channels[0] = Some(channel);
            assert!(apply(&mut io, &r, edit, false).is_err());
        }
        let mut r = a4_routing();
        r.a4_channels_confirmed = false;
        assert!(apply(&mut io, &r, edit, false).is_err());
        assert!(apply(
            &mut io,
            &a4_routing(),
            MixerEdit {
                field: MixerField::PatternMute,
                value: 1,
                ..edit
            },
            false
        )
        .is_err());
        assert!(apply(&mut io, &a4_routing(), edit, true).is_err());
        io.kit_slot += 1;
        assert!(apply(&mut io, &a4_routing(), edit, false)
            .unwrap_err()
            .contains("changed since"));
        io.kit_slot -= 1;
        io.kit[1500] ^= 1;
        assert!(apply(&mut io, &a4_routing(), edit, false)
            .unwrap_err()
            .contains("changed since"));
        assert!(io.sent.is_empty());
    }
    #[test]
    fn a4_does_not_claim_success_for_wrong_track_unrelated_change_or_disconnect() {
        let (_, job, _, _) = desk(&digi_core::device::A4);
        for case in 0..4 {
            let mut io = A4Fake::new();
            let before = read_mixer(&mut io, &job).unwrap();
            io.wrong_track = case == 0;
            io.unrelated = case == 1;
            io.ignore = case == 2;
            io.disconnect = case == 3;
            let error = mixer_control::apply_edit(
                &mut io,
                &job,
                &before,
                &a4_routing(),
                MixerEdit {
                    track: 0,
                    field: MixerField::Pan,
                    value: 54,
                },
                &AtomicBool::new(false),
            )
            .unwrap_err();
            assert!(error.starts_with("Change sent"), "{error}");
            assert_eq!(io.sent.len(), 1);
        }
    }
    #[test]
    fn a4_panel_keeps_compact_cards_and_labels_track_mute_scope() {
        let (session, job, inputs, outputs) = desk(&digi_core::device::A4);
        let before = serde_json::to_value(&session).unwrap();
        let mut panel = MixerPanel::default();
        let mut io = A4Fake::new();
        io.settings[13] = 1;
        let snapshot = read_mixer(&mut io, &job).unwrap();
        panel.readings.insert(
            job.device,
            Reading {
                job,
                snapshot,
                at: Instant::now(),
            },
        );
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(330.0, 900.0),
                )),
                ..Default::default()
            },
            |ui| {
                panel.ui_with(
                    ui,
                    &session,
                    Selection::default(),
                    false,
                    &inputs,
                    &outputs,
                    |_| Ok(A4Fake::new()),
                );
                assert!(ui.min_rect().width() <= 330.0);
            },
        );
        output.textures_delta.clear();
        let text: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::epaint::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        for expected in ["A4 · A16", "ARPME", "81", "L1", "-", "G"] {
            assert!(
                text.iter().any(|s| s == expected),
                "missing {expected}: {text:?}"
            );
        }
        assert!(text
            .iter()
            .any(|s| s.contains("G toggles global track mute")));
        assert!(!text.iter().any(|s| s == "M"));
        assert!(output.shapes.iter().any(|s| matches!(&s.shape,
            egui::epaint::Shape::Rect(r) if r.fill == GLOBAL_MUTE_COLOR)));
        assert!(!output.shapes.iter().any(|s| matches!(&s.shape,
            egui::epaint::Shape::Rect(r) if r.fill == PATTERN_MUTE_COLOR)));
        assert_eq!(serde_json::to_value(&session).unwrap(), before);
    }
    #[test]
    fn a4_mute_reads_tolerate_tempo_drift_but_reject_moving_mutes() {
        let (_, job, _, _) = desk(&digi_core::device::A4);
        let mut io = A4Fake::new();
        io.tempo_drift = true;
        let before = read_mixer(&mut io, &job).unwrap();
        assert_eq!(before.tracks[0].track_muted, Some(false));
        io.mute_change_during_read = true;
        io.calls.clear();
        assert!(read_mixer(&mut io, &job).is_err());
    }

    #[test]
    fn a4_mute_requires_known_shape_and_fresh_state_and_checks_all_six_bits() {
        let (_, job, _, _) = desk(&digi_core::device::A4);
        let edit = MixerEdit {
            track: 0,
            field: MixerField::TrackMute,
            value: 1,
        };
        for case in 0..5 {
            let mut io = A4Fake::new();
            if case == 0 {
                io.settings[3] = 99;
            }
            let before = read_mixer(&mut io, &job).unwrap();
            if case == 1 {
                io.settings[13] ^= 1 << 3;
            }
            io.wrong_track = case == 2;
            io.unrelated = case == 3;
            io.ignore = case == 4;
            assert!(mixer_control::apply_edit(
                &mut io,
                &job,
                &before,
                &a4_routing(),
                edit,
                &AtomicBool::new(false)
            )
            .is_err());
            assert_eq!(io.sent.len(), usize::from(case >= 2));
        }
    }
}
