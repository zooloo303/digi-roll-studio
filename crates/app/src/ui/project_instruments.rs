//! Read-only browser for the sample mappings embedded in a native project.
//! Opening a mapping only replaces the corresponding editor draft, through
//! the same session history path as opening a standalone instrument.
mod usb;
use super::{
    tonverk_disk::{Card, Export as Draft},
    tonverk_files, tonverk_multi, tonverk_project,
};
use digi_core::{tonverk_kit::KitDraft, tonverk_multi::MultiDraft, Session};
use digi_protocol::{
    tonverk_instrument::{Instrument, InstrumentKind},
    tonverk_project::Snapshot,
};
use eframe::egui::{self, Ui};
use std::{
    collections::BTreeMap,
    path::{Component, Path, PathBuf},
    sync::{mpsc, Arc},
    time::Duration,
};

struct Catalogue {
    card: Option<Card>,
    source: String,
    snapshot: Arc<Snapshot>,
    rows: Vec<(u32, Result<String, String>)>,
}

impl Catalogue {
    fn read(source: String, snapshot: Arc<Snapshot>) -> Result<Self, String> {
        Self::read_checked(source, snapshot, |_| Ok(()))
    }

    fn read_checked(
        source: String,
        snapshot: Arc<Snapshot>,
        mut check: impl FnMut(&Instrument) -> Result<(), String>,
    ) -> Result<Self, String> {
        let inventory = snapshot.inspect();
        if !inventory.observed_v19_subset {
            return Err("Choose a ProjectV19 save.".into());
        }
        if inventory.mapping_ids.is_empty() {
            return Err("No instrument mappings in this project.".into());
        }
        let mut uses = BTreeMap::<u32, Vec<String>>::new();
        for kit in inventory.kits {
            for node in kit.src_nodes {
                if let Some(id) = node.mapping_candidate {
                    uses.entry(id).or_default().push(format!(
                        "Kit {} T{}",
                        kit.id + 1,
                        node.physical_track_candidate
                    ));
                }
            }
        }
        let rows = inventory
            .mapping_ids
            .into_iter()
            .map(|id| {
                let label = snapshot.instrument(id).and_then(|(kind, instrument)| {
                    check(&instrument).map_err(|issue| format!("{} · {issue}", instrument.name))?;
                    let editor = match kind {
                        InstrumentKind::Drum => "Drum kit",
                        InstrumentKind::Multi => "Multi Player",
                    };
                    let zones = &instrument.key_zones;
                    let layers: usize = zones.iter().map(|z| z.velocity_layers.len()).sum();
                    let slots: usize = zones
                        .iter()
                        .flat_map(|z| &z.velocity_layers)
                        .map(|l| l.sample_slots.len())
                        .sum();
                    let tracks = uses
                        .get(&id)
                        .map(|v| format!("  ·  {}", v.join(", ")))
                        .unwrap_or_default();
                    Ok(format!(
                        "{}  ·  {editor}{tracks}\n{} zones  ·  {layers} layers  ·  {slots} slots",
                        instrument.name,
                        zones.len()
                    ))
                });
                (id, label)
            })
            .collect();
        Ok(Self {
            card: None,
            source,
            snapshot,
            rows,
        })
    }
}

// Only resolve sample-pool WAVs beneath the root explicitly chosen for this
// review. Never follow project-supplied links or retain unresolved disk paths.
fn asset(root: &Path, reference: &str) -> Result<Option<PathBuf>, String> {
    let file = Path::new(reference);
    if !(reference.starts_with("User/") || reference.starts_with("Elektron/"))
        || reference.contains(['\\', ':'])
        || !file
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("wav"))
    {
        return Err(format!(
            "Expected a card-relative WAV under User or Elektron: {reference}"
        ));
    }
    let mut path = root.to_path_buf();
    let mut missing = false;
    for part in file.components() {
        let Component::Normal(name) = part else {
            return Err("Invalid sample path".into());
        };
        path.push(name);
        if !missing {
            match path.symlink_metadata() {
                Ok(m) if m.is_symlink() => {
                    return Err(format!("Refusing sample link: {reference}"))
                }
                Ok(_) => (),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => missing = true,
                Err(e) => return Err(format!("{reference}: {e}")),
            }
        }
    }
    if missing {
        return Ok(None);
    }
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    if !path.starts_with(root) || !path.is_file() {
        return Err(format!("Invalid sample location: {reference}"));
    }
    Ok(Some(path))
}

