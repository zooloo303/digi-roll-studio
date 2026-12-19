use super::{
    catalog::{normalize, Catalog, Item},
    review::{mark, Choices, LABELS},
};
use eframe::egui::{self, Ui};
use std::collections::BTreeSet;

#[derive(Default, PartialEq, Clone)]
pub(super) struct Filters {
    pub group: String,
    pub query: String,
    pub library: String,
    pub category: String,
    pub status: String,
    pub feature: String,
    pub choice: String,
}
fn matches(f: &str, v: &str) -> bool {
    f.is_empty() || f == v
}
pub(super) fn estimate(b: u64) -> String {
    if b >= 1_000_000_000 {
        format!("{:.2} GB", b as f64 / 1e9)
    } else {
        format!("{:.1} MB", b as f64 / 1e6)
    }
}
impl Filters {
    pub fn results(&self, catalog: &Catalog, choices: &Choices) -> Vec<usize> {
        let query = normalize(&self.query);
        catalog
            .items
            .iter()
            .enumerate()
            .filter_map(|(idx, item)| {
                (matches(&self.group, &item.group)
                    && matches(&self.library, &item.library)
                    && matches(&self.category, &item.category)
                    && matches(&self.status, &item.status)
                    && matches(&self.choice, mark(choices, &item.id))
                    && (matches(&self.feature, &item.format) || item.tags.contains(&self.feature))
                    && query.split_whitespace().all(|s| item.search.contains(s)))
                .then_some(idx)
            })
            .collect()
    }
}

#[derive(Default)]
pub(super) struct Navigator {
    filters: Filters,
    advanced: bool,
    results: Vec<usize>,
    selected: usize,
    summary: String,
    counts: String,
    scroll: bool,
}
fn menu<'a>(
    ui: &mut Ui,
    id: &str,
    w: f32,
    current: &mut String,
    options: impl IntoIterator<Item = &'a str>,
) -> bool {
    let title = if current.is_empty() {
        id
    } else {
        current.as_str()
    };
    let mut changed = false;
    egui::ComboBox::from_id_salt(id)
        .width(w)
        .truncate()
        .selected_text(title)
        .show_ui(ui, |ui| {
            changed |= ui.selectable_value(current, String::new(), id).changed();
            for s in options {
                changed |= ui.selectable_value(current, s.to_owned(), s).changed()
            }
        });
    changed
}

