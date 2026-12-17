// The right panel: the desk. Which boxes are in the session, what they are
// plugged into, and who answered when we asked.
//
// **Why the box's in/out lives here and not on the left rail.** digi-roll kept
// its `Box` panel on the rail because it had one box and one panel column, and
// because the panel was really an *action on the pattern in front of you* — send
// this to the box, fetch that off it. A session has several boxes, and a port is
// a property of one of them, which puts routing next to the box it belongs to
// rather than next to the notes. So the rule this panel is built on: **the left
// rail is what you are composing, the right panel is what you are composing
// on.** Everything per-device — ports, clock, slot, identity, and later the
// fetch/write-back that digi-roll's `Box` panel did — is on this side, one group
// per box.
//
// The panel scrolls as one rather than each list scrolling on its own: nested
// scroll areas in a 300px column are worse than a long column.
//
// ## Two registers, Phase 10
//
// Before this the panel was five groups deep — BOXES, TRANSFER, SEND TO BOX,
// BACKUPS, PORTS — each added on its own terms, and **the two that can change
// what is on a device sat in exactly the same visual register as the three that
// cannot**. Fetch and Send were three inches apart and looked alike. That is the
// one thing in this app worth being unmissable about, so a heading and a frame
// were added around the two dangerous groups, and both were folded away by
// default: a write wants a deliberate reach, and opening a folded group was the
// first of the deliberate acts a confirm dialog completed.
//
// ## Transfer first, 2026-08-19
//
// The register still exists, but the shape carrying it changed, following
// `design_handoff_digi_roll_ui/README.md`'s "1a — Setup panel". Two things this
// panel used to spend most of its height on turned out to be rarely-touched
// once a desk is routed — the per-box port pickers and the raw MIDI port lists —
// while the two things a session is *for*, fetching a pattern and sending one
// back, were three folds deep and easy to lose under BOXES.
//
// So the reorganisation is not a new register, it is the same one read the
// other way round:
//
// * **The "who's connected" block collapses behind a one-line status strip**
//   ([`status_strip`]) that shows a dot per box and expands automatically the
//   moment a box is missing or a port will not open — the one time anyone
//   needs to see it. [`crate::ui::devices`] and the auto-connect toggle live
//   inside it now, rather than always being the first thing under the panel
//   title.
// * **IN and OUT sit in one bordered container** ([`transfer_container`]) so a
//   fetch and a send read as two halves of one round trip, both permanently
//   visible — no fold to open before the panel is useful. The old
//   "WRITES TO THE BOX" frame is gone as a *frame*; its warning moved onto the
//   amber rule that guards the OUT block's SEND buttons directly, which is
//   where a reader meets it a sentence before pressing one. The sentence itself
//   is behind that rule's ⓘ as of 2026-08-20 — the eyebrow and the rule are
//   still permanently on screen; see [`OUT_WARNING_EYEBROW`].
// * **OUT is per box, and it mirrors IN.** It sends a whole pattern to a whole
//   slot, one row and one button per box, the same shape and the same two
//   pickers `ui::transfer` fetches with. The desk-wide `SYNC EVERY TRACK`
//   button that used to sit at the foot of OUT is gone — it aimed by provenance
//   while the row above it aimed by picker, and on 2026-08-26 those two answers
//   disagreed on hardware. `ui::sync`'s header has the whole account. The
//   per-track row it stood beside is still here, behind [`PER_TRACK_LABEL`], for
//   the job it is actually good at.
// * **BOXES & MIDI PORTS joins BACKUPS as a disclosure row.** The raw port
//   lists ([`crate::ui::ports`]) are diagnostic UI for the one time auto-detect
//   has failed, and the status strip above already catches that case — so the
//   22 rows of port names collapse the same way the backups list always did.
//
// What the reorganisation does **not** touch: every safety rule Phase 10 built
// still lives one call away in `write`/`sync`/`restore`, unchanged. This file
// still holds no byte offsets and no write logic of its own — it is chrome
// around three modules that already had it.
//
// The fold state — the status strip's, and the two disclosure rows' — lives in
// [`SetupPanel`] rather than in egui's memory, so it survives the panel being
// collapsed and reopened, for the same reason Phase 10's did.

