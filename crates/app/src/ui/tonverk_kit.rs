//! Offline Tonverk instrument workspace, hosted by Kit Builder.
use super::tonverk_files;
use digi_core::tonverk_kit::KitDraft;
use digi_protocol::tonverk_instrument::{nearest_layers, SampleSlot, VelocityLayer, DRUM_PITCHES};
use eframe::egui::{self, Ui};
use std::{
    path::PathBuf,
    sync::{
        mpsc::{channel, Receiver},
        Arc,
    },
};

pub struct KitPanel {
    pub slot: usize,
    layer: usize,
    velocity: u8,
    message: String,
    details: String,
    error: bool,
    diagnostics: Vec<String>,
    diagnosed: Option<KitDraft>,
    export: Option<Receiver<Result<PathBuf, String>>>,
}

impl Default for KitPanel {
    fn default() -> Self {
        Self {
            slot: 0,
            layer: 0,
            velocity: 100,
            message: String::new(),
            details: String::new(),
            error: false,
            diagnostics: Vec::new(),
            diagnosed: None,
            export: None,
        }
    }
}

impl KitPanel {
    pub(in crate::ui) fn busy(&self) -> bool {
        self.export.is_some()
    }

    pub(super) fn focus_slot(&mut self, slot: usize) {
        if self.slot != slot && slot < DRUM_PITCHES.len() {
            self.slot = slot;
            self.layer = 0;
        }
    }

