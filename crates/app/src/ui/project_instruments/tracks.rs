//! Saved patterns share the same eight physical audio tracks. A mapping
//! can be reused, so the selected cell includes its origin as well as its ID.
use super::{Catalogue, Instrument, InstrumentKind};
use crate::ui as theme;
use digi_core::{device::bank_letter, PatternRef};
use digi_protocol::tonverk_project::{KitInfo, PatternInfo, SrcMachineCandidate, SrcNodeInfo};
use eframe::egui::{self, Color32, Ui};
use std::collections::BTreeMap;

pub(super) struct Entry {
    pub name: String,
    pub kind: &'static str,
    pub details: Result<String, String>,
}

impl Entry {
    pub fn read(kind: InstrumentKind, instrument: &Instrument, status: Result<(), String>) -> Self {
        let kind = match kind {
            InstrumentKind::Drum => "Drum kit",
            InstrumentKind::Multi => "Multi Player",
        };
        let zones = &instrument.key_zones;
        let layers = zones.iter().flat_map(|z| &z.velocity_layers);
        let slots: usize = layers.clone().map(|l| l.sample_slots.len()).sum();
        Self {
            name: instrument.name.clone(),
            kind,
            details: status.map(|_| {
                format!(
                    "{} zones  ·  {} layers  ·  {slots} sample slots",
                    zones.len(),
                    layers.count()
                )
            }),
        }
    }

    pub fn unavailable(id: u32, error: String) -> Self {
        Self {
            name: format!("Mapping {id}"),
            kind: "Unsupported",
            details: Err(error),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Pick {
    pub id: u32,
    pub origin: Option<(u32, u32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Bank {
    Patterns(u8),
    Other,
}

impl Bank {
    fn label(self) -> String {
        match self {
            Self::Patterns(index) => bank_letter(index.into()).to_string(),
            Self::Other => "Other kits".into(),
        }
    }
}

pub(super) struct Column {
    kit: KitInfo,
    heading: String,
    name: String,
}

// Follow the project reader's association, never the order of populated kits.
// A sparse bank or missing pattern must not shift the remaining slot numbers.
pub(super) fn group_by_bank(
    kits: Vec<KitInfo>,
    patterns: Vec<PatternInfo>,
) -> BTreeMap<Bank, Vec<Column>> {
    let mut by_kit: BTreeMap<_, _> = patterns
        .into_iter()
        .filter(|p| p.id < 128)
        .filter_map(|p| {
            Some((
                p.kit_candidate?,
                (PatternRef::from_slot(p.id as usize), p.name),
            ))
        })
        .collect();
    let mut groups = BTreeMap::<Bank, Vec<Column>>::new();
    for kit in kits {
        let (bank, heading, name) = match by_kit.remove(&kit.id) {
            Some((slot, name)) => (
                Bank::Patterns(slot.bank),
                slot.label(),
                name.unwrap_or_default()
                    .trim()
                    .replace(['\n', '\r', '\t'], " "),
            ),
            None => (Bank::Other, format!("Kit {}", kit.id + 1), String::new()),
        };
        groups
            .entry(bank)
            .or_default()
            .push(Column { kit, heading, name });
    }
    for (bank, columns) in &mut groups {
        if *bank != Bank::Other {
            columns.sort_by(|a, b| a.heading.cmp(&b.heading));
        }
    }
    groups
}

#[derive(Default)]
pub(super) struct Grid {
    bank: Option<Bank>,
    page: usize,
}

impl Grid {
    fn visible<'a>(
        &mut self,
        ui: &mut Ui,
        banks: &'a BTreeMap<Bank, Vec<Column>>,
        capacity: usize,
        selected: &mut Option<Pick>,
    ) -> &'a [Column] {
        let Some(&first) = banks.keys().next() else {
            return &[];
        };
        let current = self.bank.unwrap_or(first);
        let mut bank = current;
        if banks.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                ui.weak("Bank");
                for &b in banks.keys() {
                    ui.selectable_value(&mut bank, b, b.label());
                }
            });
        }
        if bank != current {
            self.page = 0;
            *selected = None;
        }
        self.bank = Some(bank);
        let columns = &banks[&bank];
        if bank == Bank::Other {
            ui.weak("These saved kits have no matching pattern slot.");
        }
        // Keep the selected cell visible if the window changes width.
        if let Some((kit, _)) = selected.and_then(|p| p.origin) {
            if let Some(i) = columns.iter().position(|c| c.kit.id == kit) {
                self.page = i / capacity;
            }
        }
        let pages = columns.len().div_ceil(capacity);
        self.page = self.page.min(pages - 1);
        if pages > 1 {
            let before = self.page;
            let range = |page: usize| {
                let start = page * capacity;
                let end = (start + capacity).min(columns.len()) - 1;
                if start == end {
                    columns[start].heading.clone()
                } else {
                    format!("{} – {}", columns[start].heading, columns[end].heading)
                }
            };
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(self.page > 0, egui::Button::new("Previous"))
                    .clicked()
                {
                    self.page -= 1;
                }
                egui::ComboBox::from_id_salt("tonverk-pattern-page")
                    .selected_text(range(self.page))
                    .width(108.)
                    .show_ui(ui, |ui| {
                        for page in 0..pages {
                            ui.selectable_value(&mut self.page, page, range(page));
                        }
                    });
                if ui
                    .add_enabled(self.page + 1 < pages, egui::Button::new("Next"))
                    .clicked()
                {
                    self.page += 1;
                }
            });
            if before != self.page {
                *selected = None;
            }
        }
        let start = self.page * capacity;
        &columns[start..(start + capacity).min(columns.len())]
    }
}