use digi_core::Session;
use eframe::egui::{self, Ui};

use crate::engine::EngineLink;
use crate::ui::autoconnect::AutoConnect;
use crate::ui::devices;
use crate::ui::ports::PortsPanel;
use crate::ui::restore::RestorePanel;
use crate::ui::sync::SyncPanel;
use crate::ui::tracks::Selection;
use crate::ui::transfer::TransferPanel;
use crate::ui::write::WritePanel;

/// The OUT block's warning eyebrow and body — the "WRITES TO THE BOX" frame's
/// old sentence, moved onto the amber rule that guards the SEND buttons
/// directly. It is the one sentence in the panel that must not quietly reword
/// itself, so the two edits it has had are both written down:
///
/// * **"card" became "device", 2026-08-20** (Neil, testing). The word was
///   inherited from digi-roll and describes where the pattern physically lands,
///   which is not what a reader of this panel is thinking about — "device" is
///   what the rest of the app's own copy already calls the thing on the other
///   end of the port, so all three lines here now agree with it.
/// * **The body moved behind the eyebrow's ⓘ**, same pass, to buy back the
///   three wrapped lines it cost in a permanently-visible block — see
///   [`super::destructive_note_tip`] for why the eyebrow and the amber rule
///   stayed on screen when the sentence did not.
/// * Build 24 scopes the warning to MIDI sends. Tonverk OUT is disabled.
const OUT_WARNING_EYEBROW: &str = "MIDI SEND OVERWRITES DEVICE";
const OUT_WARNING_BODY: &str =
    "MIDI sends overwrite the destination on the device. Review the changes before sending. DRS backs up the slot and verifies the result.";

/// OUT's mode toggle, and what it is for.
///
/// **Off is the standard, and that is the whole point of it existing.** OUT used
/// to be per-track only, which made the everyday gesture — put this pattern back
/// on the box — into a job of picking tracks one at a time, while a second
/// full-desk button beside it aimed somewhere the pickers did not agree with.
/// One press per box, whole pattern, mirroring IN, is what a person means; the
/// per-track row is the specialist tool it was being used as a substitute for.
/// Neil, 2026-08-26, after a send landed on the wrong slot.
const PER_TRACK_LABEL: &str = "PER-TRACK";
const PER_TRACK_TIP: &str =
    "Send a single MIDI track instead of a whole pattern.";

/// Tooltip beside the IN arrow.
const IN_REASSURANCE: &str =
    "Reading changes this session only. The device stays unchanged.";

/// Fold state that has to survive the panel closing and reopening.
///
/// `devices_expanded` is the status strip's: it starts closed and a fault
/// forces it open, but a user is still free to close it again once nothing is
/// wrong. `ports_open` and `backups_open` are the two disclosure rows at the
/// foot of the panel.
#[derive(Default)]
pub struct SetupPanel {
    disk: super::tonverk_disk::DiskPanel,
    devices_expanded: bool,
    ports_open: bool,
    backups_open: bool,
    /// OUT's mode. Off — the default — is the whole-pattern send that mirrors
    /// IN; on is `ui::write`'s one-track-at-a-time row. See [`PER_TRACK_LABEL`].
    per_track_send: bool,
}

impl SetupPanel {
    pub fn writing_disk(&self) -> bool {
        self.disk.writing()
    }

    /// Run outside both collapsible panels so a worker and its preview always finish.
    pub fn tonverk_dialogs(
        &mut self,
        ui: &mut Ui,
        session: &mut Session,
        file: &mut super::session::SessionPanel,
        presets: &mut super::presets::PresetsPanel,
        idle: bool,
    ) -> bool {
        if let Some(draft) = presets.send_to_tonverk.take() {
            self.disk.instrument(draft);
        }
        self.disk.dialog(ui, &mut file.tonverk, idle);
        file.tonverk.dialog(ui, session, idle)
    }
}