    /// Returns a changed draft only. The shell owns persistence and undo.
    pub fn ui(&mut self, ui: &mut Ui, current: Option<&Arc<KitDraft>>) -> Option<Arc<KitDraft>> {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            ui.spacing_mut().button_padding = egui::vec2(9.0, 5.0);
            ui.spacing_mut().interact_size.y = 28.0;
            self.workspace(ui, current)
        })
        .inner
    }

    fn status(&mut self, message: impl Into<String>, details: impl Into<String>, error: bool) {
        self.message = message.into();
        self.details = details.into();
        self.error = error;
    }

    fn workspace(&mut self, ui: &mut Ui, current: Option<&Arc<KitDraft>>) -> Option<Arc<KitDraft>> {
        if self.diagnosed.as_ref() != current.map(|kit| kit.as_ref()) {
            self.diagnostics.clear();
            self.diagnosed = None;
        }
        if let Some(receiver) = &self.export {
            match receiver.try_recv() {
                Ok(result) => {
                    match result {
                        Ok(path) => self.status("Kit exported", path.display().to_string(), false),
                        Err(e) => self.status("Export failed", e, true),
                    }
                    self.export = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.status(
                        "Export failed",
                        "The export worker stopped. Try exporting again.",
                        true,
                    );
                    self.export = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                }
            }
        }
        let mut draft = current.map(|kit| (**kit).clone());
        let mut replacement = None;
        // Keep the same toolbar order at narrow widths; only the name wraps.
        let wide = ui.available_width() >= 620.0;
        if !wide {
            self.kit_name(ui, draft.as_mut(), ui.available_width());
        }
        ui.horizontal(|ui| {
            if wide {
                let name_width = (ui.available_width() - 240.0).max(120.0);
                self.kit_name(ui, draft.as_mut(), name_width);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        draft.is_some() && self.export.is_none(),
                        egui::Button::new("Export kit…"),
                    )
                    .on_hover_text(
                        "Create a folder containing the instrument and all its WAV files",
                    )
                    .clicked()
                {
                    self.export_dialog(draft.as_ref().unwrap());
                }
                ui.menu_button("Kit", |ui| {
                    if ui.button("New kit").clicked() {
                        replacement = Some(Arc::new(KitDraft::default()));
                        self.status("", "", false);
                        ui.close();
                    }
                    if ui.button("Import kit…").clicked() {
                        ui.close();
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Tonverk kit / DRS draft", &["eldrum", "json"])
                            .pick_file()
                        {
                            match tonverk_files::import_kit(&path) {
                                Ok(kit) => {
                                    self.diagnostics = tonverk_files::diagnostics(&kit);
                                    self.diagnosed = Some(kit.clone());
                                    self.status("Kit imported", path.display().to_string(), false);
                                    replacement = Some(Arc::new(kit));
                                }
                                Err(e) => self.status("Import failed", e, true),
                            }
                        }
                    }
                    ui.separator();
                    if ui
                        .add_enabled(draft.is_some(), egui::Button::new("Check samples"))
                        .clicked()
                    {
                        let kit = draft.as_ref().unwrap();
                        self.diagnostics = tonverk_files::diagnostics(kit);
                        self.diagnosed = Some(kit.clone());
                        if self.diagnostics.is_empty() {
                            self.status("Samples ready", "", false);
                        } else {
                            self.status("Samples need attention", "", true);
                        }
                        ui.close();
                    }
                });
                if self.export.is_some() {
                    ui.spinner();
                }
            });
        });
        if let Some(kit) = replacement {
            self.slot = 0;
            self.layer = 0;
            return Some(kit);
        }
        if !self.message.is_empty() {
            ui.horizontal_wrapped(|ui| {
                let color = if self.error {
                    ui.visuals().warn_fg_color
                } else {
                    super::TEXT_SECONDARY
                };
                ui.colored_label(color, &self.message);
                if !self.error && !self.details.is_empty() {
                    ui.menu_button("Details", |ui| {
                        ui.set_max_width(420.0);
                        ui.label(&self.details);
                    });
                }
                if ui
                    .small_button("×")
                    .on_hover_text("Dismiss message")
                    .clicked()
                {
                    self.message.clear();
                    self.details.clear();
                    self.error = false;
                }
            });
            if self.error && !self.details.is_empty() {
                ui.add(egui::Label::new(&self.details).wrap());
            }
        }
        for issue in &self.diagnostics {
            ui.colored_label(ui.visuals().warn_fg_color, issue);
        }
        let Some(mut draft) = draft else {
            ui.add_space(20.0);
            ui.heading("Build an eight-part kit");
            ui.label("Start with an empty kit or import a Tonverk instrument.");
            if ui.button("Create kit").clicked() {
                return Some(Arc::new(KitDraft::default()));
            }
            return None;
        };
        ui.add_space(8.0);
        self.subtracks(ui, &draft);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let name_width = (ui.available_width() - 140.0).max(70.0);
            ui.add_sized([name_width, 28.0], egui::TextEdit::singleline(&mut draft.labels[self.slot])
                .font(egui::TextStyle::Heading).hint_text("Subtrack name"))
                .on_hover_text("Name this subtrack in DRS");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button("Subtrack", |ui| {
                    ui.label(format!("Subtrack {} · MIDI note {}", self.slot + 1, DRUM_PITCHES[self.slot]));
                    ui.separator();
                    if ui.add_enabled(draft.zone(self.slot).is_some(), egui::Button::new("Remove all layers"))
                        .on_hover_text("Remove every layer and sample assignment from this subtrack. WAV files are kept. Undo is available.").clicked() {
                        draft.instrument.key_zones.retain(|zone| zone.pitch != DRUM_PITCHES[self.slot]);
                        self.layer = 0;
                        ui.close();
                    }
                });
            });
        });
        ui.add_space(8.0);
        if wide {
            ui.horizontal_top(|ui| {
                let layers_width = 220.0;
                ui.allocate_ui_with_layout(
                    egui::vec2(layers_width, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(layers_width);
                        self.layers(ui, &mut draft);
                    },
                );
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    self.samples(ui, &mut draft);
                });
            });
        } else {
            self.layers(ui, &mut draft);
            ui.add_space(8.0);
            ui.separator();
            self.samples(ui, &mut draft);
        }
        ui.add_space(12.0);
        egui::CollapsingHeader::new("Velocity tester").id_salt("tonverk-layer-preview").show(ui, |ui| {
            ui.weak("Visual only · no sound is played");
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::Slider::new(&mut self.velocity, 1..=127).text("Velocity"));
                if let Some(zone) = draft.zone(self.slot) {
                    let nearest = nearest_layers(&zone.velocity_layers, self.velocity);
                    let names = nearest.iter().map(|i| (i + 1).to_string()).collect::<Vec<_>>().join(", ");
                    if !names.is_empty() {
                        ui.label(if nearest.len() == 1 { format!("Layer {names}") } else { format!("Tie: layers {names}") })
                            .on_hover_text("Shows the nearest velocity centre. Tonverk's handling of exact ties is unverified.");
                    }
                }
            });
        });
        current
            .filter(|kit| draft != ***kit)
            .map(|_| Arc::new(draft))
    }

    fn kit_name(&self, ui: &mut Ui, draft: Option<&mut KitDraft>, width: f32) {
        if let Some(draft) = draft {
            ui.add_sized(
                [width, 32.0],
                egui::TextEdit::singleline(&mut draft.instrument.name)
                    .font(egui::FontId::proportional(20.0))
                    .hint_text("Kit name"),
            )
            .on_hover_text("Kit name");
        } else {
            ui.heading("Tonverk kit");
        }
    }

    fn subtracks(&mut self, ui: &mut Ui, draft: &KitDraft) {
        let columns = if ui.available_width() >= 1000.0 {
            8
        } else if ui.available_width() >= 500.0 {
            4
        } else {
            2
        };
        let width =
            ((ui.available_width() - (columns - 1) as f32 * 8.0) / columns as f32).max(50.0);
        egui::Grid::new("tonverk-slots")
            .num_columns(columns)
            .spacing([8.0, 8.0])
            .show(ui, |ui| {
                for (slot, pitch) in DRUM_PITCHES.iter().enumerate() {
                    let layers = draft
                        .zone(slot)
                        .map_or(0, |zone| zone.velocity_layers.len());
                    let name = if draft.labels[slot] == format!("Subtrack {}", slot + 1) {
                        draft.labels[slot].clone()
                    } else {
                        format!("{} · {}", slot + 1, draft.labels[slot])
                    };
                    let detail = match layers {
                        0 => "Empty".into(),
                        1 => "1 layer".into(),
                        n => format!("{n} layers"),
                    };
                    if super::presets::kit_tile(
                        ui,
                        egui::vec2(width, 58.0),
                        &format!("{name}\n{detail}"),
                        self.slot == slot,
                    )
                    .on_hover_text(format!("MIDI note {pitch}"))
                    .clicked()
                    {
                        self.focus_slot(slot);
                    }
                    if (slot + 1) % columns == 0 {
                        ui.end_row();
                    }
                }
            });
    }

    fn layers(&mut self, ui: &mut Ui, draft: &mut KitDraft) {
        ui.strong("Velocity layers")
            .on_hover_text(VELOCITY_VOLUME_TIP);
        ui.horizontal(|ui| {
                if ui
                    .button("+ Add")
                    .on_hover_text("Add a velocity layer to this subtrack")
                    .clicked()
                {
                    let zone = draft.zone_mut(self.slot);
                    let centre = [100u8, 40, 127, 1]
                        .into_iter()
                        .chain(1..=127)
                        .map(|v| f64::from(v) / 127.0)
                        .find(|v| {
                            !zone
                                .velocity_layers
                                .iter()
                                .any(|layer| layer.velocity == *v)
                        });
                    if let Some(centre) = centre {
                        zone.velocity_layers.push(VelocityLayer::new(centre));
                        self.layer = zone.velocity_layers.len() - 1;
                    } else {
                        self.status(
                            "No unused velocity centre",
                            "Edit an existing centre before adding another layer.",
                            true,
                        );
                    }
                }
            let count = draft.zone(self.slot).map_or(0, |zone| zone.velocity_layers.len());
            self.layer = self.layer.min(count.saturating_sub(1));
            if ui.add_enabled(count > 0, egui::Button::new(
                egui::RichText::new("− Remove").color(egui::Color32::from_rgb(239, 122, 122))
            )).on_hover_text("Remove the selected layer and its sample assignments. WAV files are kept. Undo is available.").clicked() {
                draft.zone_mut(self.slot).velocity_layers.remove(self.layer);
                self.layer = self.layer.min(count.saturating_sub(2));
            }
        });
        let Some(zone) = draft.zone(self.slot) else {
            ui.weak("Add a layer to assign samples.");
            return;
        };
        let count = zone.velocity_layers.len();
        self.layer = self.layer.min(count.saturating_sub(1));
        if count > 0 {
            velocity_scale(ui);
        }
        let ranges = velocity_ranges(&zone.velocity_layers);
        let mut order: Vec<_> = (0..count).collect();
        order.sort_by(|&a, &b| {
            zone.velocity_layers[a]
                .velocity
                .total_cmp(&zone.velocity_layers[b].velocity)
        });
        let mut moved = None;
        for index in order {
            let (response, centre) = velocity_step(
                ui,
                ui.id().with(("velocity-layer", self.slot, index)),
                index,
                &zone.velocity_layers[index],
                ranges[index],
                index == self.layer,
            );
            if response.clicked() || response.dragged() {
                self.layer = index;
            }
            if let Some(centre) = centre {
                moved = Some((index, centre));
            }
        }
        if let Some((index, centre)) = moved {
            draft.zone_mut(self.slot).velocity_layers[index].velocity = centre;
        }
        if count == 0 {
            return;
        }
        ui.horizontal(|ui| {
            ui.label("Centre").on_hover_text("The layer nearest the played velocity is selected. Imported precision is preserved until you edit this value.");
            let layer = &mut draft.zone_mut(self.slot).velocity_layers[self.layer];
            let mut centre = layer.velocity * 127.0;
            if ui.add(egui::DragValue::new(&mut centre).range(0.0..=127.0).speed(0.1).max_decimals(3)).changed() {
                layer.velocity = centre / 127.0;
            }
        });
    }

    fn samples(&mut self, ui: &mut Ui, draft: &mut KitDraft) {
        let Some(layer) = draft
            .zone(self.slot)
            .and_then(|zone| zone.velocity_layers.get(self.layer))
        else {
            ui.strong("Samples");
            ui.weak("Choose a velocity layer to add samples.");
            return;
        };
        let count = layer.sample_slots.len();
        let mut add = false;
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("Layer {} samples", self.layer + 1));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                add = ui.button("+ Add samples…").clicked();
            });
        });
        let layer = &mut draft.zone_mut(self.slot).velocity_layers[self.layer];
        ui.horizontal_wrapped(|ui| {
            ui.label("Round robin")
                .on_hover_text("Chooses which sample plays each time this layer is triggered");
            egui::ComboBox::from_id_salt(("tonverk-strategy", self.slot, self.layer))
                .width(164.0)
                .selected_text(strategy_label(&layer.strategy))
                .show_ui(ui, |ui| {
                    for (strategy, label, description) in ROUND_ROBIN_MODES {
                        ui.selectable_value(&mut layer.strategy, strategy.into(), label)
                            .on_hover_text(description);
                    }
                })
                .response
                .on_hover_text("Chooses the sample order within this velocity layer.");
        });
        if count == 0 {
            ui.weak("Add WAV files to this layer.");
        }
        let mut action = None;
        let slots = layer.sample_slots.clone();
        for (index, sample) in slots.iter().enumerate() {
            ui.push_id((self.slot, self.layer, index), |ui| {
                egui::Frame::new().fill(super::INSET_BG).inner_margin(8.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.weak(format!("{}", index + 1));
                        let missing = !draft.assets.get(&sample.sample).is_some_and(|path| path.is_file());
                        let label_width = (ui.available_width() - 95.0).max(30.0);
                        ui.allocate_ui_with_layout(egui::vec2(label_width, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(egui::RichText::new(&sample.sample).color(super::TEXT_PRIMARY)).truncate())
                                .on_hover_text(&sample.sample);
                        });
                        ui.menu_button(if missing { "Missing" } else { "Actions" }, |ui| {
                            if ui.add_enabled(index > 0, egui::Button::new("Move earlier")).clicked() { action = Some((index, SampleAction::Up)); ui.close(); }
                            if ui.add_enabled(index + 1 < count, egui::Button::new("Move later")).clicked() { action = Some((index, SampleAction::Down)); ui.close(); }
                            ui.separator();
                            if ui.button("Relink WAV…").on_hover_text("Choose a file for this sample reference everywhere it is used. Keeps trim and loop settings.").clicked() { action = Some((index, SampleAction::Locate)); ui.close(); }
                            if ui.button("Remove from layer").clicked() { action = Some((index, SampleAction::Remove)); ui.close(); }
                        });
                    });
                });
            });
        }
        if let Some((index, action)) = action {
            let layer = &mut draft.zone_mut(self.slot).velocity_layers[self.layer];
            match action {
                SampleAction::Up => layer.sample_slots.swap(index, index - 1),
                SampleAction::Down => layer.sample_slots.swap(index, index + 1),
                SampleAction::Remove => {
                    layer.sample_slots.remove(index);
                }
                SampleAction::Locate => {
                    let key = layer.sample_slots[index].sample.clone();
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("WAV audio", &["wav"])
                        .pick_file()
                    {
                        match tonverk_files::inspect_wave(&path) {
                            Ok(_) => {
                                draft.assets.insert(key, path);
                            }
                            Err(e) => self.status("Could not relink sample", e, true),
                        }
                    }
                }
            }
        }
        if add {
            if let Some(paths) = rfd::FileDialog::new()
                .add_filter("WAV audio", &["wav"])
                .pick_files()
            {
                self.add_samples(draft, paths);
            }
        }
        let drop_zone = egui::Frame::new()
            .stroke(egui::Stroke::new(1.0, super::PANEL_BORDER))
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.weak("Drop WAVs here");
            })
            .response;
        if ui.ctx().input(|input| {
            input
                .pointer
                .hover_pos()
                .is_some_and(|pos| drop_zone.rect.contains(pos))
        }) {
            let paths = ui.ctx().input(|input| {
                input
                    .raw
                    .dropped_files
                    .iter()
                    .map(|file| file.path().to_path_buf())
                    .collect::<Vec<_>>()
            });
            if !paths.is_empty() {
                self.add_samples(draft, paths);
            }
        }
    }

    fn export_dialog(&mut self, draft: &KitDraft) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Export kit to a new folder")
            .set_file_name("Tonverk Kit")
            .save_file()
        {
            let captured = draft.clone();
            let (sender, receiver) = channel();
            self.export = Some(receiver);
            std::thread::spawn(move || {
                let result = tonverk_files::export_bundle(&captured, &path).map(|()| path);
                let _ = sender.send(result);
            });
        }
    }

    fn add_samples(&mut self, draft: &mut KitDraft, paths: Vec<PathBuf>) {
        for path in &paths {
            if let Err(e) = tonverk_files::inspect_wave(path) {
                self.status(
                    "Could not add samples",
                    format!("{}: {e}", path.display()),
                    true,
                );
                return;
            }
        }
        for path in paths {
            let key = draft.add_asset(path);
            draft.zone_mut(self.slot).velocity_layers[self.layer]
                .sample_slots
                .push(SampleSlot::new(key));
        }
        self.diagnostics.clear();
    }
}

