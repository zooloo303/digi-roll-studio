//! Sixteen steps per page. Each row addresses either a physical track
//! or one of the selected Tonverk parent's eight child lanes.
//!
//! A cell groups note starts in [step, step + 1), including chords and off-grid
//! imports. Switching views never quantises them. Toggle/erase removes that
//! cell's notes only, leaving p-locks intact just as Piano Roll deletion does.
//! Shift-click selects the cell's notes for the shared Edit panel. Drag painting
//! fixes its add/erase intent at the first cell, so revisiting a cell is harmless.

use std::collections::HashMap;
use std::sync::Arc;

use digi_core::device::{DeviceId, TONVERK};
use digi_core::edit_ops::{duplicate_bar_blocker, duplicate_last_bar_up_to, nudge_velocities};
use digi_core::lanes::{CHILDREN, TRIGGER_PITCHES};
use digi_core::{LaneAddress, LaneKind, Note, PatternRef, Session, Track};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use super::pianoroll::{note_name, PianoRoll, KEY_W};
use super::plocklane::{self, PLockStrip};
use super::tracks::{self, Selection};
use super::triglane::{self, Cols, TrigLane};

const PAGE: usize = 16;
const GUTTER: f32 = 188.0;
const ROW_H: f32 = 30.0;
const RULER_H: f32 = 23.0;
const VELOCITY_H: f32 = 52.0;
const MIN_WIDTH: f32 = GUTTER + 16.0 * 22.0;

#[derive(Clone, Copy)]
struct Paint {
    row: usize,
    last: usize,
    add: bool,
}

struct VelocityDrag {
    row: usize,
    anchor: Pos2,
    cell_ids: Vec<u32>,
    items: Vec<(u32, u8)>,
    active: bool,
}

#[cfg(test)]
mod tests {
    // This editor has no JS oracle. Assertions come from the shared model's
    // invariants and real pointer/key events through egui, not a second editor.
    use super::*;
    use digi_core::history::{Content, History};
    use digi_core::{two_box_session, PLockLane, TrackScale};

    struct Harness {
        ctx: egui::Context,
        drums: DrumSequencer,
        session: Session,
        selection: Selection,
        roll: PianoRoll,
        history: History,
        position: Option<f64>,
        duplicate_button: Option<Pos2>,
        swing_button: Option<Pos2>,
    }

    impl Harness {
        fn new() -> Self {
            let mut this = Self {
                ctx: egui::Context::default(),
                drums: DrumSequencer::default(),
                session: two_box_session(),
                selection: Selection::default(),
                roll: PianoRoll::default(),
                history: History::default(),
                position: None,
                duplicate_button: None,
                swing_button: None,
            };
            this.frame(vec![], egui::Modifiers::NONE);
            this
        }