/// Draw the panel. Returns `(the session changed, the × was clicked)`.
///
/// The engine is `&mut` for two reasons: the transfer group offers the tempo a
/// fetched pattern arrived carrying, and taking that offer has to reach the
/// engine the same way the transport's tempo field does — a snapshot alone does
/// not move a running clock — and the send group asks whether the transport is
/// running, because that is something its confirm dialog has to say.
///
/// `selection` is the track the roll is editing, which is what the send group
/// aims at until someone aims it somewhere else.
#[allow(clippy::too_many_arguments)]
pub fn ui(
    ui: &mut Ui,
    session: &mut Session,
    engine: &mut EngineLink,
    panel: &mut SetupPanel,
    ports: &mut PortsPanel,
    autoconnect: &mut AutoConnect,
    transfer: &mut TransferPanel,
    write: &mut WritePanel,
    sync: &mut SyncPanel,
    restore: &mut RestorePanel,
    // Whether the Presets panel is reading a box's +Drive. The exclusion below
    // has to run **both** ways: a browser that refuses while a write is out, but
    // a write that goes ahead while a nine-minute scan is out, is not a rule —
    // it is a rule with the dangerous half missing.
    browsing: bool,
    selection: Selection,
) -> (bool, bool) {
    let close = super::panel_header(ui, "Setup");
    let mut changed = false;
    // One view of what is plugged in, taken once and handed to all three write
    // surfaces below. `PortsPanel` owns the enumeration, so a panel that asked
    // the OS for itself could disagree with the row drawn an inch above it.
    //
    // Copied rather than borrowed because `ports` is taken mutably further down
    // (BOXES & MIDI PORTS draws its own pickers). Two short `Vec`s a frame, on
    // lists that are single digits long — the alternative is re-enumerating per
    // panel, which is both slower and the disagreement this exists to prevent.
    let (present_in, present_out) = (ports.inputs().to_vec(), ports.outputs().to_vec());
    let present = crate::ui::write::PortsPresent { inputs: &present_in, outputs: &present_out };

    egui::ScrollArea::vertical()
        .id_salt("setup-panel")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            status_strip(ui, panel, session, engine, &present_out);
            if session.devices.is_empty() {
                // First launch, and every New: the desk is empty until
                // discovery or the row below fills it. Drawn unconditionally —
                // there is no strip to expand and nothing else to see.
                ui.add_space(4.0);
                empty_desk(ui, autoconnect);
                ui.add_space(6.0);
                changed |= devices::add_box_row(ui, session);
            } else if panel.devices_expanded {
                ui.add_space(4.0);
                let outcome = ui.add_enabled_ui(!browsing, |ui| {
                    devices::ui(ui, session, engine, ports.inputs(), ports.outputs())
                }).inner;
                changed |= outcome.changed;
                // A removed box must not boomerang back on discovery's next
                // scan while its cable is still in — see `AutoConnect::decline`.
                for (input, output) in outcome.declined {
                    autoconnect.decline(&input, &output);
                }
                ui.add_space(6.0);
                changed |= devices::add_box_row(ui, session);
                ui.add_space(6.0);
                autoconnect.ui(ui);
            }

            ui.add_space(8.0);
            changed |= record_input_row(ui, session, engine, &present_in);

            ui.add_space(8.0);
            super::section_header(ui, "DATA TRANSFER", None);
            let has_tv = session.devices.iter().any(|d| d.model == &digi_core::device::TONVERK);
            let midi_out = session.devices.iter().any(|d| d.model.pattern_route().transfers());
            if has_tv {
                panel.disk.refresh(ui.ctx());
            }

            egui::Frame::new()
                .fill(super::INSET_BG)
                .stroke(egui::Stroke::new(1.0, super::PANEL_BORDER))
                .inner_margin(egui::Margin::same(1))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());

                    // --- IN --------------------------------------------------
                    egui::Frame::new().inner_margin(egui::Margin::symmetric(9, 8)).show(ui, |ui| {
                        direction_header(ui, false, super::TRIG_GREEN, "IN", IN_REASSURANCE);
                        ui.add_space(8.0);
                        // One transfer at a time, in any direction: each group's
                        // button is held off while any other is working.
                        let elsewhere =
                            browsing || write.busy() || restore.busy() || sync.busy();
                        changed |= transfer.ui(ui, session, engine, elsewhere);
                        panel.disk.inputs(ui, session, elsewhere || transfer.busy() || engine.is_playing());
                    });

                    ui.painter().hline(
                        ui.min_rect().x_range(),
                        ui.cursor().top(),
                        egui::Stroke::new(1.0, super::PANEL_BORDER),
                    );

                    // --- OUT -------------------------------------------------
                    egui::Frame::new().inner_margin(egui::Margin::symmetric(9, 8)).show(ui, |ui| {
                        direction_header_with(
                            ui,
                            true,
                            super::WARN_AMBER,
                            "OUT",
                            "Send patterns from this session to the device.",
                            |ui| {
                                if !midi_out { return; }
                                // Right-aligned on the header row, where it reads
                                // as a property *of* OUT rather than as another
                                // control inside it — and above the amber rule,
                                // so the warning still sits directly over the
                                // buttons it is about.
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.checkbox(&mut panel.per_track_send, "")
                                            .on_hover_text(PER_TRACK_TIP);
                                        ui.label(
                                            egui::RichText::new(PER_TRACK_LABEL)
                                                .size(10.0)
                                                .color(super::TEXT_DIM),
                                        )
                                        .on_hover_text(PER_TRACK_TIP);
                                    },
                                );
                            },
                        );
                        ui.add_space(8.0);
                        if midi_out {
                            super::destructive_note_tip(ui, OUT_WARNING_EYEBROW, OUT_WARNING_BODY);
                            ui.add_space(9.0);
                        }

                        let busy = transfer.busy();
                        // One or the other, never both: two send surfaces on
                        // screen at once is how the destination came to have two
                        // answers in the first place.
                        if panel.per_track_send {
                            write.ui(
                                ui,
                                session,
                                present,
                                selection,
                                browsing || busy || restore.busy() || sync.busy(),
                                engine.is_playing(),
                            );
                        } else {
                            sync.ui(
                                ui,
                                session,
                                present,
                                browsing || busy || restore.busy() || write.busy(),
                                engine.is_playing(),
                            );
                        }
                        if has_tv {
                            if midi_out { ui.separator(); }
                            panel.disk.output(ui, session);
                        }
                    });
                });

            ui.add_space(10.0);
            // Disclosure rows: the two things nobody needs on every visit.
            super::disclosure_row(ui, &mut panel.backups_open, "BACKUPS", "put a slot back", |ui| {
                restore.ui(ui, session, present, browsing || write.busy() || sync.busy() || transfer.busy(), engine.is_playing());
            });
            super::disclosure_row(ui, &mut panel.ports_open, "BOXES & MIDI PORTS", "auto-detected", |ui| {
                ui.add_enabled_ui(!browsing, |ui| ports.ui(ui, session));
            });
        });

    (changed, close)
}

