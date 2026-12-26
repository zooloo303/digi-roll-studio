//! Offline import only. The worker builds an immutable preview and has no
//! reference to the session. The UI rechecks explicit destinations on Apply.
use digi_core::{
    device::TONVERK,
    tonverk_import::{free_slots, Coverage, PatternPreview, Preview},
    DeviceId, PatternRef, Session, TonverkMachine,
};
use digi_protocol::tonverk_project::{Snapshot, MAX_SNAPSHOT_BYTES};
use eframe::egui::{self, Ui};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, Receiver},
        Arc,
    },
};

mod reader;
pub use reader::initialize_reader;

/// JSON imports never start a process. Native saves are opened only on a
/// verified private copy, including when imported from Kit Builder.
pub fn read_snapshot(path: &Path) -> Result<Snapshot, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    let text = if meta.is_file() {
        let mut text = String::new();
        File::open(path)
            .map_err(|e| e.to_string())?
            .take(MAX_SNAPSHOT_BYTES as u64 + 1)
            .read_to_string(&mut text)
            .map_err(|e| e.to_string())?;
        text
    } else if meta.is_dir() {
        reader::read_folder(path)?
    } else {
        return Err("Choose a regular snapshot file or a local copied project folder.".into());
    };
    Snapshot::from_json(&text)
}

fn first_tonverk(session: &Session) -> Option<DeviceId> {
    session
        .devices
        .iter()
        .find(|d| d.model == &TONVERK)
        .map(|d| d.id)
}

struct Review {
    preview: Preview,
    source: String,
    target: Option<DeviceId>,
    slots: BTreeMap<u32, PatternRef>,
    error: Option<String>,
}

fn coverage(c: Coverage) -> String {
    let mut summary = format!(
        "{} events · {} main notes · {} child notes · {} lock trigs · {} source only · {} outside loop",
        c.total(), c.pitched, c.children, c.locks, c.retained_only, c.outside_loop
    );
    if c.fills + c.conditions > 0 {
        summary.push_str(&format!(" · {} FILL · {} COND", c.fills, c.conditions));
    }
    summary
}

fn label(id: u32) -> String {
    if id < 128 {
        PatternRef::from_slot(id as usize).label()
    } else {
        format!("Pattern {id}")
    }
}

fn details(ui: &mut Ui, row: &PatternPreview) {
    let reference = |id: Option<u32>| id.map_or_else(|| "—".to_owned(), |n| n.to_string());
    ui.label(coverage(row.coverage));
    egui::Grid::new(("tonverk-tracks", row.id))
        .striped(true)
        .show(ui, |ui| {
            for title in [
                "Track", "Seq", "Steps", "Rate", "Machine", "Kit", "Map", "Notes", "Locks",
            ] {
                ui.strong(title);
            }
            ui.end_row();
            for (i, track) in row.pattern.tracks().iter().enumerate() {
                let Some(tv) = &track.tonverk else {
                    continue;
                };
                let (name, map) = match tv.machine {
                    TonverkMachine::Subtracks { mapping, .. } => ("Subtracks", mapping),
                    TonverkMachine::MultiPlayer { mapping } => ("Multi Player", mapping),
                    TonverkMachine::SinglePlayer => ("Single Player", None),
                    TonverkMachine::Unknown { .. } => ("Unknown · muted", None),
                };
                for cell in [
                    format!("T{}", i + 1),
                    reference(tv.source.as_ref().map(|s| s.sequence_id)),
                    track.length_steps.to_string(),
                    format!("{}×", track.scale.multiplier()),
                    name.into(),
                    reference(tv.kit_id),
                    reference(map),
                    track.note_count().to_string(),
                    tv.lock_trigs.len().to_string(),
                ] {
                    ui.label(cell);
                }
                ui.end_row();
            }
        });
    for message in &row.diagnostics {
        ui.small(message);
    }
}

impl Review {
    fn assign(&mut self, session: &Session, target: DeviceId) {
        self.target = Some(target);
        self.slots.clear();
        self.error = None;
        let Some(device) = session.device(target) else {
            return;
        };
        let mut free = free_slots(device);
        // Reserve exact matches first. An occupied A01 must not push A02
        // and every subsequent pattern one slot away from the saved layout.
        let mut displaced = Vec::new();
        for row in self.preview.patterns().values().filter(|r| r.eligible) {
            if let Some(index) = free.iter().position(|s| s.slot() == row.id as usize) {
                self.slots.insert(row.id, free.remove(index));
            } else {
                displaced.push(row.id);
            }
        }
        self.slots.extend(displaced.into_iter().zip(free));
    }