        fn frame(&mut self, events: Vec<egui::Event>, modifiers: egui::Modifiers) -> bool {
            let mut all_events = vec![egui::Event::ModifiersChanged(modifiers)];
            all_events.extend(events);
            let before = (!self.history.is_open()).then(|| Content::of(&self.session));
            let mut changed = false;
            let mut output = self.ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0))),
                    events: all_events,
                    ..Default::default()
                },
                |ui| {
                    changed = self.drums.ui(
                        ui,
                        &mut self.session,
                        &mut self.selection,
                        &mut self.roll,
                        self.position,
                        false,
                    );
                },
            );
            output.textures_delta.clear();
            self.swing_button = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == "50" => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            });
            self.duplicate_button = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == "Duplicate bar" => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            });
            if changed {
                if let Some(before) = before {
                    self.history.begin(before);
                }
            }
            if !self.ctx.input(|i| i.pointer.any_down()) {
                self.history.commit(&self.session);
            }
            changed
        }

        fn cell(&self, row: usize, col: usize) -> Pos2 {
            let rect = self
                .ctx
                .read_response(egui::Id::new("digi-drum-grid"))
                .unwrap()
                .rect;
            Pos2::new(
                rect.left() + (col as f32 + 0.5) * rect.width() / 16.0,
                rect.top() + (row as f32 + 0.5) * ROW_H,
            )
        }

        fn button(&mut self, pos: Pos2, pressed: bool, secondary: bool, shift: bool) -> bool {
            let modifiers = if shift {
                egui::Modifiers::SHIFT
            } else {
                egui::Modifiers::NONE
            };
            self.frame(
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        pressed,
                        modifiers,
                        button: if secondary {
                            egui::PointerButton::Secondary
                        } else {
                            egui::PointerButton::Primary
                        },
                    },
                ],
                modifiers,
            )
        }

        fn click(&mut self, row: usize, col: usize, shift: bool) {
            let pos = self.cell(row, col);
            self.button(pos, true, false, shift);
            self.button(pos, false, false, shift);
        }

        fn track(&self) -> &Track {
            tracks::track(&self.session, self.selection).unwrap()
        }
    }

    #[test]
    fn click_edits_shared_track_and_undo_redo_restore_it() {
        let mut h = Harness::new();
        h.click(1, 4, false);
        assert_eq!(h.selection.track, 1);
        assert_eq!(h.track().notes.len(), 1);
        assert_eq!(h.track().notes[0].step, 4.0);
        assert_eq!(h.roll.selection(), vec![h.track().notes[0].id]);
        assert!(h.history.undo(&mut h.session));
        assert!(h.track().notes.is_empty());
        assert!(h.history.redo(&mut h.session));
        assert_eq!(h.track().notes[0].step, 4.0);
        h.click(1, 4, false);
        assert!(h.track().notes.is_empty());
        assert!(tracks::track(
            &h.session,
            Selection {
                device: 1,
                track: 1
            }
        )
        .unwrap()
        .notes
        .is_empty());
    }

    #[test]
    fn playback_clicks_toggle_once_even_when_press_and_release_share_a_frame() {
        let mut h = Harness::new();
        h.position = Some(2.0);
        h.click(0, 4, false);
        assert_eq!(
            h.track().notes.len(),
            1,
            "ordinary playback click adds once"
        );
        let pos = h.cell(0, 4);
        h.position = Some(3.0);
        let tap = |button| {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        assert!(h.frame(tap(egui::PointerButton::Primary), egui::Modifiers::NONE));
        assert!(
            h.track().notes.is_empty(),
            "quick click removes during playback"
        );
        h.position = Some(4.0);
        assert!(h.frame(tap(egui::PointerButton::Primary), egui::Modifiers::NONE));
        assert_eq!(h.track().notes.len(), 1, "quick click adds during playback");
        assert!(!h.frame(vec![], egui::Modifiers::NONE));
        assert_eq!(h.track().notes.len(), 1, "repaint must not toggle again");
        assert!(!h.frame(tap(egui::PointerButton::Secondary), egui::Modifiers::NONE));
        assert_eq!(h.track().notes.len(), 1, "right-click is reserved");
        assert!(h.frame(tap(egui::PointerButton::Primary), egui::Modifiers::NONE));
        assert!(!h.frame(tap(egui::PointerButton::Secondary), egui::Modifiers::NONE));
        assert!(h.track().notes.is_empty(), "right-click never edits");
        assert!(h.history.undo(&mut h.session));
        assert_eq!(h.track().notes.len(), 1, "one click is one undo step");
    }

    #[test]
    fn only_left_click_toggles_and_other_buttons_cannot_paint() {
        for position in [None, Some(3.0)] {
            let mut h = Harness::new();
            h.position = position;
            let start = h.cell(1, 4);
            let end = h.cell(1, 7);
            for button in [
                egui::PointerButton::Secondary,
                egui::PointerButton::Middle,
                egui::PointerButton::Extra1,
                egui::PointerButton::Extra2,
            ] {
                let press = |pos, pressed| egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                assert!(!h.frame(
                    vec![egui::Event::PointerMoved(start), press(start, true)],
                    egui::Modifiers::NONE
                ));
                assert!(!h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE));
                assert!(!h.frame(vec![press(end, false)], egui::Modifiers::NONE));
                assert!(!h.frame(
                    vec![
                        egui::Event::PointerMoved(start),
                        press(start, true),
                        press(start, false),
                    ],
                    egui::Modifiers::NONE
                ));
                assert_eq!(h.selection.track, 0, "ignored buttons do not select tracks");
                assert!(h.track().notes.is_empty());
                assert!(!h.history.undo(&mut h.session));
            }
            h.click(1, 4, false);
            assert_eq!(h.track().notes.len(), 1, "left-click adds");
            h.click(1, 4, false);
            assert!(h.track().notes.is_empty(), "left-click removes");
        }
    }

    #[test]
    fn a_quick_click_at_a_follow_boundary_edits_the_page_that_was_visible() {
        let mut h = Harness::new();
        tracks::track_mut(&mut h.session, h.selection)
            .unwrap()
            .length_steps = 64;
        h.drums.follow = true;
        h.position = Some(15.9);
        h.frame(vec![], egui::Modifiers::NONE);
        assert_eq!(h.drums.page, 0);
        let pos = h.cell(0, 4);
        h.position = Some(16.1);
        assert!(h.frame(
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE
                },
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE
                },
            ],
            egui::Modifiers::NONE
        ));
        assert_eq!(h.track().notes[0].step, 4.0);
        assert_eq!(h.drums.page, 0);
        h.frame(vec![], egui::Modifiers::NONE);
        assert_eq!(h.drums.page, 1, "Follow resumes after the gesture");
    }

    #[test]
    fn fast_drag_paints_intervening_steps_once_as_one_undo() {
        let mut h = Harness::new();
        let start = h.cell(0, 0);
        let end = h.cell(0, 7);
        h.button(start, true, false, false);
        h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
        h.frame(
            vec![egui::Event::PointerMoved(start)],
            egui::Modifiers::NONE,
        );
        h.button(start, false, false, false);
        assert_eq!(h.track().notes.len(), 8);
        assert!(h.history.undo(&mut h.session));
        assert!(h.track().notes.is_empty());
        assert!(!h.history.undo(&mut h.session));
    }

    #[test]
    fn left_drag_erases_without_crossing_track_lengths() {
        let mut h = Harness::new();
        h.click(0, 2, false);
        h.click(0, 4, false);
        let start = h.cell(0, 2);
        let end = h.cell(0, 5);
        h.button(start, true, false, false);
        h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
        h.button(end, false, false, false);
        assert!(h.track().notes.is_empty());
        tracks::track_mut(&mut h.session, h.selection)
            .unwrap()
            .length_steps = 5;
        h.click(0, 5, false);
        assert!(h.track().notes.is_empty());
        h.click(0, 4, false);
        assert_eq!(h.track().notes[0].step, 4.0);
    }

    #[test]
    fn shift_click_keeps_chords_offsets_and_locks_then_delete_is_scoped() {
        let mut h = Harness::new();
        let mut chord = vec![
            Note::new(3.0, 36, 2.0, 90, -0.125),
            Note::new(3.0, 43, 1.0, 65, -0.125),
            Note::new(3.5, 47, 0.5, 50, 0.0),
        ];
        chord[0].prob = Some(75);
        let t = tracks::track_mut(&mut h.session, h.selection).unwrap();
        t.notes = chord.clone();
        t.notes.push(Note::new(8.0, 60, 1.0, 100, 0.0));
        t.plocks.push(
            PLockLane::new(
                Some("filter.cutoff".into()),
                None,
                Some("DT2".into()),
                false,
                vec![None, None, None, Some(64)],
            )
            .unwrap(),
        );
        let locks = t.plocks.clone();
        h.click(0, 3, true);
        assert_eq!(&h.track().notes[..3], chord.as_slice());
        assert_eq!(h.roll.selection().len(), 3);
        h.frame(
            vec![egui::Event::Key {
                key: egui::Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            egui::Modifiers::NONE,
        );
        assert_eq!(h.track().notes.len(), 1);
        assert_eq!(h.track().notes[0].step, 8.0);
        assert_eq!(h.track().plocks, locks);
    }

    #[test]
    fn shift_drag_velocity_preserves_group_timing_and_undo_during_playback() {
        let mut h = Harness::new();
        h.position = Some(2.0);
        let notes = vec![
            Note::new(3.0, 36, 2.0, 90, -0.125),
            Note::new(3.5, 43, 1.0, 65, 0.0),
            Note::new(8.0, 60, 1.0, 120, 0.0),
            Note::new(10.0, 62, 1.0, 40, 0.0),
        ];
        tracks::track_mut(&mut h.session, h.selection)
            .unwrap()
            .notes = notes.clone();
        h.roll.select(notes[..3].iter().map(|n| n.id));
        let selected = h.roll.selection();
        let start = h.cell(0, 3);
        h.button(start, true, false, true);
        assert_eq!(
            h.roll.selection(),
            selected,
            "selection waits for click or drag"
        );
        let up = start - Vec2::new(0.0, 20.0);
        assert!(h.frame(vec![egui::Event::PointerMoved(up)], egui::Modifiers::SHIFT));
        assert_eq!(
            h.track()
                .notes
                .iter()
                .map(|n| n.velocity)
                .collect::<Vec<_>>(),
            vec![110, 85, 127, 40]
        );
        // Repeated frames use the starting values, never accumulating delta.
        assert!(!h.frame(vec![], egui::Modifiers::SHIFT));
        let down = start + Vec2::new(0.0, 100.0);
        assert!(h.frame(vec![egui::Event::PointerMoved(down)], egui::Modifiers::NONE));
        assert_eq!(
            h.track()
                .notes
                .iter()
                .map(|n| n.velocity)
                .collect::<Vec<_>>(),
            vec![1, 1, 20, 40]
        );
        h.button(down, false, false, false);
        assert_eq!(
            h.roll.selection(),
            selected,
            "drag must not toggle selection on release"
        );
        assert_eq!(h.roll.default_velocity(), 1);
        for (before, after) in notes.iter().zip(&h.track().notes) {
            assert_eq!(
                (before.step, before.pitch, before.len, before.micro),
                (after.step, after.pitch, after.len, after.micro)
            );
        }
        assert!(h.history.undo(&mut h.session));
        assert_eq!(h.track().notes, notes);
        assert!(!h.history.undo(&mut h.session), "whole drag is one undo");
    }

    #[test]
    fn shift_drag_on_unselected_cell_and_empty_space_is_scoped() {
        let mut h = Harness::new();
        h.click(0, 3, false);
        h.click(0, 8, false);
        let start = h.cell(0, 3);
        h.button(start, true, false, true);
        let end = start - Vec2::new(0.0, 10.0);
        h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::SHIFT);
        h.button(end, false, false, true);
        assert_eq!(
            h.track()
                .notes
                .iter()
                .map(|n| n.velocity)
                .collect::<Vec<_>>(),
            vec![110, 100]
        );
        let before = Content::of(&h.session);
        let empty = h.cell(0, 1);
        h.button(empty, true, false, true);
        h.frame(
            vec![egui::Event::PointerMoved(start)],
            egui::Modifiers::SHIFT,
        );
        h.button(start, false, false, true);
        assert_eq!(
            Content::of(&h.session),
            before,
            "starting on empty does not paint or change velocity"
        );
    }

    #[test]
    fn switching_device_cancels_pending_velocity_drag() {
        let mut h = Harness::new();
        h.click(0, 3, false);
        let start = h.cell(0, 3);
        h.button(start, true, false, true);
        h.selection.device = 1;
        assert!(!h.frame(
            vec![egui::Event::PointerMoved(start + Vec2::new(0.0, 30.0))],
            egui::Modifiers::SHIFT
        ));
        assert!(h.drums.velocity_drag.is_none());
        assert!(h.track().notes.is_empty());
    }

    fn nested_grid() -> Harness {
        let mut h = Harness::new();
        h.session
            .add_device(digi_core::Device::new("TV", &digi_core::device::TONVERK, 2));
        h.selection.device = 2;
        for parent in [0, 7] {
            h.selection.track = parent;
            let t = tracks::track_mut(&mut h.session, h.selection).unwrap();
            t.length_steps = if parent == 7 { 256 } else { 32 };
            t.tonverk = Some(Box::new(digi_core::TonverkTrack::subtracks(Some(0))));
        }
        h.frame(vec![], egui::Modifiers::NONE);
        // read_response first reports the preceding device's sixteen-row grid.
        h.frame(vec![], egui::Modifiers::NONE);
        h
    }

    #[test]
    fn swing_drag_edits_only_the_pattern_even_on_an_unassigned_tv_track() {
        for track in [7, 1] {
            let mut h = nested_grid();
            h.selection.track = track;
            h.frame(vec![], egui::Modifiers::NONE);
            let before = h.session.clone();
            let start = h.swing_button.expect("Tonverk pattern swing");
            let end = start + Vec2::new(40.0, 0.0);
            h.button(start, true, false, false);
            assert!(h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE));
            h.button(end, false, false, false);
            let mut expected = before.clone();
            expected.devices[2].pattern_mut(0).unwrap().swing = 60;
            assert_eq!(h.session, expected);
            assert!(h.history.undo(&mut h.session));
            assert_eq!(h.session, before);
            assert!(h.history.redo(&mut h.session));
            assert_eq!(h.session, expected);
        }
    }

    #[test]
    fn audition_only_on_explicit_enabled_labels_and_repeated_clicks() {
        for mut h in [Harness::new(), nested_grid()] {
            let saved = h.session.clone();
            let nested = h.selection.device == 2;
            let mut pos = h.cell(2, 0);
            pos.x = h.ctx.read_response(egui::Id::new("digi-drum-grid")).unwrap().rect.left() - 140.;
            h.drums.pitches.insert((h.session.devices[h.selection.device].id, 2), 77);
            for enabled in [false, true, true, false] {
                h.drums.audition_enabled = enabled;
                assert!(!h.button(pos, true, false, false));
                assert_eq!(h.drums.audition, None);
                assert!(!h.button(pos, false, false, false));
                let pitch = if nested { TRIGGER_PITCHES[2] } else { 77 };
                assert_eq!(h.drums.audition, enabled.then_some(pitch));
                assert_eq!(h.session, saved);
            }
            h.drums.audition_enabled = true;
            h.click(2, 0, false);
            assert_eq!(h.drums.audition, None);
        }
    }

    #[test]
    fn delete_in_the_drum_grid_only_removes_selected_hits() {
        let mut h = nested_grid();
        h.click(1, 2, false);
        h.click(0, 2, false);
        h.click(0, 3, false);
        assert_eq!(h.roll.selection().len(), 1);
        assert!(h.frame(
            vec![egui::Event::Key {
                key: egui::Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            egui::Modifiers::NONE,
        ));
        let rows = h.track().children().unwrap();
        assert_eq!(h.track().note_count(), 2);
        assert_eq!(rows[0].notes[0].step, 2.0);
        assert_eq!(rows[1].notes[0].step, 2.0);
    }

    #[test]
    fn nested_grid_keeps_parent_focus_and_edits_only_the_addressed_child() {
        let mut h = nested_grid();
        assert_eq!(page_count(&h.session, h.selection), 16);
        for (child, step) in [(0, 127), (3, 128), (6, 254), (7, 255)] {
            h.drums.page = step / PAGE;
            h.frame(vec![], egui::Modifiers::NONE);
            h.click(child, step % PAGE, false);
            assert_eq!(h.selection.track, 7);
            assert_eq!(h.drums.child, child);
            let n = &h.track().children().unwrap()[child].notes[0];
            assert_eq!((n.pitch, n.step), (TRIGGER_PITCHES[child], step as f64));
            assert_eq!(h.roll.selection(), vec![n.id]);
        }
        assert!(h.track().notes.is_empty());
        assert!(h.history.undo(&mut h.session));
        assert_eq!(h.track().note_count(), 3);
        assert!(h.history.redo(&mut h.session));
        assert_eq!(h.track().note_count(), 4);
        h.selection.track = 0;
        h.frame(vec![], egui::Modifiers::NONE);
        assert!(h.roll.selection().is_empty());
        assert_eq!(h.drums.page, 0);
        assert_eq!(page_count(&h.session, h.selection), 2);
        h.click(3, 0, false);
        assert_eq!(h.track().note_count(), 1);
        assert_eq!(h.track().children().unwrap()[3].notes[0].pitch, 65);
        h.selection.track = 7;
        assert_eq!(h.track().note_count(), 4);
        assert!(h.session.validate().is_ok());
    }

    #[test]
    fn duplicate_bar_button_extends_the_visible_drum_parent_in_one_gesture() {
        let mut h = nested_grid();
        h.selection.track = 0;
        h.frame(vec![], egui::Modifiers::NONE);
        h.drums.page = 1;
        h.frame(vec![], egui::Modifiers::NONE);
        h.click(2, 15, false);
        h.click(5, 15, false);
        let before = h.session.clone();
        let pos = h.duplicate_button.expect("visible Duplicate bar button");
        h.button(pos, true, false, false);
        assert!(h.button(pos, false, false, false));
        assert_eq!(h.track().length_steps, 48);
        for i in [2, 5] {
            assert_eq!(h.track().children().unwrap()[i].notes[1].step, 47.0);
        }
        assert!(h.history.undo(&mut h.session));
        assert_eq!(h.session, before);
    }

    #[test]
    fn child_mute_solo_and_brush_are_scoped_to_the_visible_parent() {
        let mut h = nested_grid();
        let start = h.cell(2, 0);
        let grid = h
            .ctx
            .read_response(egui::Id::new("digi-drum-grid"))
            .unwrap()
            .rect;
        assert_eq!(grid.height(), ROW_H * CHILDREN as f32);
        for offset in [18.0, 44.0] {
            let pos = Pos2::new(grid.left() - offset, start.y);
            h.button(pos, true, false, false);
            h.button(pos, false, false, false);
        }
        let c = &h.track().children().unwrap()[2];
        assert!(c.mute && c.solo);
        assert!(!h.track().mute && !h.track().solo);
        h.button(start, true, false, false);
        h.selection.track = 0;
        h.frame(
            vec![egui::Event::PointerMoved(start + Vec2::new(80.0, 0.0))],
            egui::Modifiers::NONE,
        );
        h.button(start, false, false, false);
        assert!(h.drums.paint.is_none());
        assert_eq!(h.track().note_count(), 0);
        let c = &h.track().children().unwrap()[2];
        assert!(!c.mute && !c.solo);
    }

    #[test]
    fn tonverk_first_drum_edit_moves_trigger_notes_and_is_one_undo_step() {
        let mut h = Harness::new();
        h.session
            .add_device(digi_core::Device::new("TV", &TONVERK, 1));
        h.selection.device = 2;
        let hits = vec![
            Note::new(0.0, 60, 1.0, 100, 0.0),
            Note::new(8.0, 60, 0.5, 87, -0.125),
        ];
        tracks::track_mut(&mut h.session, h.selection)
            .unwrap()
            .notes = hits.clone();
        let sibling = Selection {
            device: 2,
            track: 1,
        };
        tracks::track_mut(&mut h.session, sibling)
            .unwrap()
            .notes
            .push(Note::new(1.0, 61, 1.0, 87, 0.0));
        let before = h.session.clone();
        for _ in 0..2 {
            assert!(!h.frame(vec![], egui::Modifiers::NONE));
        }
        assert!(Arc::ptr_eq(
            &before.devices[2].patterns[0],
            &h.session.devices[2].patterns[0]
        ));
        h.click(0, 8, true);
        assert_eq!(h.roll.selection(), vec![hits[1].id]);
        assert_eq!(h.session, before);
        h.click(7, 4, false);
        assert_eq!(h.selection.track, 0);
        assert!(h.track().notes.is_empty());
        let children = h.track().children().unwrap();
        assert_eq!(children[0].notes, hits);
        let n = &children[7].notes[0];
        assert_eq!((n.pitch, n.step), (72, 4.0));
        assert_eq!(
            tracks::track(&h.session, sibling),
            tracks::track(&before, sibling)
        );
        h.session.validate().unwrap();
        let after = h.session.clone();
        assert!(h.history.undo(&mut h.session));
        assert!(!h.frame(vec![], egui::Modifiers::NONE));
        assert_eq!(h.session, before);
        assert!(h.history.redo(&mut h.session));
        assert_eq!(h.session, after);
        assert!(drum_preview(&mut h.session, sibling).is_none());
        assert_eq!(h.session, after);
    }

    #[test]
    fn tonverk_flat_midi_grid_edits_pages_eight_nine_and_sixteen() {
        let mut h = Harness::new();
        h.session
            .add_device(digi_core::Device::new("TV", &digi_core::device::TONVERK, 1));
        h.selection.device = 2;
        let t = tracks::track_mut(&mut h.session, h.selection).unwrap();
        t.tonverk = Some(Box::new(digi_core::TonverkTrack::new(
            digi_core::TonverkMachine::SinglePlayer,
        )));
        t.length_steps = 256;
        h.frame(vec![], egui::Modifiers::NONE);
        assert_eq!(page_count(&h.session, h.selection), 16);
        for step in [127, 128, 254, 255] {
            h.drums.page = step / PAGE;
            h.frame(vec![], egui::Modifiers::NONE);
            h.click(0, step % PAGE, false);
            assert_eq!(h.track().notes.last().unwrap().step, step as f64);
        }
        assert_eq!(h.track().notes.len(), 4);
        assert!(h.history.undo(&mut h.session));
        assert_eq!(h.track().notes.len(), 3);
        assert!(h.history.redo(&mut h.session));
        assert_eq!(h.track().notes[3].step, 255.0);
    }

    #[test]
    fn page_two_addresses_step_seventeen_and_short_rows_remain_disabled() {
        let mut h = Harness::new();
        tracks::track_mut(&mut h.session, h.selection)
            .unwrap()
            .length_steps = 64;
        h.drums.page = 1;
        h.frame(vec![], egui::Modifiers::NONE);
        h.click(0, 0, false);
        assert_eq!(h.track().notes[0].step, 16.0);
        h.click(1, 0, false);
        assert!(h.track().notes.is_empty());
        assert_eq!(
            h.drums.page, 1,
            "short selected rows do not change the pattern's available pages"
        );
    }

    #[test]
    fn device_switch_cancels_a_held_brush() {
        let mut h = Harness::new();
        let start = h.cell(0, 0);
        h.button(start, true, false, false);
        h.selection.device = 1;
        h.frame(
            vec![egui::Event::PointerMoved(h.cell(0, 5))],
            egui::Modifiers::NONE,
        );
        h.button(start, false, false, false);
        assert!(h.track().notes.is_empty());
        assert!(h.drums.paint.is_none());
    }

    #[test]
    fn velocity_lane_updates_selected_notes_without_changing_pitch_or_timing() {
        let mut h = Harness::new();
        h.click(0, 0, false);
        h.click(0, 4, false);
        h.click(0, 0, true);
        let before = h.track().notes.clone();
        let rect = h
            .ctx
            .read_response(egui::Id::new("digi-drum-velocity"))
            .unwrap()
            .rect;
        let pos = Pos2::new(
            rect.left() + rect.width() / 32.0,
            rect.top() + rect.height() * 0.5,
        );
        h.button(pos, true, false, false);
        h.button(pos, false, false, false);
        assert!(h.track().notes.iter().all(|n| n.velocity == 64));
        for (old, new) in before.iter().zip(&h.track().notes) {
            assert_eq!(
                (old.step, old.pitch, old.len, old.micro),
                (new.step, new.pitch, new.len, new.micro)
            );
        }
    }

    #[test]
    fn opening_view_is_read_only_and_playheads_respect_polymeter() {
        let mut h = Harness::new();
        let before = Content::of(&h.session);
        assert!(!h.frame(vec![], egui::Modifiers::NONE));
        assert_eq!(before, Content::of(&h.session));
        let t = tracks::track_mut(&mut h.session, h.selection).unwrap();
        t.length_steps = 12;
        t.scale = TrackScale::Half;
        assert_eq!(play_step(t, 30.0), 3);
        t.length_steps = 64;
        t.scale = TrackScale::Two;
        assert_eq!(play_step(t, 40.0), 16);
    }
}

#[derive(Default)]
pub struct DrumSequencer {
    pub(super) audition_enabled: bool,
    pub(super) audition: Option<u8>,
    page: usize,
    follow: bool,
    paint: Option<Paint>,
    velocity_drag: Option<VelocityDrag>,
    // Scene/slot changes cancel held gestures; no held mouse can edit a new song.
    context: Option<Grid>,
    detail_track: Option<LaneAddress>,
    pub(super) child: usize,
    reveal_track: bool,
    pitches: HashMap<(DeviceId, usize), u8>,
    trig: TrigLane,
    plocks: PLockStrip,
}

fn in_cell(note: &Note, step: usize) -> bool {
    note.step >= step as f64 && note.step < (step + 1) as f64
}

/// A row index is meaningful only within this pattern and parent.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Grid {
    device: DeviceId,
    pattern: PatternRef,
    parent: Option<usize>,
}