const VELOCITY_VOLUME_TIP: &str = "To select layers without velocity also scaling their volume, set Velocity to Volume to Off in Tonverk's AMP settings. Change this on Tonverk; DRS does not set it. Samples can still differ in loudness.";

// Native strategy identifiers: https://www.elektronauts.com/t/subtrack-round-robin/238226/77
pub(super) const ROUND_ROBIN_MODES: [(&str, &str, &str); 5] = [
    (
        "Forward",
        "Forward (FWD)",
        "Play first to last, then start again.",
    ),
    (
        "PingPong",
        "Ping-pong (P-P)",
        "Play forwards, then backwards, back and forth.",
    ),
    (
        "Reverse",
        "Reverse (REV)",
        "Play last to first, then start again.",
    ),
    ("Random", "Random (RND)", "Choose samples randomly."),
    (
        "RandomNoRepeat",
        "Random no repeat (RNR)",
        "Choose randomly, without playing the same sample twice in a row.",
    ),
];

pub(super) fn strategy_label(strategy: &str) -> &str {
    ROUND_ROBIN_MODES
        .iter()
        .find(|(value, _, _)| *value == strategy)
        .map_or(strategy, |(_, label, _)| *label)
}

/// Integer MIDI coverage used by the visual preview, including every tied layer.
/// These are inferred ranges, not stored instrument fields or measured boundaries.
pub(super) fn velocity_ranges(layers: &[VelocityLayer]) -> Vec<Option<(u8, u8)>> {
    let mut ranges = vec![None; layers.len()];
    for velocity in 1..=127 {
        for index in nearest_layers(layers, velocity) {
            let range = ranges[index].get_or_insert((velocity, velocity));
            range.1 = velocity;
        }
    }
    ranges
}

