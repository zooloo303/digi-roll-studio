// The middle of the window: the track lanes, and the roll under them.
//
// **The centre column runs edge to edge, and that is the point.** Until
// 2026-08-19 this row was two panes side by side — the track lanes and a
// floating Scenes block — because a pattern is what a scene is made of and the
// two steps are one sitting. `design_handoff_digi_roll_ui_v2/README.md` §2c
// makes the case against it: the lanes and the roll beneath them are two views
// of the same sixteen steps, so they have to share a left edge and a right edge
// or the playhead in the roll stops sitting under the progress bars driving it.
// The scenes block broke that alignment and squeezed the lanes at the same time.
// It moved into the transport bar's zone 5 — see `scenes.rs` and `transport.rs` —
// and the lanes took the whole width, which is what the `panes()` split that used
// to live here was standing in the way of.
//
// **The row is a fixed height, not a nested `Panel`.** A `Panel::top` would come
// with a resize handle along the roll's top edge, and the roll allocates its rect
// with `Sense::click_and_drag` — the later widget wins the pointer, so the handle
// would either steal a note-drawing click or be dead. A fixed allocation has no
// handle to fight over. The lanes scroll their grid if it outgrows the row —
// the pane's parameter row is pinned below that scroll, so what the row is
// given here can never be the reason it goes missing.

use digi_core::Session;
use eframe::egui::{Align, Layout, Ui, Vec2};

use crate::engine::EngineLink;
use crate::ui::pianoroll::PianoRoll;
use crate::ui::tracks::{self, Selection};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum EditorView {
    #[default]
    PianoRoll,
    DrumSteps,
}

/// Editor preferences are UI state; both editors mutate the same session.
#[derive(Default)]
pub struct Workspace {
    pub view: EditorView,
    drums: crate::ui::drums::DrumSequencer,
}

impl Workspace {
    /// Kit Builder focus follows the row. The standalone draft stays independent.
    pub fn kit_slot(&self) -> usize {
        self.drums.child
    }

    pub fn focus_kit_slot(&mut self, slot: usize, roll: &mut PianoRoll) {
        if slot < digi_core::lanes::CHILDREN && self.drums.child != slot {
            self.cancel_gesture();
            self.drums.child = slot;
            roll.clear_selection();
        }
    }

