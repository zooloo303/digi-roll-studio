use super::{Card, Export};
use crate::ui::{self as theme, tonverk_project::ImportPanel};
use digi_core::{device::TONVERK, DeviceId, Session};
use eframe::egui::{self, Ui};
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

const EJECT: &str = "Safely eject the disk on your computer, then press NO on Tonverk.";
const WAIT: &str =
    "Connect USB, then press YES twice in SETTINGS > USB DISK MODE. Playback will stop.";

#[derive(Clone)]
enum Action {
    Import(DeviceId),
    Instrument(Export),
}

#[derive(Default)]
struct Scan {
    cards: Vec<Card>,
    projects: Option<(Card, Result<Vec<String>, String>)>,
}

#[derive(Default)]
pub(in crate::ui) struct DiskPanel {
    cards: Vec<Card>,
    selected: Option<Card>,
    projects: Option<Result<Vec<String>, String>>,
    scan: Option<Receiver<Scan>>,
    next: Option<Instant>,
    action: Option<Action>,
    folder: String,
    writing: Option<Receiver<Result<std::path::PathBuf, String>>>,
    result: Option<Result<String, String>>,
}

impl DiskPanel {
    pub(in crate::ui) fn writing(&self) -> bool {
        self.writing.is_some()
    }

    fn update(&mut self, scan: Scan) {
        // Don't switch an open confirmation to another disk if one disappears.
        if self
            .selected
            .as_ref()
            .is_some_and(|c| !scan.cards.contains(c))
        {
            self.selected = None;
            // An empty scan between two disks must also invalidate an
            // export. Otherwise the next disk inherits its confirmation.
            if matches!(self.action, Some(Action::Instrument(_)))
                || (self.action.is_some() && !scan.cards.is_empty())
            {
                self.action = None;
                self.result = Some(Err(
                    "The selected disk changed. Start the transfer again.".into()
                ));
            }
        }
        self.cards = scan.cards;
        if self.cards.len() == 1 {
            self.selected = Some(self.cards[0].clone());
        }
        self.projects = scan
            .projects
            .and_then(|(card, list)| (Some(card) == self.selected).then_some(list));
    }

