//! The shell owns both instruments and their history. Only selection, pending
//! imports, the waveform cache and playback belong to this panel.
use super::{
    diagnostics,
    display::{key_name, keyboard, Wave},
    export_instrument, import_instrument, inspect_source, MultiDraft, Source,
};
use crate::ui::{
    self,
    tonverk_kit::{strategy_label, velocity_ranges, ROUND_ROBIN_MODES},
};
use digi_protocol::tonverk_instrument::{SampleSlot, VelocityLayer};
use eframe::egui::{self, RichText, Ui};
use std::{
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{
        mpsc::{channel, Receiver, TryRecvError},
        Arc,
    },
    time::Duration,
};

type Work<T> = Receiver<Result<T, String>>;
fn background<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Work<T> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(job());
    });
    rx
}
fn poll<T>(ui: &Ui, job: &mut Option<Work<T>>) -> Option<Result<T, String>> {
    let result = match job.as_ref()?.try_recv() {
        Ok(value) => value,
        Err(TryRecvError::Empty) => {
            ui.ctx().request_repaint_after(Duration::from_millis(45));
            return None;
        }
        Err(TryRecvError::Disconnected) => Err("Background task stopped".into()),
    };
    *job = None;
    Some(result)
}

enum Done {
    Imported(MultiDraft, Vec<String>),
    Checked(Vec<String>),
    Exported(PathBuf),
}

#[derive(Default)]
pub struct MultiPanel {
    browsing: bool,
    browser: super::browse::Browser,
    selected: Option<u8>,
    key: Option<u8>,
    layer: usize,
    slot: usize,
    follow: bool,
    search: String,
    work: Option<Work<Done>>,
    candidate: Option<(MultiDraft, Vec<String>)>,
    message: Option<(bool, String)>,
    wave_job: Option<Work<Wave>>,
    wave: Option<Result<Wave, String>>,
    wave_path: Option<PathBuf>,
    player: Option<Child>,
    keyboard: ui::audition::KeyGesture,
}

impl Drop for MultiPanel {
    fn drop(&mut self) {
        self.stop();
    }
}

impl MultiPanel {
    pub(in crate::ui) fn busy(&self) -> bool {
        self.browsing || self.work.is_some() || self.candidate.is_some()
    }

    pub(in crate::ui) fn open_project_draft(&mut self, draft: &MultiDraft) {
        self.search.clear();
        self.message = None;
        self.wave_path = None;
        self.select(*draft.nearest(60).first().unwrap_or(&60));
    }

    pub fn stop(&mut self) {
        self.browser.stop();
        if let Some(mut child) = self.player.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    fn key_sample<'a>(&self, d: &'a MultiDraft, key: u8) -> Option<(&'a Path, f64)> {
        let zone = &d.instrument.key_zones[d.index(self.selected?)?];
        let layer = zone.velocity_layers.get(self.layer)?;
        let slot = layer.sample_slots.get(self.slot)?;
        let rate = 2f64.powf((f64::from(key) - zone.key_center) / 12.);
        Some((d.assets.get(&slot.sample)?.as_path(), rate))
    }