impl Grid {
    fn address(self, row: usize) -> LaneAddress {
        LaneAddress {
            device: self.device,
            pattern: self.pattern,
            parent: self.parent.unwrap_or(row),
            lane: if self.parent.is_some() {
                LaneKind::Subtrack(row as u8)
            } else {
                LaneKind::Main
            },
        }
    }

    fn row(self, selection: Selection, child: usize) -> usize {
        if self.parent.is_some() {
            child
        } else {
            selection.track
        }
    }

    fn select(
        self,
        selection: &mut Selection,
        child: &mut usize,
        row: usize,
        roll: &mut PianoRoll,
    ) {
        if row != self.row(*selection, *child) {
            roll.clear_selection();
        }
        if self.parent.is_some() {
            *child = row;
        } else {
            selection.track = row;
        }
    }
}

fn cell_notes(notes: &[Note], step: usize) -> Vec<u32> {
    notes
        .iter()
        .filter(|n| in_cell(n, step))
        .map(|n| n.id)
        .collect()
}

fn set_cell(
    notes: &mut Vec<Note>,
    length: u16,
    step: usize,
    add: bool,
    pitch: u8,
    velocity: u8,
) -> bool {
    if step >= usize::from(length) {
        return false;
    }
    let occupied = notes.iter().any(|n| in_cell(n, step));
    if add && !occupied {
        notes.push(Note::new(
            step as f64,
            pitch.min(127),
            1.0,
            velocity.clamp(1, 127),
            0.0,
        ));
        true
    } else if !add && occupied {
        notes.retain(|n| !in_cell(n, step));
        true
    } else {
        false
    }
}

