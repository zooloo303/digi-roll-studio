//! Read saved projects through Setup's verified, local-only snapshot reader.
//! Only the selected mapping's WAVs survive a confirmed import.
use super::{asset, Browser, Card, Catalogue, Loaded, Review};
use crate::ui::tonverk_disk::copy_verified;
use digi_protocol::{tonverk_instrument::Instrument, tonverk_project::Snapshot};
use eframe::egui::{self, Ui};
use std::{collections::BTreeMap, fs, path::Path, sync::Arc};

pub(super) struct Disk {
    card: Card,
    projects: Result<Vec<String>, String>,
}

impl Disk {
    pub(super) fn read(card: Card) -> Self {
        let projects = card.projects();
        Self { card, projects }
    }
}

impl Browser {
    pub(super) fn scan(&mut self) {
        self.project = None;
        self.disks = None;
        self.filter.clear();
        self.start(|| {
            Ok(Loaded::Disks(
                Card::discover().into_iter().map(Disk::read).collect(),
            ))
        });
    }

    pub(super) fn project_list(&mut self, ui: &mut Ui) {
        let Some(disks) = &self.disks else { return };
        if disks.is_empty() {
            ui.label("No Tonverk disk found. Turn on USB Disk Mode, then refresh.");
            return;
        }
        if disks
            .iter()
            .filter_map(|disk| disk.projects.as_ref().ok())
            .map(Vec::len)
            .sum::<usize>()
            > 6
        {
            ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Find a saved project"));
        }
        let query = self.filter.trim().to_lowercase();
        let mut picked = None;
        egui::ScrollArea::vertical()
            .id_salt("tonverk-project-list")
            .max_height(170.)
            .show(ui, |ui| {
                for disk in disks {
                    ui.small(format!("Saved projects  ·  {}", disk.card.root().display()));
                    match &disk.projects {
                        Err(error) => {
                            ui.colored_label(crate::ui::WARN_AMBER_BODY, error);
                        }
                        Ok(names) if names.is_empty() => {
                            ui.label("No saved projects on this disk.");
                        }
                        Ok(names) => {
                            let mut any = false;
                            ui.horizontal_wrapped(|ui| {
                                for name in
                                    names.iter().filter(|n| n.to_lowercase().contains(&query))
                                {
                                    any = true;
                                    let selected = self.project.as_ref().is_some_and(|p| {
                                        p.card.as_ref() == Some(&disk.card) && &p.source == name
                                    });
                                    if ui.selectable_label(selected, name).clicked() {
                                        picked = Some((disk.card.clone(), name.clone()));
                                    }
                                }
                            });
                            if !any {
                                ui.label("No matching projects.");
                            }
                        }
                    }
                }
            });
        if let Some((card, name)) = picked {
            self.project = None;
            self.start(move || Catalogue::from_card(card, name).map(Loaded::Project));
        }
    }
}

impl Catalogue {
    pub(super) fn from_card(card: Card, name: String) -> Result<Self, String> {
        let snapshot = card.snapshot(&name)?;
        // A project can retain references to kits removed from the card.
        // Check each unique mapping reference before offering that row.
        let root = card.root().canonicalize().map_err(|e| e.to_string())?;
        let mut availability = BTreeMap::new();
        let mut project = Self::read_checked(name, Arc::new(snapshot), |instrument| {
            check_files(instrument, &root, &mut availability)
        })?;
        card.check()?;
        project.card = Some(card);
        Ok(project)
    }
}

fn check_files(
    instrument: &Instrument,
    root: &Path,
    availability: &mut BTreeMap<String, Result<bool, String>>,
) -> Result<(), String> {
    let mut missing = std::collections::BTreeSet::new();
    for slot in instrument
        .key_zones
        .iter()
        .flat_map(|z| &z.velocity_layers)
        .flat_map(|l| &l.sample_slots)
    {
        let found = availability
            .entry(slot.sample.clone())
            .or_insert_with(|| asset(root, &slot.sample).map(|path| path.is_some()));
        if !found.clone()? {
            missing.insert(&slot.sample);
        }
    }
    if let Some(first) = missing.first() {
        if missing.len() == 1 {
            return Err(format!("1 missing WAV on Tonverk · {first}"));
        }
        return Err(format!(
            "{} missing WAVs on Tonverk, including {first}",
            missing.len()
        ));
    }
    Ok(())
}

pub(super) fn prepare(
    card: &Card,
    name: &str,
    snapshot: &Snapshot,
    id: u32,
    library: &Path,
) -> Result<Review, String> {
    card.check()?;
    let root = card.root().canonicalize().map_err(|e| e.to_string())?;
    let (kind, instrument) = snapshot.instrument(id)?;
    // Refuse a cache redirected onto the card, even if the final folder
    // doesn't exist yet. Destination names never come from the project.
    let ancestor = library
        .ancestors()
        .find(|p| p.exists())
        .ok_or("No local data directory")?;
    if ancestor
        .canonicalize()
        .map_err(|e| e.to_string())?
        .starts_with(&root)
    {
        return Err("Choose local storage for the instrument library.".into());
    }
    fs::create_dir_all(library).map_err(|e| e.to_string())?;
    let stage = tempfile::Builder::new()
        .prefix("instrument-")
        .tempdir_in(library)
        .map_err(|e| e.to_string())?;
    let mut assets = BTreeMap::new();
    let mut budget = 512 * 1024 * 1024u64;
    for slot in instrument
        .key_zones
        .iter()
        .flat_map(|z| &z.velocity_layers)
        .flat_map(|l| &l.sample_slots)
    {
        if assets.contains_key(&slot.sample) {
            continue;
        }
        let source = asset(&root, &slot.sample)?
            .ok_or_else(|| format!("Missing WAV on Tonverk: {}", slot.sample))?;
        let size = source.metadata().map_err(|e| e.to_string())?.len();
        budget = budget
            .checked_sub(size)
            .ok_or("This instrument exceeds the 512 MiB import limit.")?;
        let local = stage
            .path()
            .join(format!("Sample-{:03}.wav", assets.len() + 1));
        copy_verified(&source, &local, size).map_err(|e| format!("{}: {e}", slot.sample))?;
        assets.insert(slot.sample.clone(), local);
    }
    // Reject stale previews, including changes since browsing the saved kit.
    if &card.snapshot(name)? != snapshot {
        return Err(
            "Project changed on Tonverk. Select it again to refresh the instruments.".into(),
        );
    }
    card.check()?;
    let mut review = super::check_draft(kind, instrument, assets);
    review.stage = Some(stage);
    Ok(review)
}