struct Review {
    // Unconfirmed USB copies are automatically removed on cancel, a changed
    // selection or a dropped worker result. Confirmed assets outlive Undo.
    stage: Option<tempfile::TempDir>,
    draft: Draft,
    issues: Vec<String>,
}

impl Review {
    fn accept(self) -> Draft {
        if let Some(dir) = self.stage {
            let _ = dir.keep();
        }
        self.draft
    }
}

fn review(snapshot: &Snapshot, id: u32, root: &Path) -> Result<Review, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    if !root.is_dir() {
        return Err("Choose the backup folder containing User or Elektron.".into());
    }
    let (kind, instrument) = snapshot.instrument(id)?;
    let mut assets = BTreeMap::new();
    for slot in instrument
        .key_zones
        .iter()
        .flat_map(|z| &z.velocity_layers)
        .flat_map(|l| &l.sample_slots)
    {
        if !assets.contains_key(&slot.sample) {
            if let Some(path) = asset(&root, &slot.sample)? {
                assets.insert(slot.sample.clone(), path);
            }
        }
    }
    Ok(check_draft(kind, instrument, assets))
}

fn check_draft(
    kind: InstrumentKind,
    instrument: Instrument,
    assets: BTreeMap<String, PathBuf>,
) -> Review {
    let (draft, issues) = match kind {
        InstrumentKind::Drum => {
            let kit = KitDraft {
                instrument,
                assets,
                ..Default::default()
            };
            let issues = tonverk_files::diagnostics(&kit);
            (Draft::Kit(Arc::new(kit)), issues)
        }
        InstrumentKind::Multi => {
            let multi = MultiDraft {
                instrument,
                assets,
                ..Default::default()
            };
            let issues = tonverk_multi::diagnostics(&multi);
            (Draft::Multi(Arc::new(multi)), issues)
        }
    };
    Review {
        stage: None,
        draft,
        issues,
    }
}

enum Loaded {
    Disks(Vec<usb::Disk>),
    Project(Catalogue),
    Checked(Review),
}

#[derive(Default)]
pub(super) struct Browser {
    pub open: bool,
    disks: Option<Vec<usb::Disk>>,
    filter: String,
    project: Option<Catalogue>,
    root: Option<PathBuf>,
    selected: Option<u32>,
    review: Option<Review>,
    job: Option<mpsc::Receiver<Result<Loaded, String>>>,
    error: Option<String>,
}