fn play_step(track: &Track, position: f64) -> usize {
    ((position * track.scale.multiplier()).rem_euclid(f64::from(track.length_steps.max(1)))).floor()
        as usize
}

fn tonverk_swing(ui: &mut Ui, session: &mut Session, selection: Selection) -> bool {
    use digi_engine::time::{SWING_MAX, SWING_MIN};

    let Some(pattern) = session
        .devices
        .get(selection.device)
        .filter(|device| device.model == &TONVERK)
        .and_then(|device| session.current_pattern(device.id))
    else {
        return false;
    };
    let mut swing = pattern.swing;
    ui.separator();
    ui.label("PATTERN SWING");
    ui.add(
        egui::DragValue::new(&mut swing)
            .range(SWING_MIN..=SWING_MAX)
            .suffix("%"),
    )
    .on_hover_text("Applies to all tracks and subtracks in this Tonverk pattern. 50% is straight.")
    .changed()
        && super::edit::set_swing(session, selection, swing)
}

/// Only unassigned audio tracks with an unambiguous row for every hit
/// can be projected. Imported machines and pitched material stay intact.
fn drum_preview(
    session: &mut Session,
    selection: Selection,
) -> Option<(usize, Arc<digi_core::Pattern>)> {
    let device = session.devices.get(selection.device)?;
    if device.model != &TONVERK || selection.track >= device.model.note_tracks {
        return None;
    }
    let slot = session
        .slot_in_scene(session.current_scene, device.id)?
        .slot();
    let original = device.patterns.get(slot)?;
    let t = original.track(selection.track)?;
    if t.tonverk.is_some() {
        return None;
    }
    let mut parent = digi_core::TonverkTrack::subtracks(None);
    let digi_core::TonverkMachine::Subtracks { children, .. } = &mut parent.machine else {
        unreachable!()
    };
    for n in &t.notes {
        let row = TRIGGER_PITCHES.iter().position(|&pitch| pitch == n.pitch)?;
        Arc::make_mut(&mut children[row]).notes.push(n.clone());
    }
    let original = Arc::clone(original);
    let track = tracks::track_mut(session, selection)?;
    track.tonverk = Some(Box::new(parent));
    track.notes.clear();
    Some((slot, original))
}

fn page_count(session: &Session, selection: Selection) -> usize {
    if let Some(t) = tracks::track(session, selection).filter(|t| t.children().is_some()) {
        return usize::from(t.length_steps).div_ceil(PAGE).max(1);
    }
    session
        .devices
        .get(selection.device)
        .and_then(|d| session.current_pattern(d.id))
        .map(|p| {
            p.tracks()
                .iter()
                .map(|t| usize::from(t.length_steps))
                .max()
                .unwrap_or(1)
        })
        .unwrap_or(1)
        .div_ceil(PAGE)
        .max(1)
}

fn scale_text(track: &Track) -> String {
    format!("{}\n{}x", track.length_steps, track.scale.multiplier())
}