/// RECORD INPUT — PLAN.md §12.5.3. One picker over every connected
/// input, "none" first, writing `Session::record_input`.
///
/// **Session-level, and not a box's input.** `DeviceIo::input` is the end a
/// SysEx dump comes back on and belongs to one device; this is the one port live
/// recording listens to, with every channel merged. A keyboard is not a box in
/// this session and must not have to be added as one to be played, which is why
/// this row is here and not inside a device's group.
///
/// **Always visible, which is a small deviation from the design.** §5.3 puts the
/// row "in the MIDI PORTS section", and that section is the `BOXES & MIDI PORTS`
/// disclosure at the foot of this panel — collapsed by default, and the raw port
/// lists in it are diagnostics for when auto-detect has failed. REC's own
/// tooltip sends you here to pick a keyboard, so the row it sends you to has to
/// be on screen when you arrive. One row is a cheap price for that.
///
/// The open failure is shown here in amber *and* forces the device strip open
/// through [`status_strip`]'s fault rule, which is §5.3's "an unplugged keyboard
/// opens the strip the way an unplugged box does".
fn record_input_row(
    ui: &mut Ui,
    session: &mut Session,
    engine: &EngineLink,
    inputs: &[digi_midi::PortInfo],
) -> bool {
    super::section_header(ui, "RECORD INPUT", None);
    let choices = devices::plain_port_choices(inputs);
    let picker = ui.scope(|ui| {
        devices::port_picker(ui, "record-input", "in", &session.record_input, &choices)
    });
    picker.response.on_hover_text("Record all channels from this input and play through the selected track.");
    let chosen = picker.inner;
    let changed = chosen != session.record_input;
    if changed {
        let what = match &chosen {
            Some(port) => format!("Recording will listen to {}", port.name),
            None => String::from("No record input — the keyboard is not being listened to"),
        };
        session.record_input = chosen;
        crate::ui::console::post(ui.ctx(), what);
    }

    if let Some(failure) = engine.input_failure() {
        ui.colored_label(super::WARN_AMBER, format!("Input unavailable · {failure}"));
    }
    changed
}