impl Navigator {
    pub fn new(c: &Catalog, choices: &Choices) -> Self {
        let mut nav = Self::default();
        if c.items.iter().any(|x| x.group == "Multis") {
            nav.filters.group = "Multis".to_owned()
        }
        nav.refresh(c, choices);
        nav
    }
    pub fn current(&self) -> Option<usize> {
        self.results.get(self.selected).copied()
    }
    pub fn refresh(&mut self, c: &Catalog, choices: &Choices) {
        let old = self.current();
        self.results = self.filters.results(c, choices);
        self.selected = old
            .and_then(|i| self.results.binary_search(&i).ok())
            .unwrap_or(0);
        let mut counts = [0; 3];
        let mut bytes = 0;
        for i in &self.results {
            let item = &c.items[*i];
            bytes += item.mb;
            counts[match item.status.as_str() {
                "Ready" => 0,
                "Review" => 1,
                _ => 2,
            }] += 1;
        }
        self.summary = estimate(bytes);
        self.counts = format!(
            "{} ready · {} review · {} blocked",
            counts[0], counts[1], counts[2]
        );
        self.scroll = true;
    }
    pub fn ui(&mut self, ui: &mut Ui, c: &Catalog, choices: &Choices) {
        let before = self.filters.clone();
        let max_w = ui.available_width();
        let f = &mut self.filters;
        ui.horizontal_wrapped(|ui| {
            if menu(
                ui,
                "All entries",
                125.,
                &mut f.group,
                [
                    "Multis",
                    "Single samples",
                    "FX & textures",
                    "Tuned percussion",
                    "Unmapped",
                ],
            ) {
                *f = Filters {
                    group: std::mem::take(&mut f.group),
                    ..Default::default()
                };
            }
            ui.add(
                egui::TextEdit::singleline(&mut f.query)
                    .hint_text("Find an instrument or library")
                    .desired_width((max_w - 440.).clamp(140., 300.))
                    .char_limit(200),
            );
            let active = [&f.library, &f.category, &f.status, &f.feature, &f.choice]
                .iter()
                .filter(|v| !v.is_empty())
                .count();
            let title = if active == 0 {
                "Filters".into()
            } else {
                format!("Filters ({active})")
            };
            ui.toggle_value(&mut self.advanced, title);
            if ui.button("Reset").clicked() {
                *f = Filters::default()
            }
        });
        if self.advanced {
            ui.horizontal_wrapped(|ui| {
                let group_items = c.items.iter().filter(|i| matches(&f.group, &i.group));
                let libs: BTreeSet<_> = group_items.clone().map(|i| i.library.as_str()).collect();
                if menu(ui, "All libraries", 140., &mut f.library, libs) {
                    f.category.clear();
                    f.feature.clear()
                }
                let filtered = group_items.filter(|i| matches(&f.library, &i.library));
                let categories: BTreeSet<_> =
                    filtered.clone().map(|i| i.category.as_str()).collect();
                let tags: BTreeSet<_> = filtered
                    .flat_map(|i| {
                        std::iter::once(i.format.as_str()).chain(i.tags.iter().map(String::as_str))
                    })
                    .collect();
                menu(ui, "All categories", 132., &mut f.category, categories);
                menu(
                    ui,
                    "All statuses",
                    115.,
                    &mut f.status,
                    ["Ready", "Review", "Blocked"],
                );
                menu(ui, "All features", 125., &mut f.feature, tags);
                menu(ui, "Any choice", 115., &mut f.choice, LABELS);
            });
        }
        if self.filters != before {
            self.refresh(c, choices)
        }
        ui.horizontal_wrapped(|ui| {
            let Some(index) = self.current() else {
                ui.label("No matches. Try a different search or reset filters.");
                return;
            };
            let item = &c.items[index];
            let width = (max_w - 250.).clamp(145., 450.);
            if ui
                .add_enabled(self.selected != 0, egui::Button::new("‹"))
                .on_hover_text("Previous instrument")
                .clicked()
            {
                self.selected -= 1;
                self.scroll = true
            }
            let combo = egui::ComboBox::from_id_salt("melodic-matches")
                .width(width)
                .height(320.)
                .truncate()
                .selected_text(format!("{} · {}", item.library, item.name))
                .show_ui(ui, |ui| {
                    ui.set_min_width(width - 18.);
                    for (i, &idx) in self.results.iter().enumerate() {
                        let o = &c.items[idx];
                        let row = ui.add(
                            egui::Button::selectable(
                                i == self.selected,
                                format!("{} · {}   /   {}", o.library, o.name, o.status),
                            )
                            .truncate(),
                        );
                        if self.scroll && i == self.selected {
                            row.scroll_to_me(Some(egui::Align::Center))
                        }
                        if row.clicked() {
                            self.selected = i
                        }
                        row.on_hover_text(describe(o, choices));
                    }
                    self.scroll = false;
                });
            if combo.inner.is_none() {
                self.scroll = true
            }
            if ui
                .add_enabled(
                    self.selected + 1 < self.results.len(),
                    egui::Button::new("›"),
                )
                .on_hover_text("Next instrument")
                .clicked()
            {
                self.selected += 1;
                self.scroll = true
            }
            ui.weak(format!(
                "{} / {} · {}",
                self.selected + 1,
                self.results.len(),
                self.summary
            ))
            .on_hover_text(&self.counts);
            if self.advanced {
                ui.weak(&self.counts);
            }
        });
    }
}
fn describe(o: &Item, choices: &Choices) -> String {
    format!(
        "{} · {} · {}\n{} · {} · {}",
        o.library,
        o.category,
        o.name,
        o.status,
        mark(choices, &o.id),
        estimate(o.mb)
    )
}