    fn audition(&mut self, path: &Path, rate: f64) -> Result<(), String> {
        self.stop();
        let path = path
            .canonicalize()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let _info = inspect_source(&path)?;
        #[cfg(target_os = "macos")]
        let child = Command::new("/usr/bin/afplay")
            .args(["-v", "0.5", "-r", &rate.to_string()])
            .arg(path)
            .spawn();
        #[cfg(not(target_os = "macos"))]
        let child = Command::new("ffplay")
            .args([
                "-nodisp",
                "-autoexit",
                "-loglevel",
                "error",
                "-volume",
                "50",
                "-af",
                &format!(
                    "asetrate={:.0},aresample=48000",
                    f64::from(_info.sample_rate) * rate
                ),
                "-i",
            ])
            .arg(path)
            .spawn();
        self.player = Some(child.map_err(|e| format!("Could not open the audio player: {e}"))?);
        Ok(())
    }
    fn select(&mut self, key: u8) {
        self.stop();
        self.selected = Some(key);
        self.key = Some(key);
        self.follow = true;
        self.layer = 0;
        self.slot = 0;
    }
    fn error(&mut self, s: impl Into<String>) {
        self.message = Some((true, s.into()));
    }
    fn stage(&mut self, draft: MultiDraft, issues: Vec<String>) {
        self.stop();
        self.message = None;
        self.candidate = Some((draft, issues));
    }
    fn import(&mut self, path: PathBuf) {
        let sfz = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("sfz"));
        let root = if sfz {
            let Some(root) = rfd::FileDialog::new()
                .set_title("Select the library folder containing the SFZ and its WAVs")
                .set_directory(path.parent().unwrap_or(Path::new(".")))
                .pick_folder()
            else {
                return;
            };
            Some(root)
        } else {
            None
        };
        self.message = None;
        self.work = Some(background(move || {
            let draft = if let Some(root) = root {
                let name = path.file_stem().unwrap_or_default().to_string_lossy();
                Source::open(&root, &path)?.draft(&name)?
            } else {
                import_instrument(&path)?
            };
            let issues = diagnostics(&draft);
            Ok(Done::Imported(draft, issues))
        }));
    }
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        current: Option<&Arc<MultiDraft>>,
    ) -> Option<Arc<MultiDraft>> {
        ui.spacing_mut().item_spacing = egui::vec2(8., 7.);
        ui.spacing_mut().button_padding = egui::vec2(9., 5.);
        ui.spacing_mut().interact_size.y = 27.;
        if let Some(child) = &mut self.player {
            match child.try_wait() {
                Ok(None) => ui.ctx().request_repaint_after(Duration::from_millis(80)),
                Ok(Some(status)) => {
                    self.player = None;
                    if !status.success() {
                        self.error("Could not play this WAV");
                    }
                }
                Err(e) => {
                    self.stop();
                    self.error(e.to_string());
                }
            }
        }
        if let Some(done) = poll(ui, &mut self.work) {
            match done {
                Err(e) => self.error(e),
                Ok(Done::Imported(d, issues)) => self.stage(d, issues),
                Ok(Done::Checked(issues)) => {
                    self.wave_path = None;
                    if issues.is_empty() {
                        self.message = Some((false, "All sample references are ready".into()));
                    } else {
                        self.error(issues.join("\n"));
                    }
                }
                Ok(Done::Exported(path)) => {
                    self.message = Some((
                        false,
                        format!(
                            "Exported to {}. Copy the .elmulti and WAVs together to Tonverk.",
                            path.display()
                        ),
                    ))
                }
            }
        }
        if let Some((candidate, issues)) = &self.candidate {
            let mut apply = false;
            let mut cancel = false;
            egui::Frame::new().fill(ui::PANEL_BG_RAISED).inner_margin(12.).show(ui,|ui|{
                ui.heading(&candidate.instrument.name);
                let zones=&candidate.instrument.key_zones;
                let count:usize=zones.iter().map(|z|z.velocity_layers.len()).sum();
                ui.label(format!("{} zones   ·   {count} layers   ·   {} samples",zones.len(),candidate.assets.len()));
                if !candidate.sources.is_empty(){ui.label("SFZ mapping · 44.1 kHz audio converts to 48 kHz on export.");}
                omissions(ui,candidate);
                if !issues.is_empty(){
                    ui.colored_label(ui::WARN_AMBER,format!("{} issues to resolve before export",issues.len()));
                    egui::ScrollArea::vertical().max_height(108.).show(ui,|ui|{for issue in issues{ui.label(issue);}});
                }
                if current.is_some(){ui.label("Replace the current Multi Player draft? Your drum kit stays open. You can undo this change.");}
                ui.horizontal_wrapped(|ui|{
                    apply=ui.button(if current.is_some(){"Replace draft"}else{"Open in editor"}).clicked();
                    cancel=ui.button("Cancel").clicked();
                });
            });
            if apply {
                let (candidate, _) = self.candidate.take().unwrap();
                self.search.clear();
                self.wave_path = None;
                self.select(*candidate.nearest(60).first().unwrap_or(&60));
                return Some(Arc::new(candidate));
            }
            if cancel {
                self.candidate = None;
            }
            return None;
        }
        if self.browsing {
            if ui.button("Back to instrument editor").clicked() {
                self.stop();
                self.browsing = false;
            } else {
                if let Some(request) = self.browser.ui(ui) {
                    self.stop();
                    self.browsing = false;
                    self.message = None;
                    self.work = Some(background(move || {
                        let draft =
                            Source::open(&request.root, &request.path)?.draft(&request.name)?;
                        let issues = diagnostics(&draft);
                        Ok(Done::Imported(draft, issues))
                    }));
                }
                return None;
            }
        }
        let mut draft = current.map(|d| (**d).clone());
        let mut create = false;
        let busy = self.work.is_some();
        ui.add_enabled_ui(!busy,|ui|{
            ui.horizontal_wrapped(|ui|{
                if ui.button("Melodic library…").on_hover_text("Browse and audition a local instrument catalog").clicked(){
                    self.stop();
                    self.browsing = true;
                }
                if ui.button("New").clicked(){
                    if current.is_some(){self.stage(MultiDraft::default(),vec![]);}else{create=true;}
                }
                if ui.button("Import…").on_hover_text("Open an .elmulti, SFZ or portable DRS draft").clicked(){
                    if let Some(path)=rfd::FileDialog::new().add_filter("Multi Player, SFZ or DRS draft",&["elmulti","sfz","json"]).pick_file(){self.import(path);}
                }
                if let Some(d)=current{
                    if ui.button("Check samples").clicked(){
                        let snapshot=d.clone();
                        self.work=Some(background(move||Ok(Done::Checked(diagnostics(&snapshot)))));
                    }
                    if ui.button("Export instrument…").clicked(){
                        if let Some(path)=rfd::FileDialog::new().set_title("Export to a new folder").set_file_name(&d.instrument.name).save_file(){
                            let snapshot=d.clone();
                            self.work=Some(background(move||{export_instrument(&snapshot,&path)?;Ok(Done::Exported(path))}));
                        }
                    }
                }
            });
            if let Some((error,text))=&self.message{
                let mut dismiss=false;
                ui.horizontal_top(|ui|{
                    dismiss=ui.small_button("×").clicked();
                    ui.add(egui::Label::new(RichText::new(text).color(if *error{ui::WARN_AMBER}else{ui::TRIG_GREEN})).wrap());
                });
                if dismiss{self.message=None;}
            }
            if let Some(draft)=draft.as_mut(){self.editor(ui,draft);}
            else{
                ui.add_space(14.);
                ui.heading("Build a Multi Player instrument");
                ui.label("Import an .elmulti, an SFZ preset or a .drs-multi.json draft. Choose New to map your own WAVs.");
                ui.weak("For SFZ, select the library folder that contains both the preset and its samples.");
            }
        });
        if create {
            self.select(60);
            self.search.clear();
            self.message = None;
            return Some(Arc::new(MultiDraft::default()));
        }
        if self.work.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Working on instrument files…");
            });
            ui.ctx().request_repaint_after(Duration::from_millis(40));
        }
        if !busy && self.work.is_none() && self.candidate.is_none() && ui.is_enabled() {
            let drop = ui.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .collect::<Vec<_>>()
            });
            if let Some(first) = drop.first() {
                if drop
                    .iter()
                    .all(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav")))
                {
                    if let Some(d) = &mut draft {
                        self.add_samples(d, drop);
                    } else {
                        self.error("Create a new instrument before adding WAVs.");
                    }
                } else if drop.len() == 1 {
                    self.import(first.clone());
                } else {
                    self.error("Drop a single instrument or one or more WAVs.");
                }
            }
        }
        let mut draft = draft?;
        if current.is_some_and(|c| **c != draft) {
            draft.prune();
            if self.message.as_ref().is_some_and(|(err, _)| !*err) {
                self.message = None;
            }
            return Some(Arc::new(draft));
        }
        None
    }

    fn editor(&mut self, ui: &mut Ui, d: &mut MultiDraft) {
        if self.selected.is_none_or(|r| d.index(r).is_none()) && !d.instrument.key_zones.is_empty()
        {
            self.select(d.nearest(self.selected.unwrap_or(60))[0]);
        }
        let n = d.instrument.key_zones.len();
        ui.horizontal_wrapped(|ui| {
            let width = (ui.available_width() - 180.).clamp(130., 420.);
            ui.add_sized(
                [width, 32.],
                egui::TextEdit::singleline(&mut d.instrument.name)
                    .font(egui::FontId::proportional(19.))
                    .hint_text("Instrument name"),
            );
            ui.colored_label(
                ui::CYAN_TEXT,
                format!("{n} zones   ·   {} samples", d.assets.len()),
            );
            if !d.omitted.is_empty() {
                ui.menu_button("SFZ details", |ui| {
                    ui.set_max_width(320.);
                    omissions(ui, d);
                });
            }
        });
        let root = self
            .selected
            .filter(|r| d.index(*r).is_some())
            .or(self.key)
            .unwrap_or(60);
        let pressed = keyboard(ui, d, root, &mut self.keyboard);
        if let Some(key) = pressed {
            if let Some(&p) = d.nearest(key).first() {
                if self.selected != Some(p) {
                    self.select(p);
                }
            }
            self.key = Some(key);
            self.search.clear();
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("MIDI key");
            let mut key = self.key.unwrap_or(root);
            if ui
                .add(egui::DragValue::new(&mut key).range(0..=127))
                .changed()
            {
                if let Some(&p) = d.nearest(key).first() {
                    self.select(p);
                }
                self.key = Some(key);
                self.search.clear();
            }
            if ui
                .add_enabled(d.index(key).is_none(), egui::Button::new("+ Add zone"))
                .on_hover_text("Pick an unused key on the keyboard to add a root")
                .clicked()
            {
                if let Err(e) = d.add_zone(key) {
                    self.error(e);
                } else {
                    self.search.clear();
                    self.select(key);
                }
            }
            if d.nearest(key).len() > 1 {
                ui.colored_label(ui::WARN_AMBER, "Equidistant roots");
            } else {
                ui.colored_label(
                    ui::TEXT_SECONDARY,
                    "Dots mark roots  ·  Gold shows coverage",
                );
            }
        });
        if d.instrument.key_zones.is_empty() {
            ui.label("Pick a root key and add a zone, or drop WAVs to start a layer.");
            return;
        }
        ui.separator();
        if ui.available_width() >= 685. {
            ui.horizontal_top(|ui| {
                let w = (ui.available_width() * 0.34).clamp(245., 332.);
                ui.allocate_ui_with_layout(
                    egui::vec2(w, 383.),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(w);
                        self.zones(ui, d, 337.);
                    },
                );
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    egui::Frame::new()
                        .inner_margin(12.)
                        .corner_radius(5.)
                        .fill(ui::PANEL_BG)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            self.inspector(ui, d);
                        });
                });
            });
        } else {
            self.zones(ui, d, 118.);
            ui.separator();
            self.inspector(ui, d);
        }
        // Changing the inspector's source stops the previous player. Start
        // after that change, without waiting for the waveform worker.
        if let Some(key) = pressed {
            if let Some((path, rate)) = self.key_sample(d, key) {
                if let Err(e) = self.audition(path, rate) {
                    self.error(e);
                }
            } else {
                self.stop();
            }
        }
    }

    fn zones(&mut self, ui: &mut Ui, d: &MultiDraft, height: f32) {
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .desired_width(ui.available_width())
                .hint_text("Find a note, MIDI number or sample"),
        );
        let query = self.search.trim().to_lowercase();
        let mut rows: Vec<_> = d
            .instrument
            .key_zones
            .iter()
            .map(|z| {
                let sample = z
                    .velocity_layers
                    .iter()
                    .flat_map(|l| &l.sample_slots)
                    .next();
                let label = sample.map_or("Unassigned", |s| {
                    d.assets
                        .get(&s.sample)
                        .and_then(|p| p.file_name()?.to_str())
                        .unwrap_or(&s.sample)
                });
                (z.pitch, label)
            })
            .filter(|(pitch, label)| {
                query.is_empty()
                    || label.to_lowercase().contains(&query)
                    || key_name(*pitch).to_lowercase().contains(&query)
            })
            .collect();
        rows.sort_by_key(|r| r.0);
        let mut area = egui::ScrollArea::vertical()
            .id_salt("multi-zones")
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink([false, false]);
        if self.follow {
            if let Some(index) = rows.iter().position(|r| Some(r.0) == self.selected) {
                area = area.vertical_scroll_offset(((index as f32) * 34. - height * 0.42).max(0.));
            }
            self.follow = false;
        }
        area.show(ui, |ui| {
            if rows.is_empty() {
                ui.weak("No matching zones");
            }
            for (pitch, label) in rows {
                let (rect, row) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 27.),
                    egui::Sense::click(),
                );
                if ui.is_rect_visible(rect) {
                    let p = ui.painter_at(rect.intersect(ui.clip_rect()));
                    let selected = self.selected == Some(pitch);
                    let fill = if selected {
                        ui::CYAN_FILL
                    } else if row.hovered() {
                        ui::PANEL_BG_RAISED
                    } else {
                        ui::INSET_BG
                    };
                    p.rect_filled(rect, 3., fill);
                    let pos = rect.left_center() + egui::vec2(9., 0.);
                    p.text(
                        pos,
                        egui::Align2::LEFT_CENTER,
                        key_name(pitch),
                        egui::FontId::monospace(12.),
                        if selected { ui::ACCENT } else { ui::CYAN_TEXT },
                    );
                    p.text(
                        pos + egui::vec2(88., 0.),
                        egui::Align2::LEFT_CENTER,
                        label,
                        egui::FontId::proportional(13.),
                        ui::TEXT_BRIGHT,
                    );
                }
                if row.on_hover_text(label).clicked() {
                    self.select(pitch);
                    self.follow = false;
                }
            }
        });
    }

    fn inspector(&mut self, ui: &mut Ui, d: &mut MultiDraft) {
        let Some(root) = self.selected else {
            return;
        };
        let Some(index) = d.index(root) else {
            return;
        };
        let mut remove = false;
        let mut pitch = root;
        let center = &mut d.instrument.key_zones[index].key_center;
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(key_name(root))
                    .size(18.)
                    .color(ui::ACCENT)
                    .strong(),
            );
            ui.label("Root");
            ui.add(egui::DragValue::new(&mut pitch).range(0..=127))
                .on_hover_text("Move the zone and shift its key centre by the same amount");
            ui.label("Key centre");
            let mut value = *center;
            if ui
                .add(
                    egui::DragValue::new(&mut value)
                        .range(0.0..=127.)
                        .speed(0.01)
                        .max_decimals(4),
                )
                .changed()
            {
                *center = value;
            }
            ui.menu_button("Zone", |ui| {
                if ui.button("Remove zone").clicked() {
                    remove = true;
                    ui.close();
                }
            });
        });
        if remove {
            d.instrument.key_zones.remove(index);
            self.stop();
            self.selected = None;
            return;
        }
        if pitch != root {
            match d.move_zone(root, pitch) {
                Ok(()) => {
                    self.select(pitch);
                    self.message = None;
                }
                Err(e) => self.error(e),
            }
            return;
        }
        let layers = &mut d.instrument.key_zones[index].velocity_layers;
        self.layer = self.layer.min(layers.len().saturating_sub(1));
        let ranges = velocity_ranges(layers);
        ui.horizontal_wrapped(|ui| {
            ui.strong("Velocity layers");
            for (i, range) in ranges.iter().enumerate() {
                let label = range.map_or_else(|| "Unused".into(), |(lo, hi)| format!("{lo}–{hi}"));
                if ui
                    .selectable_label(i == self.layer, label)
                    .on_hover_text(
                        "Estimated MIDI range by nearest centre. Ties appear in both layers.",
                    )
                    .clicked()
                {
                    self.layer = i;
                    self.slot = 0;
                }
            }
            if ui.small_button("+ Layer").clicked() {
                let next = [32, 96, 127, 1].into_iter().chain(1..=127).find(|v| {
                    layers
                        .iter()
                        .all(|l| (l.velocity * 127.).round() as i32 != *v)
                });
                if let Some(v) = next {
                    layers.push(VelocityLayer::new(f64::from(v) / 127.));
                    self.layer = layers.len() - 1;
                    self.slot = 0;
                } else {
                    self.error("All velocity centres are in use");
                }
            }
            if !layers.is_empty() && ui.small_button("− Layer").clicked() {
                layers.remove(self.layer);
                self.stop();
                self.layer = self.layer.saturating_sub(1);
                self.slot = 0;
            }
        });
        let Some(layer) = layers.get_mut(self.layer) else {
            ui.weak("Add a layer to assign samples.");
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.label("Centre");
            let mut velocity = layer.velocity * 127.;
            if ui
                .add(
                    egui::DragValue::new(&mut velocity)
                        .range(0.0..=127.)
                        .speed(0.1)
                        .max_decimals(3),
                )
                .changed()
            {
                layer.velocity = velocity / 127.;
            }
            let compact = ui.available_width() < 405.;
            ui.label(if compact { "RR" } else { "Round robin" })
                .on_hover_text("Round robin playback order");
            egui::ComboBox::from_id_salt("multi-strategy")
                .width(if compact { 138. } else { 164. })
                .truncate()
                .selected_text(strategy_label(&layer.strategy))
                .show_ui(ui, |ui| {
                    for (id, label, tip) in ROUND_ROBIN_MODES {
                        ui.selectable_value(&mut layer.strategy, id.into(), label)
                            .on_hover_text(tip);
                    }
                });
        });
        let slots = &mut layer.sample_slots;
        let mut add = false;
        let mut action = None;
        self.slot = self.slot.min(slots.len().saturating_sub(1));
        ui.horizontal_wrapped(|ui| {
            ui.strong("Samples");
            for (i, sample) in slots.iter().enumerate() {
                if ui
                    .selectable_label(i == self.slot, format!("{}", i + 1))
                    .on_hover_text(&sample.sample)
                    .clicked()
                {
                    self.slot = i;
                }
            }
            add = ui
                .button("+ WAV…")
                .on_hover_text("Add one or more variations, or drop WAVs on the editor")
                .clicked();
            if !slots.is_empty() {
                ui.menu_button("Sample", |ui| {
                    if ui
                        .add_enabled(self.slot > 0, egui::Button::new("Move earlier"))
                        .clicked()
                    {
                        action = Some(Edit::Earlier);
                        ui.close();
                    }
                    if ui
                        .add_enabled(self.slot + 1 < slots.len(), egui::Button::new("Move later"))
                        .clicked()
                    {
                        action = Some(Edit::Later);
                        ui.close();
                    }
                    if ui.button("Replace WAV…").clicked() {
                        action = Some(Edit::Replace);
                        ui.close();
                    }
                    if ui.button("Remove assignment").clicked() {
                        action = Some(Edit::Remove);
                        ui.close();
                    }
                });
            }
        });
        if add {
            if let Some(paths) = rfd::FileDialog::new()
                .add_filter("WAV", &["wav"])
                .pick_files()
            {
                self.add_samples(d, paths);
            }
            return;
        }
        if let Some(edit) = action {
            self.stop();
            let i = self.slot;
            match edit {
                Edit::Earlier => {
                    slots.swap(i, i - 1);
                    self.slot -= 1;
                }
                Edit::Later => {
                    slots.swap(i, i + 1);
                    self.slot += 1;
                }
                Edit::Remove => {
                    slots.remove(i);
                    self.slot = i.saturating_sub(1);
                }
                Edit::Replace => {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("WAV", &["wav"])
                        .pick_file()
                    {
                        if let Err(e) = inspect_source(&path) {
                            self.error(e);
                            return;
                        }
                        let key = d.add_asset(path);
                        d.sources.remove(&key);
                        d.instrument.key_zones[index].velocity_layers[self.layer].sample_slots[i]
                            .sample = key;
                        self.wave_path = None;
                    }
                }
            }
            return;
        }
        let Some(slot) = slots.get_mut(self.slot) else {
            ui.weak("Drop WAVs here or choose + WAV to add samples.");
            return;
        };
        let Some(path) = d.assets.get(&slot.sample) else {
            ui.colored_label(ui::WARN_AMBER, "Missing sample. Use Sample → Replace WAV.");
            return;
        };
        ui.separator();
        if let Some(region) = d.sources.get(&slot.sample) {
            ui.weak(format!(
                "SFZ root {}   ·   Original range {}–{}",
                region.root, region.low, region.high
            ));
        }
        self.sample(ui, path, slot);
    }
    fn add_samples(&mut self, d: &mut MultiDraft, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        for p in &paths {
            if let Err(e) = inspect_source(p) {
                self.error(format!("{}: {e}", p.display()));
                return;
            }
        }
        let root = self
            .selected
            .filter(|r| d.index(*r).is_some())
            .or(self.key)
            .unwrap_or(60);
        if d.index(root).is_none() {
            if let Err(e) = d.add_zone(root) {
                self.error(e);
                return;
            }
            self.select(root);
        }
        let index = d.index(root).unwrap();
        let keys: Vec<_> = paths
            .into_iter()
            .map(|path| SampleSlot::new(d.add_asset(path)))
            .collect();
        let layers = &mut d.instrument.key_zones[index].velocity_layers;
        if layers.is_empty() {
            layers.push(VelocityLayer::new(0.49411765));
        }
        self.layer = self.layer.min(layers.len() - 1);
        let slots = &mut layers[self.layer].sample_slots;
        self.slot = slots.len();
        slots.extend(keys);
        self.message = None;
    }
    fn sample(&mut self, ui: &mut Ui, path: &Path, slot: &mut SampleSlot) {
        if self.wave_path.as_deref() != Some(path) {
            self.stop();
            self.wave = None;
            self.wave_path = Some(path.to_owned());
            let path = path.to_owned();
            self.wave_job = Some(background(move || Wave::load(&path)));
        }
        if let Some(wave) = poll(ui, &mut self.wave_job) {
            self.wave = Some(wave);
        }
        ui.horizontal(|ui| {
            let ready = matches!(self.wave, Some(Ok(_)));
            if ui
                .add_enabled(
                    ready,
                    egui::Button::new(if self.player.is_some() {
                        "Stop"
                    } else {
                        "▶ Audition"
                    }),
                )
                .on_hover_text(
                    "Audition the original WAV once at half gain, before trim or loop settings",
                )
                .clicked()
            {
                if self.player.is_some() {
                    self.stop();
                } else if let Err(e) = self.audition(path, 1.) {
                    self.error(e);
                }
            }
            ui.add(
                egui::Label::new(
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .as_ref(),
                )
                .truncate(),
            )
            .on_hover_text(path.display().to_string());
        });
        match &self.wave {
            Some(Ok(wave)) => {
                wave.show(ui, slot);
                if wave.info.sample_rate == 48000 {
                    region_editor(ui, slot, wave.info.frames as i64);
                } else {
                    ui.weak("Converts to 48 kHz at export. Reopen the converted file to edit trims and loops.");
                }
            }
            Some(Err(e)) => {
                ui.colored_label(ui::WARN_AMBER, e);
                ui.weak("Use Sample → Replace WAV to repair this slot.");
            }
            None => {
                ui.spinner();
            }
        }
    }
}

