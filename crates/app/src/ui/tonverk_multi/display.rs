use super::{read_asset, read_wave, MultiDraft, WaveInfo};
use crate::ui::{self, pianoroll::note_name};
use digi_protocol::tonverk_instrument::SampleSlot;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Ui};
use std::{io::Cursor, path::Path};

pub fn key_name(key: u8) -> String {
    format!("{} · {key}", note_name(key))
}

pub(super) fn keyboard(
    ui: &mut Ui,
    draft: &MultiDraft,
    selected: u8,
    gesture: &mut ui::audition::KeyGesture,
) -> Option<u8> {
    let width = ui.available_width();
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, 88.), egui::Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let white = width / 75.;
    let black = |n: u8| matches!(n % 12, 1 | 3 | 6 | 8 | 10);
    let mut hit = None;
    let mouse = response
        .interact_pointer_pos()
        .or_else(|| response.hover_pos());
    for is_black in [false, true] {
        let mut col = 0;
        for pitch in 0..=127u8 {
            let x = rect.left() + col as f32 * white;
            if !black(pitch) {
                col += 1;
            }
            if black(pitch) != is_black {
                continue;
            }
            let (left, right, bottom) = if is_black {
                (x - white * 0.32, x + white * 0.32, rect.top() + 48.)
            } else {
                (x, x + white - 0.75, rect.top() + 69.)
            };
            let key = Rect::from_min_max(egui::pos2(left, rect.top()), egui::pos2(right, bottom));
            // The narrow visual separator still belongs to the white key.
            let hit_box = if is_black {
                key
            } else {
                Rect::from_min_max(key.min, egui::pos2(x + white, bottom))
            };
            let hover = mouse.is_some_and(|p| hit_box.contains(p));
            if hover {
                hit = Some(pitch);
            }
            let root = draft.index(pitch).is_some();
            let covered = draft.nearest(pitch).contains(&selected);
            let color = if selected == pitch {
                ui::ACCENT
            } else if hover {
                ui::TRIG_GREEN
            } else if covered {
                ui::WARN_AMBER
            } else if is_black {
                Color32::from_rgb(24, 30, 36)
            } else if root {
                Color32::from_rgb(208, 225, 232)
            } else {
                Color32::from_rgb(124, 139, 148)
            };
            painter.rect_filled(key, 1., color);
            if root {
                painter.circle_filled(
                    egui::pos2(key.center().x, bottom - 6.),
                    (white * 0.19).min(2.8),
                    if pitch == selected {
                        ui::INSET_BG
                    } else if is_black {
                        ui::CYAN_TEXT
                    } else {
                        ui::CYAN_FILL
                    },
                );
            }
            if pitch % 12 == 0 {
                painter.text(
                    egui::pos2(x, rect.bottom() - 1.),
                    Align2::LEFT_BOTTOM,
                    note_name(pitch),
                    FontId::monospace(10.),
                    ui::TEXT_SECONDARY,
                );
            }
        }
    }
    let pressed = gesture.update(&response, hit);
    if let Some(key) = hit {
        let selection = draft.nearest(key);
        let label = match selection.as_slice() {
            [] => "Empty".into(),
            [one] => format!("Root {}", key_name(*one)),
            _ => format!("Tied roots {selection:?}"),
        };
        response.on_hover_text(format!(
            "{}   /   {label}   ·   Click or drag to audition",
            key_name(key)
        ));
    }
    pressed
}

pub struct Wave {
    pub info: WaveInfo,
    bins: Vec<(f32, f32)>,
}

impl Wave {
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = read_asset(path)?;
        let (info, offset) = read_wave(&mut Cursor::new(&bytes), bytes.len() as u64, true)?;
        Ok(Self::from_pcm(info, &bytes[offset as usize..]))
    }
    pub(super) fn from_pcm(info: WaveInfo, data: &[u8]) -> Self {
        let width = usize::from(info.bits / 8);
        let stride = width * usize::from(info.channels);
        let frames = info.frames as usize;
        let pcm = &data[..frames * stride];
        let bins = pcm
            .chunks(frames.div_ceil(800) * stride)
            .map(|chunk| {
                let (mut low, mut high) = (0f32, 0f32);
                for sample in chunk.chunks_exact(width) {
                    let mut le = [0; 4];
                    le[4 - width..].copy_from_slice(sample);
                    let x = i32::from_le_bytes(le) as f32 / 2147483648.;
                    low = low.min(x);
                    high = high.max(x);
                }
                (low, high)
            })
            .collect();
        Self { info, bins }
    }
    pub fn show(&self, ui: &mut Ui, slot: &SampleSlot) {
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 78.), egui::Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 4., ui::INSET_BG);
        let centre = rect.center().y;
        let frame = |name: &str, default: f32| {
            slot.extra
                .get(name)
                .and_then(|v| v.as_integer())
                .map_or(default, |x| x as f32 / self.info.frames as f32)
        };
        let start = frame("trim-start", 0.);
        let end = frame("trim-end", 1.);
        let span = |a: f32, b: f32| {
            Rect::from_min_max(
                Pos2::new(rect.left() + a * rect.width(), rect.top()),
                Pos2::new(rect.left() + b * rect.width(), rect.bottom()),
            )
        };
        let looping = slot
            .extra
            .get("loop-mode")
            .is_some_and(|mode| mode.as_str() != Some("Off"));
        if looping {
            let range = span(frame("loop-start", 0.), frame("loop-end", 1.));
            if range.is_positive() {
                p.rect_filled(range, 0., ui::CYAN_WASH);
                for x in [range.left(), range.right()] {
                    p.vline(x, rect.y_range(), (1., ui::ACCENT));
                }
            }
        }
        let step = rect.width() / self.bins.len() as f32;
        p.hline(rect.x_range(), centre, (1., ui::PANEL_BORDER));
        for (i, (lo, hi)) in self.bins.iter().enumerate() {
            let t = (i as f32 + 0.5) / self.bins.len() as f32;
            let col = if (start..=end).contains(&t) {
                ui::CYAN_TEXT
            } else {
                ui::TEXT_DIMMER
            };
            p.vline(
                rect.left() + t * rect.width(),
                centre - hi * 37.0..=centre - lo * 37.0,
                (step.max(1.), col),
            );
        }
        let info = &self.info;
        ui.weak(format!(
            "{:.2} s   ·   {} Hz   ·   {} bit   ·   {}   ·   {} frames",
            info.frames as f64 / info.sample_rate as f64,
            info.sample_rate,
            info.bits,
            if info.channels == 1 { "Mono" } else { "Stereo" },
            info.frames
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::audition::KeyGesture;

    #[test]
    fn audition_black_keys_win_and_a_glide_fires_once_per_key() {
        let ctx = egui::Context::default();
        let draft = MultiDraft::default();
        let mut gesture = KeyGesture::default();
        let mut frame = |x, y, pressed: Option<bool>| {
            let pos = egui::pos2(x, y);
            let mut events = vec![egui::Event::PointerMoved(pos)];
            if let Some(pressed) = pressed {
                events.push(egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let mut key = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(750., 120.))),
                    events,
                    ..Default::default()
                },
                |ui| key = keyboard(ui, &draft, 60, &mut gesture),
            );
            output.textures_delta.clear();
            key
        };
        assert_eq!(frame(359., 20., None), None);
        assert_eq!(frame(359., 20., Some(true)), Some(61));
        assert_eq!(frame(359., 20., None), None);
        assert_eq!(frame(355., 60., None), Some(60));
        assert_eq!(frame(355., 60., Some(false)), None);
        assert_eq!(frame(355., 60., Some(true)), Some(60));
    }
}