impl DrumSequencer {
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        session: &mut Session,
        selection: &mut Selection,
        roll: &mut PianoRoll,
        position: Option<f64>,
        recording: bool,
    ) -> bool {
        // Edit the real pattern before drum_preview projects an unassigned
        // track. Adjusting swing alone must never commit a Subtracks machine.
        let before = *selection;
        let swing_edited = ui
            .horizontal_wrapped(|ui| {
                super::device_focus::buttons(ui, session, selection, true);
                tonverk_swing(ui, session, *selection)
            })
            .inner;
        if *selection != before {
            self.cancel_gesture();
            roll.clear_selection();
            if let Some(d) = session.devices.get(selection.device) {
                selection.track = selection.track.min(d.model.note_tracks.saturating_sub(1));
            }
        }

        // The editor can show an unassigned Tonverk track as eight rows
        // without changing the file format, playback or undo history on view
        // changes. Only the first actual edit commits this parent.
        let device_index = selection.device;
        self.audition = None;
        let preview = drum_preview(session, *selection);
        if self.audition_enabled {
            self.audition = self.track_click(ui, session, *selection);
        }
        let edited = self.grid_ui(ui, session, selection, roll, position, recording);
        if !edited {
            if let Some((slot, original)) = preview {
                session.devices[device_index].patterns[slot] = original;
            }
        }
        edited || swing_edited
    }

    // The track strip can select a parent above the grid. Check the actual
    // click so tab focus, scene changes and step painting all stay silent.
    fn track_click(&self, ui: &Ui, session: &Session, selection: Selection) -> Option<u8> {
        let id = session.devices.get(selection.device)?.id;
        let cell = ui.ctx().read_response(tracks::cell_id(id, selection.track))?;
        if !cell.clicked_by(egui::PointerButton::Primary) {
            return None;
        }
        let track = tracks::track(session, selection)?;
        if track.children().is_some() {
            TRIGGER_PITCHES.get(self.child).copied()
        } else {
            Some(self.new_pitch(id, selection.track, &track.notes))
        }
    }

    fn new_pitch(&self, device: DeviceId, track: usize, notes: &[Note]) -> u8 {
        self.pitches.get(&(device, track)).copied()
            .unwrap_or_else(|| notes.first().map_or(60, |n| n.pitch))
    }

    fn grid_ui(
        &mut self,
        ui: &mut Ui,
        session: &mut Session,
        selection: &mut Selection,
        roll: &mut PianoRoll,
        position: Option<f64>,
        recording: bool,
    ) -> bool {
        let Some(device) = session.devices.get(selection.device) else {
            self.cancel_gesture();
            ui.weak("Add a box in Setup to start a drum pattern.");
            return false;
        };
        let device_id = device.id;
        let Some(slot) = session.slot_in_scene(session.current_scene, device_id) else {
            self.cancel_gesture();
            ui.weak("No pattern in this scene.");
            return false;
        };
        let parent = tracks::track(session, *selection)
            .filter(|t| t.children().is_some())
            .map(|_| selection.track);
        let context = Grid {
            device: device_id,
            pattern: slot,
            parent,
        };
        let row = context.row(*selection, self.child);
        let selected_lane = context.address(row);
        if self.velocity_drag.as_ref().is_some_and(|d| d.row != row)
            || self.paint.is_some_and(|d| d.row != row)
        {
            self.cancel_gesture();
        }
        if self.context != Some(context) {
            if self.context.is_some() {
                roll.clear_selection();
            }
            self.context = Some(context);
            self.page = 0;
            self.paint = None;
            self.velocity_drag = None;
            self.reset_details();
        }
        self.sync_details(selected_lane);
        let pages = page_count(session, *selection);
        self.page = self.page.min(pages - 1);
        // A fast click can press and release within one frame. Keep the page
        // the user clicked visible even if playback just crossed a boundary.
        if self.follow
            && self.paint.is_none()
            && self.velocity_drag.is_none()
            && !ui.input(|i| i.pointer.any_down() || i.pointer.any_pressed())
        {
            if let (Some(position), Some(track)) = (position, tracks::track(session, *selection)) {
                let page = play_step(track, position) / PAGE;
                if self.page != page {
                    self.page = page;
                    self.reset_details();
                }
            }
        }
        let owner = parent.map_or_else(
            || format!("{} · {}", device.name, slot.label()),
            |i| format!("{} · T{}", slot.label(), i + 1),
        );
        let mut parent_edited = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(owner).strong());
            ui.label("PAGE");
            for page in 0..pages {
                if ui
                    .selectable_label(self.page == page, (page + 1).to_string())
                    .on_hover_text(format!("Steps {}–{}", page * PAGE + 1, (page + 1) * PAGE))
                    .clicked()
                {
                    self.page = page;
                    self.follow = false;
                    self.paint = None;
                    self.velocity_drag = None;
                    self.reset_details();
                }
            }
            ui.checkbox(&mut self.follow, "Follow")
                .on_hover_text("Follow the selected track's playhead");
            if parent.is_none() {
                ui.label("NEW NOTE");
                let pitch = self
                    .pitches
                    .entry((device_id, selection.track))
                    .or_insert_with(|| {
                        tracks::track(session, *selection)
                            .and_then(|t| t.notes.first())
                            .map_or(60, |n| n.pitch)
                    });
                ui.add(egui::DragValue::new(pitch).range(0..=127))
                    .on_hover_text("Pitch for new steps on this track");
                ui.label(note_name(*pitch));
            }
            ui.label("VEL");
            let mut velocity = roll.default_velocity();
            if ui
                .add(egui::DragValue::new(&mut velocity).range(1..=127))
                .changed()
            {
                roll.set_default_velocity(velocity);
            }
            if parent.is_some() {
                parent_edited = parent_tools(ui, session, selected_lane);
                parent_edited |= clear_menu(ui, session, *selection, selected_lane);
            }
        });

        let mut changed = false;
        if parent_edited {
            self.cancel_gesture();
            roll.clear_selection();
            ui.ctx().request_repaint();
            return true;
        }
        // The shared roll selection lets the existing Edit/Harmony panels and
        // undo shortcuts work in either view. Stale ids never select new notes.
        if let Some(notes) = session.lane(selected_lane).and_then(|l| l.notes) {
            let selected = roll.selection();
            roll.select(
                notes
                    .iter()
                    .filter(|n| selected.contains(&n.id))
                    .map(|n| n.id),
            );
        }
        if !ui.ctx().memory(|m| m.focused().is_some()) {
            let delete = ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                    | i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
            });
            if delete {
                if let Some(notes) = session.lane_mut(selected_lane).and_then(|l| l.notes) {
                    let selected = roll.selection();
                    let before = notes.len();
                    notes.retain(|n| !selected.contains(&n.id));
                    changed |= before != notes.len();
                    roll.clear_selection();
                }
            }
        }

        if parent.is_none() {
            ui.label(
                egui::RichText::new(
                    "Left-click toggles · drag paints · Shift-drag velocity · Shift-click selects",
                )
                .small()
                .color(super::TEXT_MUTED),
            );
        }
        let lane_h = tracks::track(session, *selection)
            .filter(|_| parent.is_none())
            .map_or(0.0, |t| plocklane::strip_height(t).min(68.0));
        let details_h = VELOCITY_H + triglane::LANE_H + lane_h + 35.0;
        // Keep the details reachable in short windows: the whole editor can
        // scroll vertically, while the track matrix gets its own bounded area.
        let matrix_h = (ui.available_height() - details_h - RULER_H - 40.0).max(100.0);
        egui::ScrollArea::both()
            .id_salt("drum-editor-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(MIN_WIDTH);
                let width = ui.available_width().max(MIN_WIDTH);
                let cell_w = (width - GUTTER) / PAGE as f32;
                let (ruler, _) = ui.allocate_exact_size(Vec2::new(width, RULER_H), Sense::hover());
                ui.painter().text(
                    ruler.left_center() + Vec2::new(3.0, 0.0),
                    Align2::LEFT_CENTER,
                    if parent.is_some() {
                        "SUBTRACK"
                    } else {
                        "TRACK"
                    },
                    FontId::proportional(10.0),
                    super::TEXT_MUTED,
                );
                if parent.is_none() {
                    ui.painter().text(
                        Pos2::new(ruler.left() + 131.0, ruler.center().y),
                        Align2::CENTER_CENTER,
                        "LEN / x",
                        FontId::proportional(10.0),
                        super::TEXT_MUTED,
                    );
                }
                for col in 0..PAGE {
                    let pos = Pos2::new(
                        ruler.left() + GUTTER + (col as f32 + 0.5) * cell_w,
                        ruler.center().y,
                    );
                    ui.painter().text(
                        pos,
                        Align2::CENTER_CENTER,
                        (self.page * PAGE + col + 1).to_string(),
                        FontId::proportional(11.0),
                        if col % 4 == 0 {
                            super::TEXT_BRIGHT
                        } else {
                            super::TEXT_MUTED
                        },
                    );
                }
                egui::ScrollArea::vertical()
                    .id_salt("drum-rows")
                    .max_height(matrix_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        changed |= self.matrix(
                            ui, width, cell_w, session, selection, context, roll, position,
                            recording,
                        );
                    });
                let address = context.address(context.row(*selection, self.child));
                self.sync_details(address);
                if let Some(lane) = session.lane(address) {
                    ui.add_space(4.0);
                    let length = lane.parent.length_steps;
                    let prob = lane.parent.track_prob;
                    let selected = roll.selection();
                    let name = lane.child.map_or(&lane.parent.name, |c| &c.name);
                    let label = if parent.is_some() {
                        format!("S{}", self.child + 1)
                    } else {
                        format!(
                            "T{:02}  {} · {} selected",
                            selection.track + 1,
                            name,
                            selected.len()
                        )
                    };
                    let Some(notes) = session.lane_mut(address).and_then(|l| l.notes) else {
                        return;
                    };
                    if parent.is_none() || !selected.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(egui::RichText::new(label).color(super::TEXT_PRIMARY));
                            if parent.is_some() {
                                changed |= child_expression(ui, notes, &selected);
                            }
                        });
                    }
                    let (velocity, _) =
                        ui.allocate_exact_size(Vec2::new(width, VELOCITY_H), Sense::hover());
                    let cols = Cols {
                        origin_x: velocity.left() + GUTTER - (self.page * PAGE) as f32 * cell_w,
                        cell_w,
                    };
                    changed |= self.velocity(ui, velocity, cols, notes, length, &selected, roll);
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::new(width, triglane::LANE_H), Sense::hover());
                    let rect = Rect::from_min_max(
                        Pos2::new(rect.left() + GUTTER - KEY_W, rect.top()),
                        rect.max,
                    );
                    changed |= self
                        .trig
                        .ui_notes(ui, rect, cols, notes, length, prob, &selected);
                    if lane_h > 0.0 {
                        let Some(track) = tracks::track_mut(session, *selection) else {
                            return;
                        };
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(width, lane_h), Sense::hover());
                        let rect = Rect::from_min_max(
                            Pos2::new(rect.left() + GUTTER - KEY_W, rect.top()),
                            rect.max,
                        );
                        changed |= self.plocks.ui(ui, rect, cols, track, &selected);
                    }
                }
            });
        if !ui.input(|i| i.pointer.primary_down()) {
            self.paint = None;
            self.velocity_drag = None;
        }
        if position.is_some() {
            ui.ctx().request_repaint();
        }
        changed
    }

    fn reset_details(&mut self) {
        self.trig = TrigLane::default();
        self.plocks = PLockStrip::default();
    }

    pub fn cancel_gesture(&mut self) {
        self.paint = None;
        self.velocity_drag = None;
        self.reset_details();
    }

    fn sync_details(&mut self, selection: LaneAddress) {
        if self.detail_track != Some(selection) {
            self.detail_track = Some(selection);
            self.reveal_track = true;
            self.reset_details();
        }
    }

    fn matrix(
        &mut self,
        ui: &mut Ui,
        width: f32,
        cell_w: f32,
        session: &mut Session,
        selection: &mut Selection,
        context: Grid,
        roll: &mut PianoRoll,
        position: Option<f64>,
        recording: bool,
    ) -> bool {
        let Some(device) = session.devices.get(selection.device) else {
            return false;
        };
        let device_id = device.id;
        let Some(pattern) = session.current_pattern(device_id) else {
            return false;
        };
        let rows = if context.parent.is_some() {
            CHILDREN
        } else {
            pattern.num_tracks().min(device.model.note_tracks)
        };
        let selected_row = context.row(*selection, self.child);
        let (_, full) = ui.allocate_space(Vec2::new(width, rows as f32 * ROW_H));
        if self.reveal_track && selected_row < rows {
            ui.scroll_to_rect(
                Rect::from_min_size(
                    Pos2::new(full.left(), full.top() + selected_row as f32 * ROW_H),
                    Vec2::new(width, ROW_H),
                ),
                None,
            );
            self.reveal_track = false;
        }
        let grid = Rect::from_min_max(Pos2::new(full.left() + GUTTER, full.top()), full.max);
        let response = ui.interact(
            grid,
            egui::Id::new("digi-drum-grid"),
            Sense::click_and_drag(),
        );
        let cell_at = |pos: Pos2| -> Option<(usize, usize)> {
            if !grid.contains(pos) {
                return None;
            }
            let row = ((pos.y - grid.top()) / ROW_H).floor() as usize;
            let col = ((pos.x - grid.left()) / cell_w).floor() as usize;
            (row < rows && col < PAGE).then_some((row, col))
        };
        let mut changed = false;
        let pointer = ui.input(|i| i.pointer.interact_pos());
        // While playback repaints, press and release may arrive together.
        // In that case the pointer is already up, but egui still reports the
        // completed click. Keep the existing press-led brush so a normal
        // click's release cannot toggle the cell a second time. Only the left
        // button edits; right-click is reserved for future context actions.
        if (response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down()))
            || response.clicked_by(egui::PointerButton::Primary)
        {
            if let Some((row, col)) = pointer
                .filter(|p| ui.clip_rect().contains(*p))
                .and_then(cell_at)
            {
                let step = self.page * PAGE + col;
                let target = context.address(row);
                let pressed = ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
                if pressed {
                    // Drop TRACKS' clear-track focus before handling any note selection.
                    ui.ctx().memory_mut(|m| {
                        if let Some(id) = m.focused() {
                            m.surrender_focus(id);
                        }
                    });
                    context.select(selection, &mut self.child, row, roll);
                    let Some(lane) = session.lane(target) else {
                        return false;
                    };
                    let Some(notes) = lane.notes else {
                        return false;
                    };
                    if step < usize::from(lane.parent.length_steps) {
                        let ids = cell_notes(notes, step);
                        if ui.input(|i| i.modifiers.shift) {
                            // Defer selection toggling until release so this
                            // press can become a velocity drag, as in Piano Roll.
                            if !ids.is_empty() {
                                let selected = roll.selection();
                                let group = if ids.iter().all(|id| selected.contains(id)) {
                                    selected
                                } else {
                                    ids.clone()
                                };
                                self.velocity_drag = Some(VelocityDrag {
                                    row,
                                    anchor: pointer.unwrap(),
                                    cell_ids: ids,
                                    items: notes
                                        .iter()
                                        .filter(|n| group.contains(&n.id))
                                        .map(|n| (n.id, n.velocity))
                                        .collect(),
                                    active: false,
                                });
                            }
                        } else {
                            self.paint = Some(Paint {
                                row,
                                last: step,
                                add: ids.is_empty(),
                            });
                            roll.clear_selection();
                        }
                    }
                }
                if let Some(paint) = self.paint.as_mut().filter(|p| p.row == row) {
                    let Some(lane) = session.lane_mut(target) else {
                        return false;
                    };
                    let Some(notes) = lane.notes else {
                        return false;
                    };
                    let pitch = if context.parent.is_some() {
                        TRIGGER_PITCHES[row]
                    } else {
                        *self
                            .pitches
                            .entry((device_id, row))
                            .or_insert_with(|| notes.first().map_or(60, |n| n.pitch))
                    };
                    for s in paint.last.min(step)..=paint.last.max(step) {
                        changed |= set_cell(
                            notes,
                            lane.length_steps,
                            s,
                            paint.add,
                            pitch,
                            roll.default_velocity(),
                        );
                    }
                    if paint.add {
                        let mut selected = roll.selection();
                        for s in paint.last.min(step)..=paint.last.max(step) {
                            for id in cell_notes(notes, s) {
                                if !selected.contains(&id) {
                                    selected.push(id);
                                }
                            }
                        }
                        roll.select(selected);
                    }
                    paint.last = step;
                }
            }
        }

        // A velocity gesture stays on its starting track even when the pointer
        // crosses another row or leaves the grid.
        if let (Some(drag), Some(pos)) = (self.velocity_drag.as_mut(), pointer) {
            if response.dragged_by(egui::PointerButton::Primary)
                || response.drag_stopped_by(egui::PointerButton::Primary)
            {
                drag.active = true;
                roll.select(drag.items.iter().map(|(id, _)| *id));
            }
            let Some(notes) = session
                .lane_mut(context.address(drag.row))
                .and_then(|l| l.notes)
            else {
                return false;
            };
            if drag.active {
                let delta = (drag.anchor.y - pos.y).round() as i32;
                let starts: Vec<u8> = drag.items.iter().map(|(_, v)| *v).collect();
                for ((id, _), velocity) in drag.items.iter().zip(nudge_velocities(&starts, delta)) {
                    if let Some(note) = notes.iter_mut().find(|n| n.id == *id) {
                        if note.velocity != velocity {
                            note.velocity = velocity;
                            changed = true;
                        }
                    }
                }
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
            } else if response.clicked_by(egui::PointerButton::Primary) {
                let mut selected = roll.selection();
                if drag.cell_ids.iter().all(|id| selected.contains(id)) {
                    selected.retain(|id| !drag.cell_ids.contains(id));
                } else {
                    for id in &drag.cell_ids {
                        if !selected.contains(id) {
                            selected.push(*id);
                        }
                    }
                }
                roll.select(selected);
            }
            if let Some(note) = notes.iter().find(|n| drag.cell_ids.contains(&n.id)) {
                roll.set_default_velocity(note.velocity);
            }
        }

        for row in 0..rows {
            let target = context.address(row);
            let physical = Selection {
                device: selection.device,
                track: target.parent,
            };
            let Some(track) = tracks::track(session, physical) else {
                continue;
            };
            let lane = session.lane(target);
            let trigger = lane.as_ref().and_then(|l| l.trigger_pitch);
            let child = lane.and_then(|l| l.child);
            let name = child.map_or(&track.name, |c| &c.name);
            let row_notes = child.map_or(&track.notes, |c| &c.notes);
            let excluded = child.is_some_and(|c| {
                !c.solo
                    && track
                        .children()
                        .is_some_and(|all| all.iter().any(|c| c.solo))
            });
            let top = full.top() + row as f32 * ROW_H;
            let row_rect =
                Rect::from_min_size(Pos2::new(full.left(), top), Vec2::new(width, ROW_H));
            if !ui.is_rect_visible(row_rect) {
                continue;
            }
            let active = row == context.row(*selection, self.child);
            let painter = ui.painter_at(ui.clip_rect().intersect(row_rect));
            painter.rect_filled(
                row_rect,
                0.0,
                if active {
                    super::CYAN_WASH
                } else {
                    super::PANEL_BG
                },
            );
            let name_rect = Rect::from_min_size(
                Pos2::new(full.left() + 3.0, top + 2.0),
                Vec2::new(if child.is_some() { 124.0 } else { 105.0 }, ROW_H - 4.0),
            );
            let label = if let Some(pitch) = trigger {
                if name.is_empty() || name == &format!("Subtrack {}", row + 1) {
                    format!("S{}   {}", row + 1, note_name(pitch))
                } else {
                    format!("S{} · {name}", row + 1)
                }
            } else {
                format!("{:02}  {}", row + 1, name)
            };
            let selected_name = ui
                .put(
                    name_rect,
                    egui::Button::new(egui::RichText::new(label).size(12.0))
                        .selected(active)
                        .truncate(),
                )
                .on_hover_text(
                    trigger.map_or_else(|| name.clone(), |p| format!("{name} · MIDI {p}")),
                );
            if child.is_none() {
                painter.text(
                    Pos2::new(full.left() + 131.0, top + ROW_H / 2.0),
                    Align2::CENTER_CENTER,
                    scale_text(track),
                    FontId::proportional(11.0),
                    super::TEXT_MUTED,
                );
            }
            let mute = child.map_or(track.mute, |c| c.mute);
            let soloed = child.is_some_and(|c| {
                let rect = Rect::from_min_size(
                    Pos2::new(full.left() + 132.0, top + 4.0),
                    Vec2::new(23.0, ROW_H - 8.0),
                );
                ui.put(rect, egui::Button::new("S").selected(c.solo))
                    .on_hover_text("Solo within this parent")
                    .clicked()
            });
            let mute_rect = Rect::from_min_size(
                Pos2::new(full.left() + 157.0, top + 4.0),
                Vec2::new(25.0, ROW_H - 8.0),
            );
            let muted = ui
                .put(mute_rect, egui::Button::new("M").selected(mute))
                .on_hover_text("Mute this track")
                .clicked();
            let selected = roll.selection();
            for col in 0..PAGE {
                let step = self.page * PAGE + col;
                let cell = Rect::from_min_size(
                    Pos2::new(grid.left() + col as f32 * cell_w, top),
                    Vec2::new(cell_w, ROW_H),
                );
                let pad = cell.shrink2(Vec2::new(2.5, 4.0));
                let live = (child.is_some() || track.children().is_none())
                    && step < usize::from(track.length_steps);
                let notes: Vec<_> = row_notes.iter().filter(|n| in_cell(n, step)).collect();
                let occupied = !notes.is_empty();
                let fill = if !live {
                    super::INSET_BG
                } else if occupied {
                    if track.mute || mute || excluded {
                        super::TEXT_DIMMEST
                    } else {
                        super::CYAN_FILL
                    }
                } else if col / 4 % 2 == 0 {
                    super::PANEL_BG_RAISED
                } else {
                    super::INSET_BG_HOVER
                };
                painter.rect_filled(pad, 3.0, fill);
                if !live {
                    painter.line_segment(
                        [pad.left_bottom(), pad.right_top()],
                        Stroke::new(1.0, super::PANEL_BORDER),
                    );
                } else if occupied {
                    let velocity = notes.iter().map(|n| n.velocity).max().unwrap_or(0);
                    let bar = Rect::from_min_size(
                        Pos2::new(pad.left() + 3.0, pad.bottom() - 4.0),
                        Vec2::new((pad.width() - 6.0) * f32::from(velocity) / 127.0, 2.0),
                    );
                    painter.rect_filled(bar, 0.0, super::CYAN_TEXT);
                    let marked = notes
                        .iter()
                        .any(|n| n.prob.is_some() || n.cond.is_some() || n.fill.is_some());
                    if marked {
                        painter.circle_filled(
                            pad.center_top() + Vec2::new(0.0, 4.0),
                            2.0,
                            super::TEXT_BRIGHT,
                        );
                    }
                    let label = if notes.len() > 1 {
                        notes.len().to_string()
                    } else if notes
                        .iter()
                        .any(|n| n.step.fract() != 0.0 || n.micro != 0.0)
                    {
                        "~".into()
                    } else {
                        String::new()
                    };
                    painter.text(
                        pad.center(),
                        Align2::CENTER_CENTER,
                        label,
                        FontId::proportional(10.0),
                        super::CYAN_TEXT,
                    );
                    if active && notes.iter().any(|n| selected.contains(&n.id)) {
                        painter.rect_stroke(
                            pad,
                            3.0,
                            Stroke::new(1.5, super::TEXT_BRIGHT),
                            StrokeKind::Inside,
                        );
                    }
                }
                if position.is_some_and(|p| live && play_step(track, p) == step) {
                    painter.rect_stroke(
                        pad.expand(1.0),
                        3.0,
                        Stroke::new(
                            1.5,
                            if recording && active {
                                Color32::LIGHT_RED
                            } else {
                                super::ACCENT
                            },
                        ),
                        StrokeKind::Inside,
                    );
                }
                if response.hovered() && pointer.is_some_and(|p| cell.contains(p)) {
                    let text = if child.is_none() && track.children().is_some() {
                        "Open this parent's eight subtracks".into()
                    } else if !live {
                        "Outside this track's length".into()
                    } else if let Some(note) = notes.first() {
                        format!("Step {} · {} note(s) · {} · velocity {}\nClick removes this cell's notes. Shift-click selects.\n~ = timing offset; dot = trig rule; number = multiple notes.", step + 1, notes.len(), note_name(trigger.unwrap_or(note.pitch)), note.velocity)
                    } else {
                        format!("Step {} · click to add a note", step + 1)
                    };
                    response.clone().on_hover_text(text);
                }
            }
            if selected_name.clicked() {
                if self.audition_enabled && selected_name.clicked_by(egui::PointerButton::Primary) {
                    self.audition = Some(trigger.unwrap_or_else(|| self.new_pitch(device_id, row, row_notes)));
                }
                context.select(selection, &mut self.child, row, roll);
            }
            if muted || soloed {
                if let Some(c) = session.subtrack_mut(target) {
                    c.mute ^= muted;
                    c.solo ^= soloed;
                } else if let Some(t) = tracks::track_mut(session, physical) {
                    t.mute ^= muted;
                }
                changed = true;
            }
        }
        changed
    }

    fn velocity(
        &self,
        ui: &mut Ui,
        rect: Rect,
        cols: Cols,
        notes: &mut [Note],
        length: u16,
        selected: &[u32],
        roll: &mut PianoRoll,
    ) -> bool {
        let grid = Rect::from_min_max(Pos2::new(rect.left() + GUTTER, rect.top()), rect.max);
        let response = ui.interact(
            grid,
            egui::Id::new("digi-drum-velocity"),
            Sense::click_and_drag(),
        );
        let mut changed = false;
        if response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down()) {
            ui.ctx().memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            if let Some(pos) = response
                .interact_pointer_pos()
                .filter(|p| grid.contains(*p))
            {
                let step = cols.step_at(pos.x) as usize;
                let ids = cell_notes(notes, step);
                if step < usize::from(length) && !ids.is_empty() {
                    let velocity = (((grid.bottom() - pos.y) / grid.height()) * 127.0)
                        .round()
                        .clamp(1.0, 127.0) as u8;
                    let group = ids.iter().any(|id| selected.contains(id));
                    for note in notes.iter_mut() {
                        if (group && selected.contains(&note.id)) || ids.contains(&note.id) {
                            changed |= note.velocity != velocity;
                            note.velocity = velocity;
                        }
                    }
                    roll.set_default_velocity(velocity);
                }
            }
        }
        let painter = ui.painter_at(rect);
        painter.text(
            Pos2::new(grid.left() - 9.0, rect.center().y),
            Align2::RIGHT_CENTER,
            "VELOCITY",
            FontId::proportional(10.0),
            super::TEXT_MUTED,
        );
        for col in 0..PAGE {
            let step = self.page * PAGE + col;
            let left = grid.left() + col as f32 * cols.cell_w;
            let cell = Rect::from_min_size(
                Pos2::new(left, grid.top()),
                Vec2::new(cols.cell_w, grid.height()),
            );
            painter.rect_filled(cell.shrink(1.0), 0.0, super::INSET_BG);
            if step >= usize::from(length) {
                continue;
            }
            let notes: Vec<_> = notes.iter().filter(|n| in_cell(n, step)).collect();
            if let Some(velocity) = notes.iter().map(|n| n.velocity).max() {
                let h = ((grid.height() - 14.0) * f32::from(velocity) / 127.0).max(3.0);
                let bar = Rect::from_min_max(
                    Pos2::new(left + 5.0, grid.bottom() - h),
                    Pos2::new(left + cols.cell_w - 5.0, grid.bottom() - 2.0),
                );
                painter.rect_filled(
                    bar,
                    1.0,
                    if notes.iter().any(|n| selected.contains(&n.id)) {
                        super::CYAN
                    } else {
                        super::CYAN_FILL
                    },
                );
                painter.text(
                    Pos2::new(cell.center().x, grid.top() + 1.0),
                    Align2::CENTER_TOP,
                    velocity.to_string(),
                    FontId::proportional(10.0),
                    super::TEXT_SECONDARY,
                );
            }
        }
        response.on_hover_text(
            "Drag to set velocity. Touching a selected step applies it to the selection.",
        );
        changed
    }
}