    fn saved_pattern_notice(&self, session: &Session) -> Option<String> {
        let source = self.preview.saved_pattern_id()?;
        let current = session.slot_in_scene(session.current_scene, self.target?)?;
        let name = label(source);
        Some(match self.slots.get(&source) {
            Some(dest) if *dest == current => format!(
                "Tonverk saved on {name} → current scene slot {}.",
                dest.label()
            ),
            Some(dest) => format!(
                "Tonverk saved on {name} → DRS {}. The current scene stays on {}.",
                dest.label(),
                current.label()
            ),
            None => format!("Tonverk saved on {name}. This pattern is skipped."),
        })
    }

    fn patterns_ui(&mut self, ui: &mut Ui, session: &Session) {
        let device = self.target.and_then(|id| session.device(id));
        let available = device.map(free_slots).unwrap_or_default();
        if device.is_some() && available.is_empty() {
            ui.colored_label(super::WARN_AMBER_BODY, "No untouched slots on this device.");
        }
        for row in self.preview.patterns().values() {
            ui.push_id(row.id, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let mut slot = self.slots.get(&row.id).copied();
                    ui.strong(label(row.id));
                    ui.label(&row.pattern.name);
                    ui.add_enabled_ui(row.eligible, |ui| {
                        let text =
                            slot.map_or_else(|| "Skip".into(), |s| format!("→ {}", s.label()));
                        egui::ComboBox::from_id_salt("destination")
                            .selected_text(text)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut slot, None, "Skip");
                                for &dest in &available {
                                    ui.selectable_value(&mut slot, Some(dest), dest.label());
                                }
                            });
                    });
                    if let Some(s) = slot {
                        self.slots.insert(row.id, s);
                    } else {
                        self.slots.remove(&row.id);
                    }
                });
                let summary = format!(
                    "Tracks and diagnostics · {} events · {} source only · {} notices",
                    row.coverage.total(),
                    row.coverage.retained_only,
                    row.diagnostics.len()
                );
                ui.collapsing(summary, |ui| details(ui, row));
                ui.separator();
            });
        }
        for message in &self.preview.diagnostics {
            ui.small(message);
        }
    }

    fn ready(&self, session: &Session, idle: bool) -> Result<DeviceId, String> {
        let id = self
            .target
            .ok_or("Add a Tonverk in Setup or choose a destination above.")?;
        self.preview.validate(session, id, &self.slots)?;
        if !idle {
            return Err(
                "Stop playback and finish the current edit or transfer before importing.".into(),
            );
        }
        Ok(id)
    }

    fn dialog(&mut self, ui: &mut Ui, session: &mut Session, idle: bool) -> (bool, bool) {
        let mut cancel = false;
        let mut applied = false;
        let modal = egui::Modal::new(egui::Id::new("tonverk-import-preview"));
        let response = modal.show(ui.ctx(), |ui| {
            let screen = ui.ctx().content_rect();
            ui.set_width(680.0_f32.min(screen.width() * 0.88));
            ui.heading("Import Tonverk Project");
            ui.label(&self.source);
            ui.strong(format!(
                "ProjectV19 · {} records · {} mappings · {} sample references",
                self.preview.record_count(), self.preview.mappings, self.preview.samples
            ));
            let c = self.preview.coverage;
            ui.label(coverage(c));
            if c.velocity_placeholders + c.duration_placeholders > 0 {
                ui.colored_label(super::WARN_AMBER_BODY, format!(
                    "Unverified values use placeholders for {} velocities and {} durations. Raw values are saved.",
                    c.velocity_placeholders, c.duration_placeholders
                ));
            }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label("Destination");
                for d in session.devices.iter().filter(|d| d.model == &TONVERK) {
                    let name = format!("{} (#{})", d.name, d.id.0);
                    if ui.selectable_label(self.target == Some(d.id), name).clicked() {
                        self.assign(session, d.id);
                    }
                }
            });
            egui::ScrollArea::vertical()
                .max_height((screen.height() - 380.0).clamp(95.0, 480.0))
                .show(ui, |ui| self.patterns_ui(ui, session));
            if let Some(notice) = self.saved_pattern_notice(session) {
                ui.strong(notice);
            }
            ui.label("Only untouched slots are offered. Scenes, routing and tempo stay unchanged. Use the scene slot picker to view a pattern.");
            ui.small("Format 3 saves all source records including skipped patterns and paths. Audio files are not loaded or checked. DRS sends child trigger notes on the parent channel. Prepare a matching kit and avoid playing the same hardware pattern. Native automation and sound recall are unavailable.");
            let ready = self.ready(session, idle);
            if let Some(message) = ready.as_ref().err().or(self.error.as_ref()) {
                ui.colored_label(super::WARN_AMBER_BODY, message);
            }
            ui.horizontal(|ui| {
                cancel = ui.button("Cancel").clicked();
                let button = egui::Button::new(format!("Import selected ({})", self.slots.len()));
                if ui.add_enabled(ready.is_ok(), button).clicked() {
                    if let Ok(id) = ready {
                        match self.preview.apply(session, id, &self.slots) {
                            Ok(()) => applied = true,
                            Err(e) => self.error = Some(e),
                        }
                    }
                }
            });
        });
        (applied, cancel || response.should_close())
    }
}

