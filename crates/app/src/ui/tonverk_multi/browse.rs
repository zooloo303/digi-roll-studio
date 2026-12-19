//! Inspect a source mapping without changing the session or selecting a device.
use super::{
    display::key_name,
    library::{Asset, Item, Library, Zone},
    monitor::{Monitor, Request},
};
use crate::ui;
use digi_protocol::tonverk_instrument::SampleSlot;
use eframe::egui::{self, Color32, Ui};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Browser {
    catalog: Library,
    instrument: Inspector,
}

pub(super) struct DraftRequest {
    pub root: PathBuf,
    pub path: PathBuf,
    pub name: String,
}

impl Browser {
    pub fn stop(&mut self) {
        self.instrument.monitor.stop();
    }
    pub fn ui(&mut self, ui: &mut Ui) -> Option<DraftRequest> {
        self.catalog.ui(ui);
        if let Some((item, assets, root)) = self.catalog.selected() {
            self.instrument.show(ui, item, assets, root)
        } else {
            self.stop();
            self.instrument.identity = None;
            None
        }
    }
}

struct Inspector {
    identity: Option<(String, PathBuf, String)>,
    monitor: Monitor,
    key: u8,
    velocity: u8,
    volume: u8,
    looping: bool,
    octave: u8,
    selected: Option<usize>,
    gesture: ui::audition::KeyGesture,
    search: String,
    only: bool,
}
impl Default for Inspector {
    fn default() -> Self {
        Self {
            identity: None,
            monitor: Monitor::default(),
            key: 60,
            velocity: 92,
            volume: 35,
            looping: true,
            octave: 4,
            selected: None,
            gesture: Default::default(),
            search: String::new(),
            only: false,
        }
    }
}

fn covers(z: &Zone, k: u8) -> bool {
    (z.lo..=z.hi).contains(&k)
}
fn matches(z: &Zone, k: u8, v: u8) -> bool {
    covers(z, k) && (z.lv..=z.hv).contains(&v)
}
fn start_note(rows: &[Zone], velocity: u8) -> Option<(usize, u8, u8)> {
    rows.iter()
        .enumerate()
        .map(|(i, z)| (i, 60u8.clamp(z.lo, z.hi), velocity.clamp(z.lv, z.hv)))
        .min_by_key(|(_, k, v)| (v.abs_diff(velocity), k.abs_diff(60)))
}