fn child_expression(ui: &mut Ui, notes: &mut [Note], selected: &[u32]) -> bool {
    let Some(first) = notes.iter().find(|n| selected.contains(&n.id)) else {
        return false;
    };
    let mut length = first.len;
    let mut ticks = first.micro * 120.0;
    ui.label("LEN");
    let len_changed = ui
        .add(
            egui::DragValue::new(&mut length)
                .speed(0.125)
                .range(digi_core::lengths::LEN_MIN..=256.0),
        )
        .changed();
    ui.label("MICRO");
    let micro_changed = ui
        .add(
            egui::DragValue::new(&mut ticks)
                .speed(1.0)
                .range(-58.0..=58.0)
                .suffix(" /120"),
        )
        .changed();
    if !len_changed && !micro_changed {
        return false;
    }
    for n in notes.iter_mut().filter(|n| selected.contains(&n.id)) {
        if len_changed {
            n.len = length;
        }
        if micro_changed {
            n.micro = ticks / 120.0;
        }
    }
    true
}

fn clear_menu(
    ui: &mut Ui,
    session: &mut Session,
    selection: Selection,
    target: LaneAddress,
) -> bool {
    let LaneKind::Subtrack(index) = target.lane else {
        return false;
    };
    let Some(lane) = session.lane(target) else {
        return false;
    };
    let track = lane.parent;
    let has_row = lane.child.is_some_and(|c| c.has_sequence_data());
    let has_track = !track.plocks.is_empty()
        || track
            .tonverk
            .as_ref()
            .is_some_and(|tv| !tv.lock_trigs.is_empty())
        || track
            .children()
            .is_some_and(|rows| rows.iter().any(|c| c.has_sequence_data()));
    let row = index + 1;
    let parent = target.parent + 1;
    let mut clear_row = false;
    let mut clear_all = false;
    // A menu opened on one row must never follow a pattern or track change.
    ui.push_id(target, |ui| {
        ui.menu_button("Clear…", |ui| {
            ui.weak(format!(
                "{} · All pages · Keeps kit and routing",
                target.pattern.label()
            ));
            clear_row = ui
                .add_enabled(has_row, egui::Button::new(format!("Clear S{row} only")))
                .on_hover_text("Remove this row’s hits and locks. Keep shared locks.")
                .clicked();
            clear_all = ui
                .add_enabled(
                    has_track,
                    egui::Button::new(format!("Clear T{parent} · all 8 rows")),
                )
                .on_hover_text("Remove all hits, row locks and shared locks on this track.")
                .clicked();
            ui.weak("Includes locks · Cmd+Z to undo");
            if clear_row || clear_all {
                ui.close();
            }
        });
    });
    if clear_all {
        return tracks::clear_track_pattern(ui.ctx(), session, selection);
    }
    if clear_row
        && session
            .subtrack_mut(target)
            .is_some_and(|c| c.clear_sequence())
    {
        super::console::post(
            ui.ctx(),
            format!("Cleared T{parent} S{row} across all pages. Cmd+Z to undo."),
        );
        return true;
    }
    false
}