    // Only for Tonverk sessions or while waiting for the user. A slow
    // filesystem must never stall painting or queue additional probes.
    pub(in crate::ui) fn refresh(&mut self, ctx: &egui::Context) {
        if self.writing() {
            return;
        }
        if let Some(rx) = &self.scan {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(100));
                    return;
                }
                result => {
                    self.scan = None;
                    self.update(result.unwrap_or_default());
                }
            }
        }
        let now = Instant::now();
        if let Some(next) = self.next.filter(|&t| t > now) {
            ctx.request_repaint_after(next - now);
            return;
        }
        self.next = Some(now + Duration::from_secs(if self.action.is_some() { 1 } else { 3 }));
        let importing = matches!(self.action, Some(Action::Import(_)));
        let selected = self.selected.clone();
        let (tx, rx) = mpsc::channel();
        self.scan = Some(rx);
        std::thread::spawn(move || {
            let cards = Card::discover();
            let projects = if importing {
                let card = match cards.as_slice() {
                    [only] => Some(only),
                    _ => cards.iter().find(|&c| Some(c) == selected.as_ref()),
                };
                card.map(|c| (c.clone(), c.projects()))
            } else {
                None
            };
            let _ = tx.send(Scan { cards, projects });
        });
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    fn status(ui: &mut Ui, online: bool, name: &str) {
        ui.label(
            egui::RichText::new(name)
                .size(11.)
                .color(theme::TEXT_SECONDARY),
        );
        let color = if online {
            theme::TRIG_GREEN
        } else {
            theme::TEXT_DIM
        };
        let (rect, response) = ui.allocate_exact_size(egui::vec2(8., 10.), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 3., color);
        response.on_hover_text(if online {
            "Tonverk disk detected"
        } else {
            "USB Disk Mode required"
        });
    }

    pub(in crate::ui) fn inputs(&mut self, ui: &mut Ui, session: &Session, busy: bool) {
        for device in session.devices.iter().filter(|d| d.model == &TONVERK) {
            ui.push_id(device.id, |ui| {
                ui.horizontal_wrapped(|ui| {
                    Self::status(ui, !self.cards.is_empty(), &device.name);
                    if ui
                        .add_enabled_ui(!busy, |ui| {
                            theme::colored_button(
                                ui,
                                "Import project…",
                                theme::CYAN_FILL,
                                theme::CYAN_TEXT,
                                theme::CYAN,
                                theme::CYAN,
                                theme::CYAN_INK,
                            )
                        })
                        .inner
                        .on_hover_text("Preview saved patterns via USB Disk Mode.")
                        .on_disabled_hover_text(
                            "Stop playback and finish the current transfer first.",
                        )
                        .clicked()
                    {
                        self.action = Some(Action::Import(device.id));
                        self.projects = None;
                        self.next = None;
                    }
                });
            });
        }
    }

    // Intentionally inert, even when the offline writer accepts the edits.
    pub(in crate::ui) fn output(&self, ui: &mut Ui, session: &Session) {
        for device in session.devices.iter().filter(|d| d.model == &TONVERK) {
            ui.horizontal_wrapped(|ui| {
                Self::status(ui, !self.cards.is_empty(), &device.name);
                ui.add_enabled(false, egui::Button::new("Export project…"))
                    .on_disabled_hover_text("Project export is still in offline testing.");
            });
        }
    }

    pub(in crate::ui) fn instrument(&mut self, draft: Export) {
        self.folder = draft.name().trim().into();
        self.action = Some(Action::Instrument(draft));
        self.next = None;
    }

    fn import_ui(&self, ui: &mut Ui, import: &mut ImportPanel, card: Card, id: DeviceId) -> bool {
        ui.label("Choose a saved project to preview its patterns. Unsaved edits on Tonverk are unavailable.");
        match &self.projects {
            None => {
                ui.spinner();
            }
            Some(Err(e)) => {
                ui.colored_label(theme::WARN_AMBER, e);
            }
            Some(Ok(names)) if names.is_empty() => {
                ui.label("No saved projects found in User/Projects.");
            }
            Some(Ok(names)) => {
                let clicked = egui::ScrollArea::vertical()
                    .max_height(260.)
                    .show(ui, |ui| {
                        names.iter().find(|name| ui.button(name.as_str()).clicked())
                    })
                    .inner;
                if let Some(name) = clicked {
                    let title = format!("{} · {name} · {EJECT}", card.root.display());
                    let project = name.clone();
                    import.start(Some(id), title, move || {
                        card.snapshot(&project)
                            .map(|s| (project, std::sync::Arc::new(s)))
                    });
                    return true;
                }
            }
        }
        false
    }

    fn export_ui(&mut self, ui: &mut Ui, card: &Card, draft: Export) {
        ui.strong(draft.name());
        ui.horizontal(|ui| {
            ui.label("New folder");
            ui.text_edit_singleline(&mut self.folder);
        });
        match draft.destination(card, &self.folder) {
            Err(e) => {
                ui.colored_label(theme::WARN_AMBER, e);
            }
            Ok(dest) => {
                ui.label(dest.display().to_string());
                if ui.button("Export to new folder").clicked() {
                    let (tx, rx) = mpsc::channel();
                    self.writing = Some(rx);
                    let card = card.clone();
                    let folder = self.folder.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(draft.send(&card, &folder));
                    });
                    ui.ctx().request_repaint();
                }
            }
        }
    }

    pub(in crate::ui) fn dialog(&mut self, ui: &mut Ui, import: &mut ImportPanel, idle: bool) {
        if let Some(rx) = &self.writing {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {
                    egui::Modal::new("tonverk-writing".into()).show(ui.ctx(), |ui| {
                        ui.label("Exporting and verifying files. Keep Tonverk connected…");
                    });
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                    return;
                }
                result => {
                    self.writing = None;
                    let result = result
                        .unwrap_or_else(|_| Err("Tonverk export worker stopped.".into()))
                        .map(|path| format!("Export verified · {}", path.display()));
                    theme::console::post(
                        ui.ctx(),
                        match &result {
                            Ok(s) | Err(s) => s,
                        },
                    );
                    self.result = Some(result);
                }
            }
        }
        if let Some(result) = &self.result {
            let response = egui::Modal::new("tonverk-result".into()).show(ui.ctx(), |ui| {
                ui.set_width(420.);
                match result {
                    Ok(line) => {
                        ui.strong(line);
                    }
                    Err(e) => {
                        ui.colored_label(theme::WARN_AMBER, format!("Transfer stopped. {e}"));
                    }
                }
                ui.label(EJECT);
                ui.button("Close").clicked()
            });
            if response.inner || response.should_close() {
                self.result = None;
            }
            return;
        }
        if self.action.is_some() {
            self.refresh(ui.ctx());
        }
        let Some(action) = self.action.clone() else {
            return;
        };
        let mut close = false;
        let response = egui::Modal::new("tonverk-disk".into()).show(ui.ctx(), |ui| {
            ui.set_width(440.0_f32.min(ui.ctx().content_rect().width() * 0.86));
            ui.heading(match action {
                Action::Import(_) => "Import Tonverk project",
                Action::Instrument(_) => "Send to Tonverk",
            });
            if self.cards.is_empty() {
                if matches!(action, Action::Import(_)) {
                    ui.label("Save the project on Tonverk first.");
                }
                ui.label(WAIT);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.strong("Waiting for the Tonverk disk…");
                });
                ui.small("Allow removable disk access if prompted. A mounted Tonverk SD card also works.");
            } else {
                if self.cards.len() > 1 {
                    ui.label("Choose the Tonverk disk for this transfer.");
                    for card in &self.cards {
                        if ui.selectable_value(&mut self.selected, Some(card.clone()), card.root.display().to_string()).changed() {
                            self.projects = None;
                            self.next = None;
                        }
                    }
                }
                if let Some(card) = self.selected.clone() {
                    ui.colored_label(theme::TRIG_GREEN, format!("Disk · {}",card.root.display()));
                    if !idle {
                        ui.label("Stop playback and finish the current edit or transfer first.");
                    } else {
                        match action {
                            Action::Import(id) => close = self.import_ui(ui, import, card, id),
                            Action::Instrument(draft) => self.export_ui(ui, &card, draft),
                        }
                    }
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                close |= ui.button("Cancel").clicked();
                if ui.button("Refresh").clicked() { self.next = None; }
            });
        });
        if close || response.should_close() || self.writing() {
            self.action = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tonverk_disk::tests::disk;
    use digi_core::{
        tonverk_export::{ProjectPlan, VelocityTrial},
        PatternRef,
    };
    use digi_protocol::tonverk_project::Snapshot;

    #[test]
    fn rows_prompt_without_midi_and_follow_mount_and_eject() {
        let source = Snapshot::from_json(include_str!(
            "../../../../protocol/tests/fixtures/tonverk-os151-p2/32-baseline.json"
        ))
        .unwrap();
        let mut session = VelocityTrial::import(source.into()).unwrap().edited(64);
        session.tonverk_multi = Some(Default::default());
        let id = session.devices[0].id;
        ProjectPlan::new(&session, id, &[PatternRef::from_slot(0)]).unwrap();
        let temp = tempfile::tempdir().unwrap();
        let card = disk(temp.path());
        for input in [true, false] {
            let ctx = egui::Context::default();
            theme::install_style(&ctx);
            let mut import = ImportPanel::default();
            let mut panel = DiskPanel::default();
            let mut frame = |events, panel: &mut DiskPanel| {
                // Inject discovery results without inspecting the host's disks.
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        ui.set_width(270.);
                        panel.inputs(ui, &session, false);
                        panel.output(ui, &session);
                        panel.next = Some(Instant::now() + Duration::from_secs(60));
                        panel.dialog(ui, &mut import, true);
                    },
                );
                output.textures_delta.clear();
                output
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Text(t) => {
                            Some((t.galley.text().to_owned(), t.pos + t.galley.size() / 2.))
                        }
                        _ => None,
                    })
                    .collect::<std::collections::HashMap<_, _>>()
            };
            frame(vec![], &mut panel);
            let labels = frame(vec![], &mut panel);
            assert!(labels.contains_key("Export project…"));
            assert!(!labels.contains_key("Export instrument…"));
            for button in ["Export project…", "Import project…"] {
                if !input && button == "Import project…" {
                    break;
                }
                let pos = labels[button];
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
                        &mut panel,
                    );
                }
                if button == "Export project…" {
                    assert!(panel.action.is_none() && !panel.writing());
                }
            }
            if !input {
                panel.instrument(Export::Multi(session.tonverk_multi.clone().unwrap()));
                frame(vec![], &mut panel);
            }
            assert!(frame(vec![], &mut panel).contains_key(WAIT));
            if input {
                assert!(matches!(panel.action,Some(Action::Import(target)) if target==id));
            }
            panel.update(Scan {
                cards: vec![card.clone()],
                projects: Some((card.clone(), Ok(vec!["My save".into()]))),
            });
            let labels = frame(vec![], &mut panel);
            assert!(
                labels.contains_key(if input {
                    "My save"
                } else {
                    "Export to new folder"
                }),
                "{labels:?}"
            );
            assert!(!panel.writing());
            panel.update(Scan::default());
            if input {
                assert!(frame(vec![], &mut panel).contains_key(WAIT));
            } else {
                assert!(panel.action.is_none());
                assert!(matches!(panel.result, Some(Err(_))));
                panel.update(Scan {
                    cards: vec![disk(&temp.path().join("replacement"))],
                    projects: None,
                });
                assert!(!frame(vec![], &mut panel).contains_key("Export to new folder"));
            }
        }
    }

    #[test]
    fn replacement_at_the_same_drive_root_revokes_confirmation() {
        let temp = tempfile::tempdir().unwrap();
        let replacement = disk(temp.path());
        let mut original = replacement.clone();
        original.volume_id ^= 1;
        let mut panel = DiskPanel {
            selected: Some(original.clone()),
            action: Some(Action::Instrument(Export::Kit(Default::default()))),
            ..Default::default()
        };
        panel.update(Scan {
            cards: vec![replacement],
            projects: Some((original, Ok(vec!["Old project".into()]))),
        });
        assert!(panel.action.is_none());
        assert!(panel.projects.is_none());
        assert!(matches!(panel.result, Some(Err(_))));
        assert!(!panel.writing());
    }

    #[test]
    fn two_disks_require_selection_and_unplug_cannot_redirect_a_write() {
        let temp = tempfile::tempdir().unwrap();
        let a = disk(&temp.path().join("a"));
        let b = disk(&temp.path().join("b"));
        let mut panel = DiskPanel {
            action: Some(Action::Instrument(Export::Kit(Default::default()))),
            ..Default::default()
        };
        panel.update(Scan {
            cards: vec![a.clone(), b.clone()],
            projects: None,
        });
        assert!(panel.selected.is_none());
        panel.selected = Some(a);
        panel.update(Scan {
            cards: vec![b],
            projects: None,
        });
        assert!(panel.action.is_none());
        assert!(!panel.writing());
        assert!(matches!(panel.result, Some(Err(_))));
    }
}