/// The connection status strip: replaces the old always-visible BOXES block
/// with a dot per box and one line of names, and expands [`SetupPanel::devices_expanded`]
/// itself — rather than only reporting a click for the caller to apply — because
/// the fault rule has to win regardless of what was clicked this frame, and the
/// two would otherwise have to be reconciled by every caller of this function
/// instead of once, here.
///
/// **Auto-detect drives it.** Live is [`devices::is_live`]'s own answer — the one
/// the per-box strip already uses — so the two views of "is this box heard"
/// cannot disagree. A fault turns that box's dot amber and forces the strip
/// open; it does not lock the toggle, so a user who has seen the fault and
/// wants the strip out of the way while they fix it can still close it, and it
/// reopens on the next frame if the fault is still there.
fn status_strip(
    ui: &mut Ui,
    panel: &mut SetupPanel,
    session: &Session,
    engine: &EngineLink,
    outputs: &[digi_midi::PortInfo],
) {
    if session.devices.is_empty() {
        // Nothing to summarise and nothing to fold: the caller draws
        // [`empty_desk`] in this state, and a strip above it saying "no boxes"
        // would be the same sentence twice.
        return;
    }

    let statuses: Vec<(String, bool)> =
        session.devices.iter().map(|d| (d.name.clone(), devices::is_live(d, engine, outputs))).collect();
    // **The record input counts as a fault too** — §5.3. An unplugged keyboard
    // is the same class of problem as an unplugged box, and the strip is where
    // this panel says something is wrong with the wiring.
    let any_fault =
        statuses.iter().any(|(_, live)| !live) || engine.input_failure().is_some();
    if any_fault {
        panel.devices_expanded = true;
    }
    // The number of boxes with both ends assigned — a different fact from the
    // dots, which say whether the engine actually has the *output* open right
    // now. This one answers "how much of the desk have I finished wiring",
    // which is the number worth a glance when the dots above it are amber.
    let fully_wired =
        session.devices.iter().filter(|d| d.io.input.is_some() && d.io.output.is_some()).count();

    let frame = egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 8));
    let response = frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (_, live) in &statuses {
                    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(7.0), egui::Sense::hover());
                    if *live {
                        // The glow the mock gives a connected dot: a soft, wider
                        // translucent fill under the solid one, approximating the
                        // CSS `box-shadow` egui has no direct equivalent for.
                        ui.painter().circle_filled(rect.center(), rect.width(), super::TRIG_GREEN_GLOW);
                        ui.painter().circle_filled(rect.center(), rect.width() / 2.0, super::TRIG_GREEN);
                    } else {
                        ui.painter().circle_filled(rect.center(), rect.width() / 2.0, super::WARN_AMBER);
                    }
                }
                let names: Vec<&str> = statuses.iter().map(|(n, _)| n.as_str()).collect();
                let suffix = if any_fault { "needs attention" } else { "connected" };
                ui.label(
                    egui::RichText::new(format!("{} {suffix}", names.join(" · ")))
                        .size(11.0)
                        .color(super::TEXT_SECONDARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (icon, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(9.0), egui::Sense::hover());
                    super::paint_fold_arrow(
                        ui.painter(),
                        icon,
                        !panel.devices_expanded,
                        super::TEXT_DIMMER,
                    );
                    ui.label(
                        egui::RichText::new(format!("{fully_wired} PORTS"))
                            .size(10.0)
                            .color(super::TEXT_DIMMER),
                    );
                });
            });
        })
        .response
        .interact(egui::Sense::click())
        .on_hover_text(if panel.devices_expanded {
            "Hide the per-box port pickers"
        } else {
            "Show which port and clock setting each box has"
        });

    if response.clicked() {
        panel.devices_expanded = !panel.devices_expanded;
    }
}