enum Edit {
    Earlier,
    Later,
    Remove,
    Replace,
}

fn omissions(ui: &mut Ui, d: &MultiDraft) {
    if !d.omitted.is_empty() {
        ui.label("SFZ settings omitted from the Tonverk mapping");
        for (key, values) in &d.omitted {
            ui.weak(format!(
                "{key}   {}",
                values.iter().cloned().collect::<Vec<_>>().join(", ")
            ));
        }
    }
}

fn region_editor(ui: &mut Ui, slot: &mut SampleSlot, frames: i64) {
    fn point(ui: &mut Ui, slot: &mut SampleSlot, name: &str, label: &str, default: i64, max: i64) {
        let mut value = slot
            .extra
            .get(name)
            .and_then(|v| v.as_integer())
            .unwrap_or(default);
        ui.label(label);
        if ui
            .add(egui::DragValue::new(&mut value).speed(10.).range(0..=max))
            .changed()
        {
            slot.extra.insert(name.into(), value.into());
        }
    }
    egui::CollapsingHeader::new("Trim and loop · frames").show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            point(ui, slot, "trim-start", "Start", 0, frames);
            point(ui, slot, "trim-end", "End", frames, frames);
            if ui.small_button("Reset trim").clicked() {
                slot.extra.remove("trim-start");
                slot.extra.remove("trim-end");
            }
        });
        let mut enabled = slot
            .extra
            .get("loop-mode")
            .is_some_and(|mode| mode.as_str() != Some("Off"));
        if ui.checkbox(&mut enabled, "Loop").changed() {
            if enabled {
                slot.extra.insert("loop-mode".into(), "Forward".into());
                for (key, trim, default) in [
                    ("loop-start", "trim-start", 0),
                    ("loop-end", "trim-end", frames - 1),
                ] {
                    let v = slot
                        .extra
                        .get(trim)
                        .and_then(|v| v.as_integer())
                        .unwrap_or(default);
                    slot.extra.insert(key.into(), v.into());
                }
            } else {
                for key in [
                    "loop-mode",
                    "loop-start",
                    "loop-end",
                    "loop-crossfade",
                    "keep-looping-on-release",
                ] {
                    slot.extra.remove(key);
                }
            }
        }
        if enabled {
            ui.horizontal_wrapped(|ui| {
                point(ui, slot, "loop-start", "Loop start", 0, frames);
                point(ui, slot, "loop-end", "End", frames - 1, frames);
                point(ui, slot, "loop-crossfade", "Crossfade", 0, frames);
            });
            let mut release = slot
                .extra
                .get("keep-looping-on-release")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if ui
                .checkbox(&mut release, "Continue loop during release")
                .changed()
            {
                slot.extra
                    .insert("keep-looping-on-release".into(), release.into());
            }
        }
    });
}

#[cfg(test)]
mod audition_tests {
    use super::*;

    #[test]
    fn audition_uses_selected_layer_slot_and_key_centre() {
        let mut d = MultiDraft::default();
        d.add_zone(60).unwrap();
        let id = d.add_asset("chosen.wav".into());
        let zone = &mut d.instrument.key_zones[0];
        zone.key_center = 59.5;
        let mut layer = VelocityLayer::new(0.8);
        layer.sample_slots.push(SampleSlot::new("other".into()));
        layer.sample_slots.push(SampleSlot::new(id));
        zone.velocity_layers.push(layer);
        let mut panel = MultiPanel::default();
        panel.select(60);
        panel.layer = 1;
        panel.slot = 1;
        let (path, rate) = panel.key_sample(&d, 72).unwrap();
        assert_eq!(path, Path::new("chosen.wav"));
        assert!((rate - 2f64.powf(12.5 / 12.)).abs() < 1e-8);
    }
}