fn velocity_scale(ui: &mut Ui) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 16.0), egui::Sense::hover());
    let painter = ui.painter();
    for (value, align) in [
        (1, egui::Align2::LEFT_CENTER),
        (64, egui::Align2::CENTER_CENTER),
        (127, egui::Align2::RIGHT_CENTER),
    ] {
        let x = egui::lerp(
            (rect.left() + 8.0)..=(rect.right() - 8.0),
            (value - 1) as f32 / 126.0,
        );
        painter.text(
            egui::pos2(x, rect.center().y),
            align,
            value.to_string(),
            egui::TextStyle::Small.resolve(ui.style()),
            ui.visuals().weak_text_color(),
        );
    }
}

fn velocity_step(
    ui: &mut Ui,
    id: egui::Id,
    index: usize,
    layer: &VelocityLayer,
    range: Option<(u8, u8)>,
    selected: bool,
) -> (egui::Response, Option<f64>) {
    let range_label = range.map_or_else(
        || "No integer velocities".into(),
        |(low, high)| format!("{low}–{high}"),
    );
    let samples = layer.sample_slots.len();
    let detail = format!(
        "Layer {} · {samples} {}",
        index + 1,
        if samples == 1 { "sample" } else { "samples" }
    );
    let label = format!(
        "{detail} · velocity {range_label} · centre {:.3}",
        layer.velocity * 127.0
    );
    let (_, rect) = ui.allocate_space(egui::vec2(ui.available_width(), 54.0));
    let row = ui.interact(rect, id, egui::Sense::click());
    let rail = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 8.0, rect.bottom() - 28.0),
        egui::pos2(rect.right() - 8.0, rect.bottom() - 6.0),
    );
    let centre_x = rail.left() + rail.width() * (layer.velocity as f32).clamp(0.0, 1.0);
    let band = range.map_or_else(
        || {
            egui::Rect::from_center_size(
                egui::pos2(centre_x, rail.center().y),
                egui::vec2(4.0, rail.height()),
            )
        },
        |(low, high)| {
            egui::Rect::from_min_max(
                egui::pos2(
                    rail.left() + rail.width() * f32::from(low - 1) / 127.0,
                    rail.top(),
                ),
                egui::pos2(
                    rail.left() + rail.width() * f32::from(high) / 127.0,
                    rail.bottom(),
                ),
            )
        },
    );
    let handle = ui.interact(
        band.expand2(egui::vec2(3.0, 0.0)),
        id.with("band"),
        egui::Sense::click_and_drag(),
    );
    let start_id = id.with("drag-start");
    if handle.drag_started() {
        ui.data_mut(|data| data.insert_temp(start_id, layer.velocity));
    }
    let centre = if handle.dragged() {
        ui.data(|data| data.get_temp::<f64>(start_id)).map(|start| {
            (start + f64::from(handle.total_drag_delta().unwrap_or_default().x / rail.width()))
                .clamp(0.0, 1.0)
        })
    } else {
        None
    };
    let cursor = if handle.dragged() {
        egui::CursorIcon::Grabbing
    } else {
        egui::CursorIcon::Grab
    };
    let response = row.union(handle.on_hover_cursor(cursor));
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), selected, &label)
    });
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact_selectable(&response, selected);
        let painter = ui.painter_at(rect.intersect(ui.clip_rect()));
        if selected || response.hovered() || response.has_focus() {
            let row_fill = if selected {
                ui.visuals().selection.bg_fill.gamma_multiply(0.18)
            } else {
                visuals.weak_bg_fill
            };
            painter.rect_filled(rect, 3.0, row_fill);
            painter.rect_stroke(rect, 3.0, visuals.bg_stroke, egui::StrokeKind::Inside);
        }
        let text: egui::WidgetText = detail.into();
        let galley = text.into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            rect.width() - 16.0,
            egui::TextStyle::Body,
        );
        painter.galley(
            rect.min + egui::vec2(8.0, 4.0),
            galley,
            visuals.text_color(),
        );
        painter.line_segment(
            [rail.left_center(), rail.right_center()],
            ui.visuals().widgets.noninteractive.bg_stroke,
        );
        {
            let fill = if selected {
                ui.visuals().selection.bg_fill
            } else {
                ui.visuals().widgets.inactive.bg_fill
            };
            painter.rect_filled(band, 2.0, fill);
            let text: egui::WidgetText = range_label.into();
            let galley = text.into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Small,
            );
            if galley.size().x + 8.0 <= band.width() {
                painter.galley(
                    band.center() - galley.size() / 2.0,
                    galley,
                    visuals.text_color(),
                );
            }
        }
        let centre_x = rail.left() + rail.width() * (layer.velocity as f32).clamp(0.0, 1.0);
        painter.line_segment(
            [
                egui::pos2(centre_x, rail.top() - 3.0),
                egui::pos2(centre_x, rail.top() + 3.0),
            ],
            egui::Stroke::new(2.0, visuals.text_color()),
        );
    }
    (response.on_hover_text(format!("{label}\nDrag the rectangle left or right to move its velocity centre.\nRanges preview the nearest centre. Ties may overlap; exact hardware boundaries are unverified.")), centre)
}