fn keyboard(
    ui: &mut Ui,
    rows: &[Zone],
    key: u8,
    velocity: u8,
    octave: &mut u8,
    gesture: &mut ui::audition::KeyGesture,
) -> Option<u8> {
    let width = ui.available_width().max(1.);
    let span = if width < 520. { 24u8 } else { 48 };
    let last = 11 - span / 12;
    *octave = (*octave).min(last);
    let mut play = None;
    let mut active = [false; 128];
    let mut roots = [false; 128];
    for z in rows.iter().filter(|z| (z.lv..=z.hv).contains(&velocity)) {
        active[z.lo as usize..=z.hi as usize].fill(true);
        roots[z.root as usize] = true;
    }
    let (strip, response) = ui.allocate_exact_size(egui::vec2(width, 16.), egui::Sense::click());
    if let Some(p) = response
        .interact_pointer_pos()
        .filter(|_| response.clicked())
    {
        let k = (((p.x - strip.left()) / width) * 128.).clamp(0., 127.) as u8;
        *octave = (k / 12).saturating_sub(span / 24 - 1).min(last);
        play = Some(k)
    }
    let start = *octave * 12;
    let end = (start + span).min(128);
    let painter = ui.painter_at(strip);
    for n in 0..128u8 {
        let x = strip.left() + width * (f32::from(n) + 0.5) / 128.;
        let color = if n == key {
            ui::ACCENT
        } else if !active[n as usize] {
            ui::INSET_BG
        } else if roots[n as usize] {
            ui::CYAN_TEXT
        } else {
            ui::TEXT_SECONDARY
        };
        painter.vline(x, strip.y_range(), ((width / 128. - 0.5).max(1.), color));
    }
    let x = |n| strip.left() + width * f32::from(n) / 128.;
    painter.rect_stroke(
        egui::Rect::from_x_y_ranges(x(start)..=x(end), strip.y_range()),
        1.,
        (1.5, ui::ACCENT),
        egui::StrokeKind::Inside,
    );
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 85.), egui::Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let black = |n: u8| matches!(n % 12, 1 | 3 | 6 | 8 | 10);
    let w = width / (start..end).filter(|&k| !black(k)).count() as f32;
    let pointer = r.interact_pointer_pos().or_else(|| r.hover_pos());
    let mut hit = None;
    for dark in [false, true] {
        let mut x = rect.left();
        for k in start..end {
            let is_black = black(k);
            let left = if is_black { x - w * 0.32 } else { x };
            if !is_black {
                x += w
            }
            if dark != is_black {
                continue;
            }
            let key_rect = egui::Rect::from_min_size(
                egui::pos2(left, rect.top()),
                egui::vec2(
                    if dark { w * 0.64 } else { w },
                    if dark { 45. } else { 70. },
                ),
            );
            if pointer.is_some_and(|pos| key_rect.contains(pos)) {
                hit = Some(k)
            }
            let base = match (dark, active[k as usize]) {
                (true, true) => Color32::from_rgb(22, 32, 39),
                (false, true) => Color32::from_rgb(216, 232, 233),
                (true, false) => Color32::from_gray(54),
                (false, false) => Color32::from_gray(112),
            };
            let color = if key == k {
                ui::ACCENT
            } else if hit == Some(k) {
                ui::TRIG_GREEN
            } else {
                base
            };
            painter.rect_filled(key_rect.shrink2(egui::vec2(0.5, 0.)), 2., color);
            if roots[k as usize] {
                painter.circle_filled(
                    key_rect.center_bottom() - egui::vec2(0., 7.),
                    2.,
                    if dark { ui::CYAN_TEXT } else { ui::CYAN_FILL },
                );
            }
            if k % 12 == 0 {
                painter.text(
                    key_rect.left_bottom(),
                    egui::Align2::LEFT_TOP,
                    ui::pianoroll::note_name(k),
                    egui::FontId::monospace(11.),
                    ui::TEXT_SECONDARY,
                );
            }
        }
    }
    if let Some(n) = gesture.update(&r, hit) {
        r.request_focus();
        play = Some(n);
    }
    if r.has_focus() {
        use egui::Key::*;
        let keys = [A, W, S, E, D, F, T, G, Y, H, U, J, K];
        if let Some(i) = ui.input(|s| {
            keys.iter()
                .position(|k| s.modifiers.is_none() && s.key_pressed(*k))
        }) {
            let base = start + if span == 48 { 12 } else { 0 };
            if base + (i as u8) < 128 {
                play = Some(base + i as u8)
            }
        }
    }
    if let Some(k) = hit {
        r.on_hover_text(format!("{}   ·   Click or drag to play", key_name(k)));
    }
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(*octave > 0, egui::Button::new("− Oct"))
            .clicked()
        {
            *octave -= 1;
        }
        if ui
            .add_enabled(*octave < last, egui::Button::new("+ Oct"))
            .clicked()
        {
            *octave += 1;
        }
        ui.weak("Click keys, then play A W S E D F T G Y H U J K. Dots mark roots.");
    });
    play
}