fn node(kit: &KitInfo, track: u32) -> Option<&SrcNodeInfo> {
    kit.src_nodes
        .iter()
        .find(|n| n.physical_track_candidate == track)
}

fn placeholder(node: Option<&SrcNodeInfo>) -> (&'static str, &'static str) {
    match node.and_then(|n| n.machine_candidate) {
        Some(SrcMachineCandidate::SinglePlayer) => (
            "Single Player",
            "Single Player uses a sample. There is no kit or Multi Player instrument to import.",
        ),
        Some(SrcMachineCandidate::Subtracks) => (
            "Drum kit · unavailable",
            "The saved drum kit reference could not be resolved.",
        ),
        Some(SrcMachineCandidate::MultiPlayer) => (
            "Multi · unavailable",
            "The saved Multi Player reference could not be resolved.",
        ),
        None => (
            "—",
            "No drum kit or Multi Player assignment could be identified for this track.",
        ),
    }
}

fn label(ui: &mut Ui, width: f32, height: f32, text: &str, color: Color32) -> egui::Response {
    ui.add_sized(
        [width, height],
        egui::Label::new(egui::RichText::new(text).color(color)).truncate(),
    )
}

impl Catalogue {
    pub fn location(&self, pick: Pick) -> String {
        if let Some((kit, track)) = pick.origin {
            if let Some(column) = self.banks.values().flatten().find(|c| c.kit.id == kit) {
                return format!("{}  ·  T{track}", column.heading);
            }
        }
        "Other instruments".into()
    }