/// The destination is always the visible child or its own parent. Resolve
/// both sides in this pattern on click, without a saved track pointer.
fn parent_tools(ui: &mut Ui, session: &mut Session, target: LaneAddress) -> bool {
    let Some(device) = session.device(target.device) else {
        return false;
    };
    let Some(pattern) = device.pattern(target.pattern.slot()) else {
        return false;
    };
    let Some(track) = pattern.track(target.parent) else {
        return false;
    };
    let Some(tv) = track.tonverk.as_deref() else {
        return false;
    };
    let digi_core::TonverkMachine::Subtracks { mapping, .. } = &tv.machine else {
        return false;
    };
    let LaneKind::Subtrack(index) = target.lane else {
        return false;
    };
    let default_port = device.io.output.as_ref().map(|p| p.name.as_str());
    let port = track.out_port.as_deref().or(default_port);
    let other = pattern
        .tracks()
        .iter()
        .take(device.model.note_tracks)
        .enumerate()
        .find(|(i, t)| {
            *i != target.parent
                && t.channel == track.channel
                && port.is_some()
                && t.out_port.as_deref().or(default_port) == port
        });
    let mut action = None;
    let limit = device.model.max_steps;
    ui.separator();
    ui.label(format!("CH {}", u16::from(track.channel) + 1))
        .on_hover_ui(|ui| {
            ui.label(port.unwrap_or("No output"));
            if let Some(m) = mapping {
                ui.label(format!("Mapping {m}"));
            }
            ui.label(format!(
                "{} shared locks · {} lanes",
                tv.lock_trigs.len(),
                track.plocks.len()
            ));
        });
    if track.mute {
        ui.colored_label(ui.visuals().warn_fg_color, "Muted");
    }
    if let Some((i, _)) = other {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            format!("Shared with T{}", i + 1),
        );
    }
    let blocked = duplicate_bar_blocker(track, limit);
    let duplicate = ui
        .add_enabled(blocked.is_none(), egui::Button::new("Duplicate bar"))
        .on_hover_text(
            "Extend this parent by up to 16 steps, copying all eight rows and shared locks.",
        )
        .on_disabled_hover_text(blocked.unwrap_or_default())
        .clicked();
    ui.menu_button(format!("Copy into S{}…", index + 1), |ui| {
        ui.weak("Replace from this pattern · Undo available");
        for (i, t) in pattern.tracks().iter().enumerate() {
            let Some(children) = t.children() else {
                continue;
            };
            ui.menu_button(format!("From T{}", i + 1), |ui| {
                for (j, c) in children.iter().enumerate() {
                    let src = LaneAddress {
                        parent: i,
                        lane: LaneKind::Subtrack(j as u8),
                        ..target
                    };
                    if src != target
                        && ui
                            .button(format!("S{} · {} to S{}", j + 1, c.name, index + 1))
                            .clicked()
                    {
                        action = Some((src, target, false));
                        ui.close();
                    }
                }
                if i != target.parent {
                    ui.separator();
                    for (label, whole) in [
                        ("Replace all eight sequences", false),
                        ("Replace entire parent + shared data", true),
                    ] {
                        if ui.button(label).clicked() {
                            let dest = LaneAddress {
                                lane: LaneKind::Supertrack,
                                ..target
                            };
                            action = Some((LaneAddress { parent: i, ..dest }, dest, whole));
                            ui.close();
                        }
                    }
                }
            });
        }
    });
    if duplicate {
        return session
            .device_mut(target.device)
            .and_then(|d| d.pattern_mut(target.pattern.slot()))
            .and_then(|p| p.track_mut(target.parent))
            .and_then(|t| duplicate_last_bar_up_to(t, limit))
            .is_some();
    }
    let Some((src, dst, whole)) = action else {
        return false;
    };
    if whole {
        let Some(t) = pattern.track(src.parent) else {
            return false;
        };
        let clip = digi_core::track_clip::TrackClip::copy_from(t, device.model.key);
        let model = device.model;
        let Some(dest) = session
            .device_mut(dst.device)
            .and_then(|d| d.pattern_mut(dst.pattern.slot()))
            .and_then(|p| p.track_mut(dst.parent))
        else {
            return false;
        };
        !digi_core::track_clip::paste_track(&clip, dest, model.key, model.max_steps).refused
    } else {
        session.copy_subtracks(src, dst).is_ok()
    }
}