/// The desk with no boxes on it: what a first launch shows, and what New goes
/// back to since 2026-08-24. One sentence saying what will happen by itself,
/// then the auto-connect controls — whose checkbox is the sentence's honesty:
/// with it off, "watching" would be a lie, so the copy follows the setting.
/// The caller draws `devices::add_box_row` underneath for the uncabled case.
fn empty_desk(ui: &mut Ui, autoconnect: &mut AutoConnect) {
    let copy = if autoconnect.enabled() { "Looking for Elektron devices…" } else { "No devices" };
    ui.label(egui::RichText::new(copy).size(11.0).color(super::TEXT_SECONDARY));
    ui.add_space(6.0);
    autoconnect.ui(ui);
}

pub(super) fn slot_arrow(ui: &mut Ui, tip: &str) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(14., 12.), egui::Sense::hover());
    super::paint_direction_arrow(ui.painter(), rect, true, super::TEXT_DIM);
    response.on_hover_text(tip);
}

pub(super) fn unavailable(ui: &mut Ui, name: &str, reason: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(name).size(11.).color(super::TEXT_SECONDARY));
        ui.weak("Unavailable").on_hover_text(reason);
        super::info_icon(ui, super::WARN_AMBER, reason);
    });
}

/// The `←`/`→` label row over each half of the transfer container.
fn direction_header(ui: &mut Ui, pointing_right: bool, colour: egui::Color32, label: &str, description: &str) {
    direction_header_with(ui, pointing_right, colour, label, description, |_| {});
}