#[derive(Default)]
pub(super) struct ImportPanel {
    worker: Option<Receiver<Result<Review, String>>>,
    review: Option<Review>,
    message: Option<String>,
    failure: Option<String>,
}

impl ImportPanel {
    pub(super) fn start(
        &mut self,
        target: Option<DeviceId>,
        source: String,
        load: impl FnOnce() -> Result<(String, Arc<Snapshot>), String> + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        self.worker = Some(rx);
        self.message = None;
        std::thread::spawn(move || {
            let result = load()
                .and_then(|(name, snapshot)| Preview::new(&name, snapshot))
                .map(|preview| Review {
                    preview,
                    source,
                    target,
                    slots: BTreeMap::new(),
                    error: None,
                });
            let _ = tx.send(result);
        });
    }

    fn open(&mut self, session: &Session, path: PathBuf) {
        let mut name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if name == "records.json" {
            if let Some(dir) = path.parent().and_then(Path::file_name) {
                name = dir.to_string_lossy().into_owned();
            }
        }
        let age = fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .map_or_else(
                || "age unknown".into(),
                |age| format!("copy modified {} min ago", age.as_secs() / 60),
            );
        self.start(
            first_tonverk(session),
            format!("{} · {age}", path.display()),
            move || read_snapshot(&path).map(|s| (name, Arc::new(s))),
        );
    }

    pub(super) fn launcher(&mut self, ui: &mut Ui, session: &Session) {
        ui.add_space(8.0);
        if self.worker.is_some() {
            ui.label("Checking Tonverk project…");
            return;
        }
        ui.menu_button("Import Tonverk Project…", |ui| {
            if ui.button("Copied project folder…").clicked() {
                ui.close();
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Local copy of a saved Tonverk project")
                    .pick_folder()
                {
                    self.open(session, path);
                }
            }
            if ui.button("Extracted records.json…").clicked() {
                ui.close();
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Tonverk records")
                    .add_filter("JSON", &["json"])
                    .pick_file()
                {
                    self.open(session, path);
                }
            }
            for (id, snapshot) in session.tonverk_sources.iter() {
                let name = session
                    .devices
                    .iter()
                    .flat_map(|d| &d.patterns)
                    .filter_map(|p| p.tonverk_origin.as_ref())
                    .find(|o| o.snapshot_id == *id)
                    .map_or("Tonverk", |o| o.project.as_str())
                    .to_owned();
                let title = format!("Embedded · {name} · {}", &id[..8]);
                if ui.button(&title).clicked() {
                    ui.close();
                    let snapshot = snapshot.clone();
                    self.start(first_tonverk(session), title, move || Ok((name, snapshot)));
                }
            }
        });
        if !session.devices.iter().any(|d| d.model == &TONVERK) {
            ui.small("Add a Tonverk in Setup to apply patterns. No connection is required.");
        }
        if let Some(message) = &self.message {
            ui.label(message);
        }
    }