    pub fn track_grid(&self, ui: &mut Ui, grid: &mut Grid, selected: &mut Option<Pick>) {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.strong("Audio tracks");
            ui.label(&self.source);
            if self.banks.len() == 1 {
                if let Some(bank @ Bank::Patterns(_)) = self.banks.keys().next() {
                    ui.weak(format!("·  Bank {}", bank.label()));
                }
            }
        });
        if self.rows.is_empty() {
            ui.label("No drum kits or Multi Player instruments are available to import.");
        }
        if !self.banks.is_empty() {
            let gap = ui.spacing().item_spacing.x;
            let track_width = 46.;
            let usable = ui.available_width() - track_width;
            let capacity = ((usable / (152. + gap)) as usize).clamp(1, 6);
            let columns = grid.visible(ui, &self.banks, capacity, selected);
            let width = (usable / columns.len() as f32 - gap).floor().max(1.);
            let height = (ui.text_style_height(&egui::TextStyle::Body) * 2. + 6.).ceil();
            ui.horizontal(|ui| {
                label(ui, track_width, 20., "Track", theme::TEXT_SECONDARY);
                for col in columns {
                    let active =
                        selected.is_some_and(|p| p.origin.is_some_and(|(k, _)| k == col.kit.id));
                    let response = label(
                        ui,
                        width,
                        20.,
                        &col.heading,
                        if active {
                            theme::CYAN_TEXT
                        } else {
                            theme::TEXT_BRIGHT
                        },
                    );
                    if grid.bank != Some(Bank::Other) {
                        response.on_hover_text(format!(
                            "{} · Kit {}\nMatched by saved slot number.",
                            col.heading,
                            col.kit.id + 1
                        ));
                    }
                }
            });
            if columns.iter().any(|c| !c.name.is_empty()) {
                ui.horizontal(|ui| {
                    ui.allocate_space(egui::vec2(track_width, 18.));
                    for col in columns {
                        let response = label(ui, width, 18., &col.name, theme::TEXT_SECONDARY);
                        if !col.name.is_empty() {
                            response.on_hover_text(&col.name);
                        }
                    }
                });
            }
            for track in 1..=8 {
                ui.horizontal(|ui| {
                    let active =
                        selected.is_some_and(|p| p.origin.is_some_and(|(_, t)| t == track));
                    label(
                        ui,
                        track_width,
                        height,
                        &format!("T{track}"),
                        if active {
                            theme::CYAN_TEXT
                        } else {
                            theme::TEXT_PRIMARY
                        },
                    );
                    for col in columns {
                        let kit = &col.kit;
                        let src = node(kit, track);
                        let Some((id, entry)) = src
                            .and_then(|n| n.mapping_candidate)
                            .and_then(|id| self.rows.get(&id).map(|entry| (id, entry)))
                        else {
                            let (text, hint) = placeholder(src);
                            label(ui, width, height, text, theme::TEXT_MUTED).on_hover_text(hint);
                            continue;
                        };
                        let pick = Pick {
                            id,
                            origin: Some((kit.id, track)),
                        };
                        let status = if entry.details.is_err() {
                            "Unavailable"
                        } else {
                            entry.kind
                        };
                        let text = format!("{}\n{status}", entry.name);
                        let response = theme::presets::kit_tile(
                            ui,
                            egui::vec2(width, height),
                            &text,
                            *selected == Some(pick),
                        );
                        if let Err(why) = &entry.details {
                            ui.painter().vline(
                                response.rect.left() + 1.,
                                response.rect.y_range(),
                                (2., theme::WARN_AMBER),
                            );
                            response.clone().on_hover_text(why);
                        }
                        if response.clicked() {
                            *selected = Some(pick);
                        }
                    }
                });
            }
            ui.weak("Select an instrument to review it. A dash means no kit or Multi Player assignment was identified.");
        }
        if !self.unlinked.is_empty() {
            ui.strong("Other instruments");
            ui.weak("These saved instruments have no confirmed audio track assignment.");
            ui.horizontal_wrapped(|ui| {
                for &id in &self.unlinked {
                    let pick = Pick { id, origin: None };
                    let entry = &self.rows[&id];
                    let status = if entry.details.is_err() {
                        "Unavailable"
                    } else {
                        entry.kind
                    };
                    if ui
                        .selectable_label(
                            *selected == Some(pick),
                            format!("{} · {status}", entry.name),
                        )
                        .clicked()
                    {
                        *selected = Some(pick);
                    }
                }
            });
        }
    }
}