impl Browser {
    fn start(&mut self, load: impl FnOnce() -> Result<Loaded, String> + Send + 'static) {
        self.error = None;
        self.review = None;
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(load());
        });
    }
    fn load_path(&mut self, path: PathBuf) {
        self.project = None;
        self.disks = None;
        self.start(move || {
            let snapshot = tonverk_project::read_snapshot(&path)?;
            Catalogue::read(path.display().to_string(), Arc::new(snapshot)).map(Loaded::Project)
        });
    }
    pub fn ui(&mut self, ui: &mut Ui, session: &Session) -> Option<Draft> {
        if let Some(job) = &self.job {
            match job.try_recv() {
                Ok(Ok(Loaded::Disks(disks))) => self.disks = Some(disks),
                Ok(Ok(Loaded::Project(project))) => {
                    self.selected = project
                        .rows
                        .iter()
                        .find(|(_, label)| label.is_ok())
                        .map(|r| r.0);
                    self.project = Some(project);
                }
                Ok(Ok(Loaded::Checked(review))) => self.review = Some(review),
                Ok(Err(e)) => self.error = Some(e),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.error = Some("Import worker stopped".into())
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Reading project instruments…");
                    });
                    ui.ctx().request_repaint_after(Duration::from_millis(60));
                    return None;
                }
            }
            self.job = None;
        }
        ui.label(
            "Import a drum kit or Multi Player instrument without adding patterns to your session.",
        );
        ui.horizontal_wrapped(|ui| {
            if ui.add(egui::Button::selectable(self.disks.is_some(), "From Tonverk"))
                .on_hover_text("Browse saved projects in USB Disk Mode.")
                .clicked()
            {
                self.scan();
            }
            if !session.tonverk_sources.is_empty() {
                ui.menu_button("From session", |ui| {
                    for (id, snapshot) in session.tonverk_sources.iter() {
                        let name = session.devices.iter()
                            .flat_map(|d| &d.patterns)
                            .filter_map(|p| p.tonverk_origin.as_ref())
                            .find(|o| o.snapshot_id == *id)
                            .map_or("Project", |o| o.project.as_str());
                        let source = format!("{name} · {}", id.chars().take(8).collect::<String>());
                        if ui.button(&source).clicked() {
                            ui.close();
                            self.project = None;
                            self.disks = None;
                            let snapshot = snapshot.clone();
                            self.start(move || Catalogue::read(source, snapshot).map(Loaded::Project));
                        }
                    }
                });
            }
            if ui.button("Project folder…")
                .on_hover_text("Select a local copy containing CURRENT and MANIFEST. Uses the same Python reader as Setup IN.")
                .clicked()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Choose a copied Tonverk project").pick_folder()
                {
                    self.load_path(path);
                }
            }
            if ui.button("Open records.json…").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Extracted project", &["json"]).pick_file()
                {
                    self.load_path(path);
                }
            }
        });
        if self.disks.is_some() {
            if ui.small_button("Refresh disks").clicked() {
                self.scan();
                return None;
            }
            self.project_list(ui);
        }
        if let Some(e) = &self.error {
            ui.colored_label(super::WARN_AMBER_BODY, e);
        }
        let project = self.project.as_ref()?;
        ui.strong(format!("Instruments  ·  {}", project.source));
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt(("tonverk-instruments", &project.source))
            .max_height(242.)
            .show(ui, |ui| {
                for (id, label) in &project.rows {
                    match label {
                        Ok(label) => {
                            if ui
                                .selectable_label(self.selected == Some(*id), label)
                                .on_hover_text(format!("Project mapping {id}"))
                                .clicked()
                            {
                                self.selected = Some(*id);
                                self.review = None;
                                self.error = None;
                            }
                        }
                        Err(e) => {
                            ui.colored_label(super::WARN_AMBER_BODY, format!("Mapping {id} · {e}"));
                        }
                    }
                }
            });
        let id = self.selected?;
        ui.separator();
        if let Some(card) = &project.card {
            if self.review.is_none() {
                ui.label("Copy and verify the selected WAVs on this computer. The Tonverk project stays unchanged.");
                if ui.button("Prepare import").clicked() {
                    let card = card.clone();
                    let name = project.source.clone();
                    let snapshot = project.snapshot.clone();
                    self.start(move || {
                        let library = digi_protocol::backup_stash::app_data_dir()
                            .map_err(|e| e.to_string())?
                            .join("tonverk-instruments");
                        usb::prepare(&card, &name, &snapshot, id, &library).map(Loaded::Checked)
                    });
                }
                return None;
            }
        } else {
            ui.label("Choose the backup folder containing User or Elektron. WAVs stay linked to this folder.");
            if ui.button("Choose sample root…").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Choose the backup root containing User or Elektron")
                    .pick_folder()
                {
                    self.root = Some(path);
                    self.review = None;
                    self.error = None;
                }
            }
            let root = self.root.as_ref()?;
            ui.small(root.display().to_string());
            if ui.button("Check samples").clicked() {
                let snapshot = project.snapshot.clone();
                let root = root.clone();
                self.start(move || review(&snapshot, id, &root).map(Loaded::Checked));
                return None;
            }
        }
        let checked = self.review.as_ref()?;
        if let Some(stage) = &checked.stage {
            ui.small("Local WAVs verified. Open the draft to keep them after ejection.")
                .on_hover_text(stage.path().display().to_string());
        }
        if checked.issues.is_empty() {
            ui.label("All samples ready.");
        } else {
            ui.colored_label(
                super::WARN_AMBER_BODY,
                format!(
                    "{} sample issues. Relink or replace affected samples before export.",
                    checked.issues.len()
                ),
            );
            ui.collapsing("Show sample issues", |ui| {
                for issue in &checked.issues {
                    ui.label(issue);
                }
            });
        }
        let (name, replace) = match &checked.draft {
            Draft::Kit(_) => ("Tonverk kit", session.tonverk_kit.is_some()),
            Draft::Multi(_) => ("Multi Player", session.tonverk_multi.is_some()),
        };
        let action = if replace { "Replace" } else { "Open" };
        if replace {
            ui.label("This replaces the current draft in that editor. You can undo the change.");
        }
        if ui.button(format!("{action} {name} draft")).clicked() {
            self.open = false;
            return self.review.take().map(Review::accept);
        }
        if checked.stage.is_some() && ui.button("Cancel import").clicked() {
            self.review = None;
        }
        None
    }
}

#[cfg(test)]
mod tests;
