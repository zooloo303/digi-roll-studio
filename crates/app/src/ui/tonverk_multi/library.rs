//! Native melodic collection review. The catalog and listening decisions are
//! local to the user, independent of the current kit, session and device.
mod catalog;
mod navigator;
mod review;
#[cfg(test)]
mod tests;

use catalog::Catalog;
pub(super) use catalog::{Asset, Item, Zone};
use eframe::egui::{self, Ui};
use navigator::{estimate, Navigator};
use review::{Choices, Config, LABELS};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Duration,
};

fn picker_hint(help: &str, path: &Path) -> String {
    if path.as_os_str().is_empty() {
        help.to_owned()
    } else {
        format!("{help}\n\nSelected: {}", path.display())
    }
}

struct Collection {
    config: Config,
    catalog: Catalog,
    navigator: Navigator,
    choices: Choices,
    review_path: Result<PathBuf, String>,
}

impl Collection {
    fn load(mut config: Config) -> Result<Self, String> {
        config.root = config
            .root
            .canonicalize()
            .map_err(|e| format!("Audio folder {}: {e}", config.root.display()))?;
        if !config.root.is_dir() {
            return Err("Choose the directory containing the audio libraries.".into());
        }
        config.catalog = config
            .catalog
            .canonicalize()
            .map_err(|e| format!("Catalog {}: {e}", config.catalog.display()))?;
        let catalog = Catalog::load(&config.catalog)?;
        if !catalog
            .assets
            .iter()
            .filter_map(|a| Path::new(&a.path).components().next())
            .map(|part| part.as_os_str())
            .collect::<std::collections::BTreeSet<_>>()
            .iter()
            .any(|part| config.root.join(part).exists())
        {
            return Err(format!(
                "No catalog files found under {}. Choose the folder containing {}.",
                config.root.display(),
                catalog.assets[0].path
            ));
        }
        let mut choices = Choices::default();
        let review_path = config.review_file().and_then(|path| {
            if path.try_exists().map_err(|e| e.to_string())? {
                choices = review::read_choices(&path)?;
            }
            Ok(path)
        });
        let navigator = Navigator::new(&catalog, &choices);
        Ok(Self {
            config,
            catalog,
            navigator,
            choices,
            review_path,
        })
    }
    fn persist(&self) -> Result<(), String> {
        let path = self
            .review_path
            .as_ref()
            .map_err(|e| format!("Review autosave disabled. {e}"))?;
        review::save_json(path, &self.choices)
    }
    fn reviews(&mut self, ui: &mut Ui) -> Result<(), String> {
        let Some(index) = self.navigator.current() else {
            return Ok(());
        };
        let item = &self.catalog.items[index];
        let existing = self.choices.get(&item.id).cloned().unwrap_or_default();
        let mut choice = existing.clone();
        let width = (ui.available_width() - 290.).clamp(120., 500.);
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("listening-choice")
                .width(116.)
                .selected_text(&choice.mark)
                .show_ui(ui, |ui| {
                    for m in LABELS {
                        ui.selectable_value(&mut choice.mark, m.to_owned(), m);
                    }
                });
            ui.add(
                egui::TextEdit::singleline(&mut choice.note)
                    .id_salt(("listening-note", &item.id))
                    .char_limit(700)
                    .desired_width(width)
                    .hint_text("Listening note…"),
            );
            ui.weak(format!("{} reviewed", self.choices.len()));
        });
        if choice != existing {
            if choice == Default::default() {
                self.choices.remove(&item.id);
            } else {
                self.choices.insert(item.id.clone(), choice.clone());
            }
            if choice.mark != existing.mark {
                self.navigator.refresh(&self.catalog, &self.choices)
            }
            self.persist()?
        }
        Ok(())
    }
    fn export(&self, csv: bool) -> Result<(), String> {
        let ext = if csv { "csv" } else { "json" };
        let Some(path) = rfd::FileDialog::new()
            .set_title("Export listening choices")
            .add_filter("Review list", &[ext])
            .set_file_name(format!("Melodic choices.{ext}"))
            .save_file()
        else {
            return Ok(());
        };
        if path.canonicalize().ok().as_ref() == Some(&self.config.catalog)
            || !path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case(ext))
        {
            return Err(format!(
                "Choose a separate .{ext} file for the review list."
            ));
        }
        if csv {
            review::csv(&path, &self.choices, &self.catalog)
        } else {
            review::save_json(&path, &self.choices)
        }
    }
}

#[derive(Default)]
pub(super) struct Library {
    initialised: bool,
    config: Config,
    active: Option<Collection>,
    worker: Option<Receiver<Result<Collection, String>>>,
    error: Option<String>,
    notice: Option<String>,
    import: Option<Choices>,
}