    pub(super) fn dialog(&mut self, ui: &mut Ui, session: &mut Session, idle: bool) -> bool {
        if let Some(worker) = &self.worker {
            match worker.try_recv() {
                Ok(Ok(mut review)) => {
                    if let Some(id) = review.target {
                        review.assign(session, id);
                    }
                    self.review = Some(review);
                }
                Ok(Err(e)) => self.failure = Some(e),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.failure = Some("Tonverk reader stopped.".into())
                }
                Err(mpsc::TryRecvError::Empty) => {
                    egui::Modal::new("tonverk-reading".into()).show(ui.ctx(), |ui| {
                        ui.label("Checking saved project. Keep the source connected…");
                    });
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(75));
                    return false;
                }
            }
            self.worker = None;
        }
        if let Some(message) = &self.failure {
            let response = egui::Modal::new("tonverk-read-error".into()).show(ui.ctx(), |ui| {
                ui.set_width(420.);
                ui.heading("Could not read Tonverk project");
                ui.label(message);
                ui.button("Close").clicked()
            });
            if response.inner || response.should_close() {
                self.failure = None;
            }
        }
        let Some(review) = &mut self.review else {
            return false;
        };
        let (applied, cancel) = review.dialog(ui, session, idle);
        if applied {
            let slots = review
                .slots
                .values()
                .map(PatternRef::label)
                .collect::<Vec<_>>()
                .join(", ");
            let mut message = format!(
                "Imported Tonverk patterns into {slots}. Undo restores the previous slots."
            );
            if let Some(notice) = review.saved_pattern_notice(session) {
                message.push(' ');
                message.push_str(&notice);
            }
            super::console::post(ui.ctx(), &message);
            self.message = Some(message);
        }
        if applied || cancel {
            self.review = None;
        }
        applied
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use digi_core::{Content, Device, History};

    #[test]
    fn saved_pattern_follows_the_destination_without_switching_scenes() {
        use digi_protocol::tonverk_project::RawRecord;
        let mut records: Vec<RawRecord> = serde_json::from_str(include_str!(
            "../../../protocol/tests/fixtures/tonverk-os151-controlled/11-pattern-a03.json"
        ))
        .unwrap();
        assert_eq!(
            Snapshot::from_records(records.clone())
                .unwrap()
                .saved_pattern_id(),
            None
        );
        for (suffix, value_hex) in [
            ("tag", "4d6173746572547261636b5632"),
            ("data/pattern_id", "0100"),
        ] {
            records.push(RawRecord {
                key: format!("/project/data/master_track/{suffix}"),
                value_hex: value_hex.into(),
            });
        }
        let mut session = Session::default();
        let id = session.add_device(Device::new("Offline", &TONVERK, 4));
        let mut review = Review {
            preview: Preview::new("Copy", Arc::new(Snapshot::from_records(records).unwrap()))
                .unwrap(),
            source: "Copy".into(),
            target: None,
            slots: BTreeMap::new(),
            error: None,
        };
        review.assign(&session, id);
        assert_eq!(
            review.saved_pattern_notice(&session).unwrap(),
            "Tonverk saved on A02 → DRS A02. The current scene stays on A01."
        );
        review.slots.insert(1, PatternRef::from_slot(3));
        assert!(review
            .saved_pattern_notice(&session)
            .unwrap()
            .contains("A02 → DRS A04"));
        review.slots.remove(&1);
        assert!(review
            .saved_pattern_notice(&session)
            .unwrap()
            .contains("skipped"));
    }

    #[test]
    fn preview_requires_idle_and_apply_is_one_edit() {
        let mut session = Session::default();
        let id = session.add_device(Device::new("Offline", &TONVERK, 4));
        // An occupied A01 must never be replaced by the automatic plan.
        session.device_mut(id).unwrap().pattern_mut(0).unwrap().name = "Keep".into();
        let before = session.clone();
        let snapshot = Snapshot::from_json(include_str!(
            "../../../protocol/tests/fixtures/tonverk-os151-controlled/11-pattern-a03.json"
        ))
        .unwrap();
        let mut review = Review {
            preview: Preview::new("Copy", Arc::new(snapshot)).unwrap(),
            source: "Copy".into(),
            target: None,
            slots: BTreeMap::new(),
            error: None,
        };
        assert!(review.ready(&session, true).is_err());
        review.assign(&session, id);
        assert!(review.ready(&session, false).is_err());
        assert_eq!(review.slots.len(), 3);
        assert!(review.slots.values().all(|s| s.slot() != 0));
        assert_eq!(review.slots[&0].slot(), 3);
        assert_eq!(review.slots[&1].slot(), 1);
        assert_eq!(review.slots[&2].slot(), 2);
        let ctx = egui::Context::default();
        let mut panel = ImportPanel {
            review: Some(review),
            ..Default::default()
        };
        let mut history = History::default();
        let mut frame = |events, session: &mut Session| {
            let mut changed = false;
            let prior = Content::of(session);
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1024., 768.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| changed |= panel.dialog(ui, session, true),
            );
            output.textures_delta.clear();
            if changed {
                history.begin(prior);
                assert!(history.commit(session));
            }
            output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "Import selected (3)" => {
                    Some(text.pos + text.galley.size() / 2.0)
                }
                _ => None,
            })
        };
        frame(vec![], &mut session);
        let pos = frame(vec![], &mut session).unwrap();
        assert_eq!(session, before);
        for pressed in [true, false] {
            frame(
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                &mut session,
            );
        }
        assert_eq!(session.devices[0].pattern(0).unwrap().name, "Keep");
        assert_eq!(session.tonverk_sources.len(), 1);
        assert_eq!(history.depth(), (1, 0));
        assert!(history.undo(&mut session));
        assert_eq!(session, before);
    }
}