pub fn help(ui: &mut Ui) {
    egui::CollapsingHeader::new("Kit Builder help").default_open(true).show(ui, |ui| {
        ui.label("Select a subtrack, add velocity layers, then add samples to each layer. Drag a layer rectangle horizontally to move its velocity centre. The nearest velocity centre chooses the layer; Round robin chooses a sample within it.");
        ui.label(VELOCITY_VOLUME_TIP);
        ui.label("Save your DRS session to keep edits. Undo/Redo applies to kit edits. Export kit creates a portable folder with Kit.eldrum and its WAV files; load that instrument on Tonverk.");
        ui.label("Subtrack > Remove all layers clears only that subtrack's assignments. − Remove clears the selected layer. Neither deletes WAV files.");
        ui.label("Velocity tester is visual only. Layered kits and Forward round robins were tested on Tonverk OS 1.5.1. Other modes, velocity boundaries and reset behavior are not fully validated.");
    });
    ui.separator();
}

enum SampleAction {
    Up,
    Down,
    Locate,
    Remove,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn velocity_rectangle_drag_keeps_its_grab_offset_and_layer_identity() {
        let ctx = egui::Context::default();
        let initial = 0.2509804;
        let mut layers = vec![VelocityLayer::new(initial), VelocityLayer::new(0.6)];
        let mut rects = [egui::Rect::NOTHING; 2];
        let mut frame = |events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(300.0, 300.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.set_width(220.0);
                    let ranges = velocity_ranges(&layers);
                    let mut order = [0, 1];
                    order.sort_by(|&a, &b| layers[a].velocity.total_cmp(&layers[b].velocity));
                    for index in order {
                        let (response, value) = velocity_step(
                            ui,
                            egui::Id::new(("test-layer", index)),
                            index,
                            &layers[index],
                            ranges[index],
                            false,
                        );
                        rects[index] = response.rect;
                        if let Some(value) = value {
                            layers[index].velocity = value;
                        }
                    }
                },
            );
            output.textures_delta.clear();
            (
                rects,
                layers
                    .iter()
                    .map(|layer| layer.velocity)
                    .collect::<Vec<_>>(),
            )
        };
        let (rects, _) = frame(vec![]);
        let start = egui::pos2(rects[0].left() + 30.0, rects[0].bottom() - 17.0);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(start)]);
        let (_, values) = frame(vec![button(start, true)]);
        assert_eq!(
            values[0], initial,
            "Grabbing the band must not snap its centre to the pointer"
        );
        let (_, values) = frame(vec![button(start, false)]);
        assert_eq!(values[0], initial, "A click only selects");
        frame(vec![button(start, true)]);
        for delta in [20.0, 50.0, 100.0, 130.0, 300.0, -300.0] {
            let (_, values) = frame(vec![egui::Event::PointerMoved(
                start + egui::vec2(delta, 0.0),
            )]);
            let expected = (initial + f64::from(delta / (rects[0].width() - 16.0))).clamp(0.0, 1.0);
            assert!(
                (values[0] - expected).abs() < 1e-6,
                "Drag delta {delta}: {values:?}, expected {expected}"
            );
            assert_eq!(
                values[1], 0.6,
                "Crossing another centre must keep the original layer identity"
            );
        }
        frame(vec![button(start + egui::vec2(-300.0, 0.0), false)]);
    }

    #[test]
    fn all_round_robin_modes_preserve_native_tokens_and_sample_order() {
        use digi_protocol::tonverk_instrument::{Instrument, InstrumentKind};
        let original = Instrument::parse(
            include_str!("../../../protocol/tests/fixtures/tonverk-os151-layered-roundtrip.eldrum"),
            InstrumentKind::Drum,
        )
        .unwrap();
        for (strategy, _, _) in ROUND_ROBIN_MODES {
            let mut instrument = original.clone();
            instrument.key_zones[0].velocity_layers[0].strategy = strategy.into();
            let encoded = instrument.encode(InstrumentKind::Drum).unwrap();
            let decoded = Instrument::parse(&encoded, InstrumentKind::Drum).unwrap();
            assert_eq!(decoded, instrument);
        }
        assert_eq!(strategy_label("FutureMode"), "FutureMode");
    }

    #[test]
    fn velocity_ranges_preserve_indices_and_include_ties() {
        let layers: Vec<_> = [112, 32, 32]
            .into_iter()
            .map(|v| VelocityLayer::new(f64::from(v) / 127.0))
            .collect();
        assert_eq!(
            velocity_ranges(&layers),
            vec![Some((72, 127)), Some((1, 72)), Some((1, 72))]
        );
        for velocity in 1..=127 {
            let covered: Vec<_> = velocity_ranges(&layers)
                .iter()
                .enumerate()
                .filter_map(|(i, range)| {
                    range
                        .filter(|(lo, hi)| (*lo..=*hi).contains(&velocity))
                        .map(|_| i)
                })
                .collect();
            assert_eq!(covered, nearest_layers(&layers, velocity));
        }
        assert_eq!(velocity_ranges(&[]), vec![]);
        assert_eq!(
            velocity_ranges(&[VelocityLayer::new(0.0)]),
            vec![Some((1, 127))]
        );
        // A fractional centre can be closer than its neighbours at no integer velocity.
        let dense: Vec<_> = [1.0, 1.2, 1.4, 2.0]
            .into_iter()
            .map(|v| VelocityLayer::new(v / 127.0))
            .collect();
        assert_eq!(
            velocity_ranges(&dense),
            vec![Some((1, 1)), None, None, Some((2, 127))]
        );
    }
}