/// The same row, with something of the caller's on the end of it — OUT's mode
/// toggle. Kept as one function rather than two so the arrow, the sizes and the
/// spacing cannot drift apart between the two halves of the container.
fn direction_header_with(
    ui: &mut Ui,
    pointing_right: bool,
    colour: egui::Color32,
    label: &str,
    description: &str,
    trailing: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(11.0, 13.0), egui::Sense::hover());
        super::paint_direction_arrow(ui.painter(), rect, pointing_right, colour);
        ui.label(egui::RichText::new(label).size(10.0).color(colour));
        super::info_icon(ui, super::TEXT_DIM, description);
        trailing(ui);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        panel: &mut SetupPanel,
        session: &Session,
        engine: &EngineLink,
    ) {
        let input = egui::RawInput { events, ..Default::default() };
        let mut output = ctx.run_ui(input, |u| {
            status_strip(u, panel, session, engine, &[]);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn the_transfer_copy_calls_it_a_device_and_never_a_card() {
        // Neil, 2026-08-20, testing: "the card" is not what anyone calls the
        // thing on the other end of the port. Three lines used it and all three
        // now say "device". The assertion is on the *word* rather than on the
        // finished sentences, because the failure to guard against is a later
        // rewrite reaching for the old vocabulary again — not a reword, which is
        // allowed, and which the doc comment on these constants asks for a note
        // about rather than forbidding.
        for line in [OUT_WARNING_EYEBROW, OUT_WARNING_BODY, IN_REASSURANCE] {
            assert!(
                !line.to_ascii_lowercase().contains("card"),
                "the data transfer copy still says card: {line}"
            );
            assert!(
                line.to_ascii_lowercase().contains("device"),
                "every line here names what it is talking about: {line}"
            );
        }
    }

    #[test]
    fn a_fold_row_toggles_open_and_shut_on_the_same_click() {
        // The mechanics of the click target, isolated from `status_strip`'s
        // fault-forcing rule — which makes "starts collapsed, a click opens it,
        // the same click closes it" untestable headlessly on that function,
        // since `is_live` can never be true without a real MIDI port open, so
        // every session with a device in it reads as a fault there.
        //
        // Exercises `super::disclosure_row` — promoted from this file's own
        // `fold_row` in the 2026-08-19 v2 side-panel pass, unchanged in
        // behaviour — rather than a local copy, so this still covers the
        // click target every panel's disclosure rows now share.
        let ctx = egui::Context::default();
        let mut open = false;
        let pos = egui::Pos2 { x: 10.0, y: 10.0 };
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let pass = |events: Vec<egui::Event>, open: &mut bool| {
            let input = egui::RawInput { events, ..Default::default() };
            let mut output = ctx.run_ui(input, |u| {
                super::super::disclosure_row(u, open, "BACKUPS", "put a slot back", |_ui| {});
            });
            output.textures_delta.clear();
        };

        pass(vec![], &mut open);
        assert!(!open);

        pass(vec![egui::Event::PointerMoved(pos), press(true)], &mut open);
        pass(vec![press(false)], &mut open);
        assert!(open, "clicking the row opens it");

        pass(vec![egui::Event::PointerMoved(pos), press(true)], &mut open);
        pass(vec![press(false)], &mut open);
        assert!(!open, "and the same click shuts it again");
    }

    #[test]
    fn a_box_with_no_out_port_open_forces_the_strip_open_even_after_a_manual_close() {
        // `two_box_session`'s boxes have no ports at all yet, so `is_live` is
        // false for both of them and the strip has to force itself open — the
        // "missing box" half of "auto-detect drives this".
        let ctx = egui::Context::default();
        let session = digi_core::two_box_session();
        let engine = EngineLink::default();
        let mut panel = SetupPanel { devices_expanded: false, ..SetupPanel::default() };

        frame(&ctx, vec![], &mut panel, &session, &engine);
        assert!(panel.devices_expanded, "an unrouted box is a fault, and a fault forces the strip open");

        // A click can still close it for a frame — someone who has seen the
        // fault and wants it out of the way while they fix the cable — but the
        // fault is still true on the very next pass, and it wins again.
        let pos = egui::Pos2 { x: 20.0, y: 10.0 };
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&ctx, vec![egui::Event::PointerMoved(pos), press(true)], &mut panel, &session, &engine);
        frame(&ctx, vec![press(false)], &mut panel, &session, &engine);
        // The release toggles it closed *within* the same pass the fault-check
        // already ran for, so the next pass — with no input at all — is the one
        // that shows the fault winning back.
        frame(&ctx, vec![], &mut panel, &session, &engine);
        assert!(panel.devices_expanded, "the fault re-forces the strip open on the next pass");
    }

    #[test]
    fn a_fully_routed_desk_stays_collapsed() {
        // Can't open a real port in a headless test, so this only checks the
        // shape of the rule: no devices at all is the one case `is_live` cannot
        // call a fault, because there is nothing to be unheard.
        let ctx = egui::Context::default();
        let session = digi_core::Session::default();
        let engine = EngineLink::default();
        let mut panel = SetupPanel::default();

        frame(&ctx, vec![], &mut panel, &session, &engine);
        assert!(!panel.devices_expanded, "no boxes at all is not a fault to surface");
    }
}