impl Library {
    pub(super) fn selected(&self) -> Option<(&Item, &[Asset], &Path)> {
        let active = self.active.as_ref()?;
        Some((
            active.catalog.items.get(active.navigator.current()?)?,
            &active.catalog.assets,
            &active.config.root,
        ))
    }
    fn start(&mut self) {
        self.error = None;
        self.notice = None;
        self.import = None;
        if self.config.root.as_os_str().is_empty() || self.config.catalog.as_os_str().is_empty() {
            return;
        }
        let config = self.config.clone();
        let (tx, rx) = mpsc::channel();
        self.worker = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(Collection::load(config));
        });
    }
    fn poll(&mut self, ui: &Ui) {
        let Some(rx) = self.worker.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Err(TryRecvError::Empty) => {
                ui.ctx().request_repaint_after(Duration::from_millis(40));
                return;
            }
            Err(TryRecvError::Disconnected) => {
                self.error = Some("Catalog loading stopped unexpectedly.".into())
            }
            Ok(Err(e)) => self.error = Some(e),
            Ok(Ok(c)) => {
                self.config = c.config.clone();
                self.error = self.config.save().err();
                self.active = Some(c);
            }
        }
        self.worker = None;
    }
    fn picker(&mut self, ui: &mut Ui) {
        if ui
            .button("Catalog…")
            .on_hover_text(picker_hint(
                "Choose the catalog.json file created by the melodic library scan. It lists instruments and their sample paths.",
                &self.config.catalog,
            ))
            .clicked()
        {
            if let Some(path) = rfd::FileDialog::new()
                .set_title("Select a melodic catalog.json")
                .add_filter("Melodic catalog", &["json"])
                .pick_file()
            {
                self.config.catalog = path;
                self.start();
            }
        }
        if ui
            .button("Audio folder…")
            .on_hover_text(picker_hint(
                "Choose the folder containing all the sample libraries in the catalog. For Keys/Piano.wav, choose the folder that contains Keys.",
                &self.config.root,
            ))
            .clicked()
        {
            if let Some(path) = rfd::FileDialog::new()
                .set_title("Select the root folder containing the sample libraries")
                .pick_folder()
            {
                self.config.root = path;
                self.start();
            }
        }
        if !self.config.root.as_os_str().is_empty()
            && !self.config.catalog.as_os_str().is_empty()
            && ui.button("Reload").clicked()
        {
            self.start()
        }
    }
    fn menu(&mut self, ui: &mut Ui) {
        let Some(c) = &self.active else { return };
        ui.label(format!("{} entries", c.catalog.items.len()));
        ui.weak(c.config.catalog.display().to_string());
        ui.weak(c.config.root.display().to_string());
        let mut kept = 0;
        let mut bytes = 0;
        for item in &c.catalog.items {
            if review::mark(&c.choices, &item.id) == "Keep" {
                kept += 1;
                bytes += item.mb
            }
        }
        ui.label(format!(
            "{kept} marked Keep · {} estimated",
            estimate(bytes)
        ));
        ui.separator();
        if ui.button("Import choices…").clicked() {
            ui.close();
            if let Some(path) = rfd::FileDialog::new()
                .set_title("Import player or DRS choices")
                .add_filter("Listening choices", &["json"])
                .pick_file()
            {
                match review::read_choices(&path) {
                    Ok(data) => self.import = Some(data),
                    Err(e) => self.error = Some(e),
                }
            }
        }
        for (label, csv) in [
            ("Save choices as JSON…", false),
            ("Export review CSV…", true),
        ] {
            if ui.button(label).clicked() {
                ui.close();
                self.error = c.export(csv).err()
            }
        }
    }
    fn contents(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(self.worker.is_none(), |ui| self.picker(ui));
            if self.worker.is_some() {
                ui.spinner();
                ui.label("Loading library…");
            }
            if self.active.is_some() {
                ui.menu_button("Review list", |ui| {
                    ui.set_max_width(310.);
                    self.menu(ui)
                });
            }
        });
        if self.worker.is_none() && self.active.is_none() {
            ui.label(
                "Open a melodic catalog.json and select the audio folder containing its libraries.",
            );
            for (label, p) in [
                ("Catalog", &self.config.catalog),
                ("Audio", &self.config.root),
            ] {
                if !p.as_os_str().is_empty() {
                    ui.weak(format!("{label} · {}", p.display()));
                }
            }
        }
        if let Some(c) = &mut self.active {
            if let Err(e) = &c.review_path {
                ui.colored_label(
                    crate::ui::WARN_AMBER,
                    format!("Autosave unavailable. Export your choices manually. {e}"),
                );
            }
            if self.import.is_some() {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Import choices? Matching decisions and notes will be replaced.");
                    if ui.button("Import").clicked() {
                        let incoming = self.import.take().unwrap();
                        match review::merge(&mut c.choices, incoming, &c.catalog) {
                            Ok(n) => {
                                c.navigator.refresh(&c.catalog, &c.choices);
                                self.notice = Some(format!("{n} choices imported."));
                                self.error = c.persist().err()
                            }
                            Err(e) => self.error = Some(e),
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        self.import = None
                    }
                });
            }
            c.navigator.ui(ui, &c.catalog, &c.choices);
            if let Err(e) = c.reviews(ui) {
                self.error = Some(e)
            }
        }
        if let Some(msg) = self.error.as_ref().or(self.notice.as_ref()) {
            let mut clear = false;
            ui.horizontal_wrapped(|ui| {
                clear = ui.small_button("Dismiss").clicked();
                if self.error.is_some() {
                    ui.colored_label(crate::ui::WARN_AMBER, msg);
                } else {
                    ui.label(msg);
                }
            });
            if clear {
                self.error = None;
                self.notice = None
            }
        }
    }
    pub(super) fn ui(&mut self, ui: &mut Ui) {
        if !self.initialised {
            self.initialised = true;
            match Config::load() {
                Ok(config) => {
                    self.config = config;
                    self.start()
                }
                Err(e) => self.error = Some(e),
            }
        }
        self.poll(ui);
        ui.push_id("melodic-review", |ui| self.contents(ui));
    }
}