impl Inspector {
    fn show(
        &mut self,
        ui: &mut Ui,
        x: &Item,
        assets: &[Asset],
        root: &Path,
    ) -> Option<DraftRequest> {
        let raw = x.format == "WAV";
        let rows = &x.zones;
        let mut refresh = false;
        let mut play = false;
        let mut draft = None;
        if self
            .identity
            .as_ref()
            .is_none_or(|(id, path, src)| id != &x.id || path != root || src != &x.path)
            || self.selected.is_some_and(|i| i >= rows.len())
        {
            self.identity = Some((x.id.clone(), root.to_owned(), x.path.clone()));
            self.search.clear();
            self.only = false;
            self.gesture = Default::default();
            self.selected = start_note(rows, self.velocity).map(|(i, k, v)| {
                self.key = k;
                self.velocity = v;
                i
            });
            self.octave = (self.key / 12).saturating_sub(u8::from(ui.available_width() >= 520.));
            refresh = true;
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.heading(&x.name);
            ui.weak(format!(
                "{} / {}   ·   {} WAVs   ·   {:.1} MB",
                x.library,
                x.category,
                x.samples,
                x.mb as f64 / 1e6
            ));
            ui.colored_label(
                match x.status.as_str() {
                    "Ready" => ui::TRIG_GREEN,
                    "Blocked" => ui::ACCENT,
                    _ => ui::WARN_AMBER,
                },
                &x.status,
            );
            if x.format == "SFZ"
                && x.status == "Ready"
                && ui
                    .button("Review in editor…")
                    .on_hover_text("Recheck the original SFZ and WAVs before opening a draft")
                    .clicked()
            {
                draft = Some(DraftRequest {
                    root: root.to_owned(),
                    path: root.join(&x.path),
                    name: x.name.clone(),
                });
            }
        });
        if !x.tags.is_empty() {
            ui.weak(x.tags.join("  ·  "));
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(if raw {
                    "Play WAV".to_owned()
                } else {
                    format!("Play {}", key_name(self.key))
                })
                .clicked()
            {
                play = true;
            }
            if ui.button("Stop").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.monitor.stop()
            }
            if !raw
                && ui
                    .add(egui::Slider::new(&mut self.velocity, 1..=127).text("Velocity"))
                    .changed()
            {
                self.selected = rows
                    .iter()
                    .position(|z| matches(z, self.key, self.velocity));
                refresh = true;
                play = self.monitor.active();
            }
            if ui
                .add(egui::Slider::new(&mut self.volume, 0..=100).text("Volume"))
                .changed()
            {
                play = self.monitor.active()
            }
            if !raw && ui.checkbox(&mut self.looping, "Loop").changed() {
                play = self.monitor.active()
            }
        });
        if !raw {
            if let Some(k) = keyboard(
                ui,
                rows,
                self.key,
                self.velocity,
                &mut self.octave,
                &mut self.gesture,
            ) {
                self.key = k;
                self.selected = rows.iter().position(|z| matches(z, k, self.velocity));
                play = true;
            }
            let layers = rows.iter().enumerate().filter(|(_, z)| covers(z, self.key));
            if layers.clone().nth(1).is_some() {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Layers");
                    for (i, z) in layers {
                        if ui
                            .selectable_label(
                                self.selected == Some(i),
                                format!("{}–{}", z.lv, z.hv),
                            )
                            .on_hover_text(&assets[z.asset].path)
                            .clicked()
                        {
                            self.selected = Some(i);
                            self.velocity = z.lv.midpoint(z.hv);
                            play = true;
                        }
                    }
                });
            }
        }
        if play || refresh {
            self.monitor.stop();
            self.monitor.wave = None;
            self.monitor.error = None;
            if let Some(i) = self.selected {
                let zone = rows[i];
                self.monitor.request(Request {
                    root: root.to_owned(),
                    asset: assets[zone.asset].clone(),
                    zone,
                    key: self.key,
                    volume: self.volume,
                    looping: self.looping,
                    play,
                });
            }
        }
        self.monitor.poll(ui);
        if let Some(i) = self.selected {
            let z = rows[i];
            let a = &assets[z.asset];
            ui.horizontal_wrapped(|ui| {
                ui.strong(a.path.rsplit('/').next().unwrap_or(&a.path))
                    .on_hover_text(&a.path);
                ui.weak(format!(
                    "{:.2} s   ·   {} Hz   ·   {} bit   ·   {} ch",
                    a.frames as f64 / f64::from(a.rate),
                    a.rate,
                    a.bits,
                    a.channels
                ));
            });
            if let Some(w) = &self.monitor.wave {
                let mut slot = SampleSlot::new(String::new());
                for (k, v) in [
                    ("trim-start", z.start),
                    ("trim-end", z.end),
                    ("loop-start", z.loop_start),
                    ("loop-end", z.loop_end),
                ] {
                    if v != 0 {
                        slot.extra.insert(k.into(), (v.min(a.frames) as i64).into());
                    }
                }
                if z.loop_end > z.loop_start {
                    slot.extra.insert("loop-mode".into(), "Forward".into());
                }
                w.show(ui, &slot);
            } else if self.monitor.active() {
                ui.spinner();
            }
            if !raw {
                ui.label(format!(
                    "Root {}    Keys {}–{}    Velocity {}–{}    Tuning {} ct    Trim {}–{}",
                    key_name(z.root),
                    z.lo,
                    z.hi,
                    z.lv,
                    z.hv,
                    z.tune,
                    z.start,
                    if z.end == 0 { a.frames } else { z.end }
                ));
                if z.loop_end > 0 {
                    ui.colored_label(
                        ui::CYAN_TEXT,
                        format!(
                            "Loop {}–{} frames   ·   {:.1} ms   ·   Source crossfade {}",
                            z.loop_start,
                            z.loop_end,
                            z.loop_end.saturating_sub(z.loop_start) as f64 * 1000.
                                / f64::from(a.rate),
                            z.crossfade
                        ),
                    );
                }
            }
        } else {
            ui.weak("No assignment at this key and velocity.");
        }
        if let Some(err) = &self.monitor.error {
            ui.colored_label(ui::WARN_AMBER, err);
        }
        if let Some(first) = x.why.first() {
            ui.label(first);
        }
        if let Some(other) = &x.alt {
            let title = if other.1.is_empty() {
                "EXS mapping matched"
            } else {
                "Compare SFZ and EXS"
            };
            ui.collapsing(title, |ui| {
                ui.weak(&other.0);
                if other.1.is_empty() {
                    ui.label(format!("{} matching sample, root, key and velocity assignments. Loops and sound settings may differ.", other.2));
                } else {
                    for (format, (count, examples)) in [("SFZ", &other.3), ("EXS", &other.4)] {
                        ui.strong(format!("{format} · {count} differing assignments"));
                        for (name, root, lo, hi, lv, hv) in examples.iter().take(12) {
                            ui.label(format!("{name} · root {root} · keys {lo}–{hi} · velocity {lv}–{hv}"));
                        }
                    }
                }
            });
        }
        ui.collapsing("Mapping details and preview limits", |ui| {
            if !x.omit.is_empty() {
                ui.label(format!("Importer omits {}", x.omit.keys().cloned().collect::<Vec<_>>().join(", ")));
            }
            for note in x.why.iter().skip(1) { ui.label(note); }
            if !x.error.is_empty() { ui.colored_label(ui::WARN_AMBER, &x.error); }
            ui.label(&x.path);
            ui.weak("Single-zone preview up to 30 seconds. Velocity selects a layer. Mix levels, pan, loop crossfades, effects, envelopes, stacks and automatic round robin are omitted. Original WAVs stay unchanged.");
        });
        let mut pick = None;
        ui.collapsing(format!("Sample assignments ({})", rows.len()), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Find sample")
                        .desired_width(170.),
                );
                if !raw {
                    ui.checkbox(&mut self.only, "Selected key only");
                }
            });
            let q = self.search.to_lowercase();
            let list: Vec<_> = rows
                .iter()
                .enumerate()
                .filter(|(_, z)| {
                    (!self.only || covers(z, self.key))
                        && assets[z.asset].path.to_lowercase().contains(&q)
                })
                .collect();
            egui::ScrollArea::both()
                .id_salt(("melodic-regions", &x.id))
                .max_height(250.)
                .show_rows(ui, 27., list.len(), |ui, range| {
                    for n in range {
                        let (i, z) = list[n];
                        let a = &assets[z.asset];
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(self.selected == Some(i), "Play")
                                .clicked()
                            {
                                pick = Some(i);
                            }
                            ui.label(a.path.rsplit('/').next().unwrap_or(&a.path))
                                .on_hover_text(&a.path);
                            if !raw {
                                ui.monospace(format!(
                                    "{}–{}   root {}   vel {}–{}   {} ct   {} dB   pan {}   seq {}",
                                    z.lo, z.hi, z.root, z.lv, z.hv, z.tune, z.db, z.pan, z.seq
                                ));
                            }
                        });
                    }
                });
        });
        if let Some(i) = pick {
            let z = rows[i];
            self.selected = Some(i);
            if !self.only {
                self.key = z.root.clamp(z.lo, z.hi);
                self.octave =
                    (self.key / 12).saturating_sub(u8::from(ui.available_width() >= 520.));
            }
            self.velocity = self.velocity.clamp(z.lv, z.hv);
            self.monitor.request(Request {
                root: root.to_owned(),
                asset: assets[z.asset].clone(),
                zone: z,
                key: self.key,
                volume: self.volume,
                looping: self.looping,
                play: true,
            });
            ui.ctx().request_repaint();
        }
        draft
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_selection_tracks_velocity_and_range() {
        let zones: Vec<Zone> = serde_json::from_str(
            "[[0,24,60,48,1,57,0,20,0,0,0,0,0,0,0,0,1],[1,24,60,48,58,127,0,20,0,0,0,0,0,0,0,0,1]]",
        )
        .unwrap();
        assert_eq!(start_note(&zones, 92), Some((1, 60, 92)));
        assert!(matches(&zones[0], 60, 57));
        assert!(!matches(&zones[0], 60, 58));
        assert!(!matches(&zones[1], 61, 92));
    }
    #[test]
    fn keyboard_reaches_highest_note_without_overflow() {
        for width in [320., 640., 1120.] {
            let ctx = egui::Context::default();
            let mut octave = 10;
            let mut gesture = ui::audition::KeyGesture::default();
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 600.),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(raw, |ui| {
                keyboard(ui, &[], 127, 127, &mut octave, &mut gesture);
                assert!(ui.min_rect().width() <= width);
            });
            output.textures_delta.clear();
        }
    }
}