    pub fn cancel_gesture(&mut self) {
        self.drums.cancel_gesture();
    }
    /// Draw the workspace. Returns whether the session changed.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        session: &mut Session,
        engine: &mut EngineLink,
        selection: &mut Selection,
        roll: &mut PianoRoll,
        // Whether a take is open, so the roll can draw its playhead in the REC
        // colour — PLAN.md §12.5.1. Passed down rather than read off the
        // engine here, because it is the `Recorder` that knows whether a take is
        // actually running, not whether REC merely happens to be lit.
        recording: bool,
    ) -> bool {
        let mut edited = false;

        // **The row's height is capped here, not left to its contents.** It has to
        // be: the lanes pane scrolls its grid, and a `ScrollArea` grows to whatever
        // it is given, so an uncapped row would take the whole central panel and
        // leave the roll a rect of no height. That is not hypothetical — it happened
        // once already, when a `Separator` in the horizontal layout this row used to
        // have grew floor to ceiling and the window showed no piano roll at all,
        // with every test passing.
        //
        // **The cap asks the pane how tall it wants to be**, rather than naming a
        // number here. It used to be a flat 206px, sized for two boxes; the third
        // one pushed the pane's parameter row below the fold. `tracks::pane_height`
        // fits the boxes actually in the session and caps itself, so the roll is
        // still safe — see its own doc comment, and the pinning in `tracks::ui`
        // that makes the row's visibility independent of this number anyway.
        let width = ui.available_width();
        let head_h = tracks::pane_height(session.devices.len());
        ui.allocate_ui_with_layout(
            Vec2::new(width, head_h),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_min_height(head_h);
                ui.set_max_height(head_h);
                edited |= tracks::ui(ui, session, selection, &*engine);
            },
        );
        ui.separator();

        if session
            .devices
            .get(selection.device)
            .is_some_and(|device| selection.track >= device.model.note_tracks)
        {
            self.cancel_gesture();
            ui.weak("Select T1–T8");
            return edited;
        }

        // A drum parent always opens its children. Retain the user's editor
        // preference for ordinary pitched tracks when leaving that parent.
        let nested = tracks::track(session, *selection).is_some_and(|t| t.children().is_some());
        let old_view = self.view;
        // Keep the grid in place across the first hit of a paint gesture.
        let mut view = if nested {
            EditorView::DrumSteps
        } else {
            self.view
        };
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!nested, |ui| {
                ui.selectable_value(&mut view, EditorView::PianoRoll, "PIANO ROLL")
                    .on_disabled_hover_text("Subtracks use Drum Steps");
            });
            ui.selectable_value(&mut view, EditorView::DrumSteps, "DRUM STEPS");
            if view == EditorView::DrumSteps {
                ui.checkbox(&mut self.drums.audition_enabled, "Audition")
                    .on_hover_text("Play a short MIDI note when clicking a track or subtrack name");
            }
            if let Some(device) = session.devices.get(selection.device) {
                if engine.resolve_track_port(session, device.id, selection.track).is_none()
                    && (view == EditorView::PianoRoll || self.drums.audition_enabled)
                {
                    ui.weak("No MIDI output").on_hover_text("Route this track to audition it");
                }
            }
        });
        if !nested {
            self.view = view;
        }
        if self.view != old_view {
            self.cancel_gesture();
        }
        if nested || self.view == EditorView::DrumSteps {
            edited |= self.drums.ui(
                ui,
                session,
                selection,
                roll,
                engine.is_playing().then(|| engine.position_steps()),
                recording,
            );
            if let (Some(pitch), Some(device)) = (self.drums.audition.take(), session.devices.get(selection.device)) {
                engine.audition(session, device.id, selection.track, pitch, roll.default_velocity());
            }
            return edited;
        }

        // The playhead is the engine's, in pattern steps; a track wraps it by its own
        // length and runs it at its own scale, which is exactly what makes two tracks
        // of different lengths draw right against one clock.
        let playhead = engine.is_playing().then(|| {
            let position = engine.position_steps();
            match tracks::track(session, *selection) {
                Some(track) if track.length_steps > 0 => {
                    let steps = position * track.scale.multiplier();
                    steps % track.length_steps as f64
                }
                _ => position,
            }
        });

        // **The key comes out of the session and goes back in.** The roll needs it
        // `&mut` for one gesture — alt+wheel cycles the chord inversion while aiming —
        // and it cannot borrow the session twice, since the track it edits is inside
        // it. `Harmony` is `Copy` and eight small fields, so a copy out and a compare
        // back costs nothing and keeps the roll ignorant of sessions.
        let mut harmony = session.harmony;
        // **The ghosts come out before the active track is borrowed `&mut`**, for
        // the same reason the key does: they are the same pattern's other slots.
        // `Pattern::tracks()` is `Arc<Track>` per slot, so this is a pointer bump
        // per ghost per frame, not a copy of anyone's notes.
        let ghosts = tracks::ghosts(session, *selection);
        match tracks::track_mut(session, *selection) {
            Some(track) => edited |= roll.ui(ui, track, &ghosts, playhead, &mut harmony, recording),
            None => {
                ui.weak("no track selected");
            }
        }
        if let (Some(pitch), Some(device)) = (roll.audition.take(), session.devices.get(selection.device)) {
            engine.audition(session, device.id, selection.track, pitch, roll.default_velocity());
        }
        if session.harmony != harmony {
            session.harmony = harmony;
            edited = true;
        }

        edited
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use digi_core::{device::TONVERK, Device, TonverkTrack};
    use eframe::egui;

    #[test]
    fn track_selection_opens_eight_children_and_preserves_piano_roll_preference() {
        let mut session = Session::default();
        let mut device = Device::new("TV", &TONVERK, 1);
        let p = device.pattern_mut(0).unwrap();
        for i in [0, 7] {
            p.track_mut(i).unwrap().tonverk = Some(Box::new(TonverkTrack::subtracks(None)));
        }
        session.add_device(device);
        let saved = session.clone();
        let mut ws = Workspace::default();
        let mut roll = PianoRoll::default();
        let mut engine = EngineLink::with_sinks(Box::new(|_| panic!("no ports in UI test")));
        let ctx = egui::Context::default();
        let mut selection = Selection {
            device: 0,
            track: 1,
        };
        let mut draw = |selection: &mut Selection, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1100.0, 840.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| assert!(!ws.ui(ui, &mut session, &mut engine, selection, &mut roll, false)),
            );
            output.textures_delta.clear();
            output
        };
        let mut frame = draw(&mut selection, vec![]);
        for label in ["DRUM STEPS", "PIANO ROLL"] {
            let pos = frame
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .expect("visible editor tab");
            let button = |pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            };
            draw(
                &mut selection,
                vec![egui::Event::PointerMoved(pos), button(true)],
            );
            draw(&mut selection, vec![button(false)]);
            frame = draw(&mut selection, vec![]);
            let labels: Vec<_> = frame
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some(t.galley.text()),
                    _ => None,
                })
                .collect();
            assert!(!labels
                .iter()
                .any(|l| l.contains("Create eight") || *l == "DRUM PARENT"));
            assert_eq!(labels.contains(&"S1   C5"), label == "DRUM STEPS");
            assert_eq!(labels.contains(&"S8   C6"), label == "DRUM STEPS");
        }
        for parent in [7, 0] {
            selection.track = parent;
            draw(&mut selection, vec![]);
            assert_eq!(
                ctx.read_response(egui::Id::new("digi-drum-grid"))
                    .unwrap()
                    .rect
                    .height(),
                240.0
            );
        }
        selection.track = 1;
        draw(&mut selection, vec![]);
        assert_eq!(ws.view, EditorView::PianoRoll);
        assert_eq!(session, saved);
    }
}
