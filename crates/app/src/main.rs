// Release builds on Windows are GUI apps, not console apps.
//
// Without this the linker marks the exe as a console subsystem binary, and every
// launch — from the Start menu, from the desktop shortcut, from the installer's
// "run now" tick — opens a black cmd window alongside the real one and keeps it
// there for the life of the process. It is the single most obvious way a
// packaged Rust GUI app looks broken, and it is invisible until someone runs the
// installed build rather than `cargo run`.
//
// Gated on `debug_assertions` so a debug build stays a console app: this crate
// prints nothing itself, but a panic message going to a window that closes with
// the process is the difference between a debuggable crash and a silent one.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use digi_core::device::PortRef;
use digi_core::history::{Content, History};
use digi_roll_studio::engine::EngineLink;
use digi_roll_studio::record::Recorder;
use digi_roll_studio::ui::autoconnect::AutoConnect;
use digi_roll_studio::ui::console::Console;
use digi_roll_studio::ui::edit::EditPanel;
use digi_roll_studio::ui::generate::GeneratePanel;
use digi_roll_studio::ui::harmony::HarmonyPanel;
use digi_roll_studio::ui::pianoroll::PianoRoll;
use digi_roll_studio::ui::ports::PortsPanel;
use digi_roll_studio::ui::presets::PresetsPanel;
use digi_roll_studio::ui::rail::{self, Sidebars};
use digi_roll_studio::ui::restore::RestorePanel;
use digi_roll_studio::ui::session::SessionPanel;
use digi_roll_studio::ui::setup::SetupPanel;
use digi_roll_studio::ui::song::SongPanel;
use digi_roll_studio::ui::sync::SyncPanel;
use digi_roll_studio::ui::tracks::Selection;
use digi_roll_studio::ui::transfer::TransferPanel;
use digi_roll_studio::ui::write::WritePanel;
use digi_roll_studio::ui::{edit, setup, tools, transport, workspace};
use eframe::egui;

#[derive(Default)]
struct App {
    /// The session model from Phase 2. Opens **empty** — no boxes — and the
    /// desk fills itself: auto-connect adds a row per Elektron it identifies
    /// (usually within its first 3 s scan), and Setup's "Add a box" covers a
    /// desk with no hardware on it. Opening on a hardcoded DT2+DN2 — the
    /// launch state until 2026-08-24 — meant every first run started with two
    /// red faults, and a third supported model would have made it three.
    session: digi_core::Session,
    /// The engine thread, and the ports it is sending to.
    engine: EngineLink,
    roll: PianoRoll,
    workspace: workspace::Workspace,
    ports: PortsPanel,
    /// The fetch group of the Setup panel: which slot each box is pulling, and
    /// the last answer it got.
    transfer: TransferPanel,
    /// The send group beneath it: the smallest of the three things in this app
    /// that can store bytes on a box — one track of one slot.
    write: WritePanel,
    /// The biggest: every track of the session onto every box, behind one
    /// dialog and one backup per slot.
    sync: SyncPanel,
    /// Which of the two dangerous groups in the Setup panel are folded open.
    setup: SetupPanel,
    /// Gives an unclaimed Elektron port to a box that has none, on launch and
    /// when one is plugged in. Never moves a port anyone picked by hand.
    autoconnect: AutoConnect,
    /// The backups group under that — the other one, and the bigger of the two:
    /// a restore replaces a whole slot rather than one track of it.
    restore: RestorePanel,
    /// Which of the 32 tracks the roll is editing.
    selection: Selection,
    /// Which side panels are open, and which tool the left one shows.
    bars: Sidebars,
    /// The strip along the window's floor, and the log behind it. See
    /// `ui::console` for why the TRACKS pane no longer says these things
    /// itself.
    console: Console,
    /// The rail's fourth slot: save and open the session file, and the close
    /// guard that stops the window taking unsaved work with it.
    session_file: SessionPanel,
    /// The rail's *first* slot, real since Phase 9: velocity, length, PROB,
    /// swing, duplicate bar, clear, transpose, the p-lock lane list, and MIDI
    /// files.
    edit: EditPanel,
    /// The rail's *second* slot, real since Phase 11: the key the roll tints by,
    /// chord draw, and harmonising a selection.
    harmony: HarmonyPanel,
    /// The rail's *third* slot: genre, progression, feel, seed, and the row list
    /// of parts a press of Generate writes into the session — see
    /// `ui::generate`'s header for why that press never touches a box on its
    /// own.
    generate: GeneratePanel,
    /// The rail's *fifth* slot, real since 2026-08-22: the arrangement — rows of
    /// scenes, ROW PLAY COUNT, ROW LENGTH and ROW MUTE, and the SONG/PATTERN
    /// mode it shares with the transport bar.
    song: SongPanel,
    presets: PresetsPanel,
    mixer: digi_roll_studio::ui::mixer::MixerPanel,
    /// Undo and redo, over the music only. `core::history` has the argument for
    /// where that line is; the shell's job is the two calls below that decide
    /// where one step ends.
    history: History,
    /// Live recording's UI-thread half — REC, QUANT, and the open take. Owned
    /// by the shell rather than by the transport bar because a take outlives any
    /// one frame of that widget, and because the commit guard below has to be
    /// able to ask whether one is running.
    recorder: Recorder,
}

impl App {
    // Both Song and Scenes can open this modal. Apply already owns the
    // history step and publishes the session before selecting its new row.
    fn song_import_dialog(&mut self, ui: &mut egui::Ui) {
        if self.song.import_mut().dialog_ui(
            ui,
            &mut self.session,
            &mut self.history,
            &mut self.engine,
        ) {
            self.session_file.mark_edited(true);
            self.roll.clear_selection();
            self.workspace.cancel_gesture();
        }
    }
}

impl eframe::App for App {
    fn on_exit(&mut self) {
        // A platform shutdown may bypass the window close request. Flush
        // edits still inside the debounce interval, never a declined copy.
        if self.session_file.autosave_pending() && self.session_file.recovery_offer().is_none() {
            self.session_file.autosave_now(&self.session);
        }
    }

    // egui 0.36 replaced `App::update(&Context)` with `App::ui(&mut Ui)`, and
    // folded `SidePanel` into `Panel`. Panels now nest inside a Ui rather than
    // being hung off the Context.
    //
    // **The order the panels are added is the layout.** The first is the
    // outermost, so the transport goes in first and spans the window above
    // everything; then the rail, which cannot be hidden; then the two panels that
    // can be; then the workspace takes what is left. `ui::mod` draws it.
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Anything that edits the session sets this, and one snapshot goes to the
        // engine at the end of the frame. One snapshot, not one per edit: the
        // engine takes a whole session at a time so the boxes can never pick up
        // halves of an edit (PLAN.md §4).
        let mut edited = false;
        // **The history moved, which is not the same as an edit.** An undo changes
        // the session and has to reach the engine and the dirty flag, but the shell
        // must not record a step for it — see `edit::Outcome::stepped`.
        let mut stepped = false;

        // **The content as of before this frame, and the order matters.** `Session`
        // is copy-on-write, so holding this is what makes the frame's first edit
        // *clone* the pattern it touches rather than mutating it in place — taking
        // the snapshot afterwards would hand the history a view of the edit it was
        // meant to be the "before" of.
        //
        // Only while no step is open: a drag's second and later frames need none,
        // and skipping them is what keeps a forty-frame gesture from cloning a
        // pattern forty times.
        let before = (!self.history.is_open()).then(|| Content::of(&self.session));

        // **The engine owns which scene is sounding, and this follows it.** A
        // scene change is taken at a boundary the engine decides, so the model's
        // `current_scene` is a report of what the boxes are doing rather than a
        // control. Copying it here is what makes the patterns pane and the roll
        // land on the patterns that are now playing the moment the switch goes
        // past, without either of them knowing scenes exist. It is not an edit:
        // the engine is where the number came from.
        let sounding = self.engine.playing_scene();
        if sounding < self.session.scenes.len() {
            self.session.current_scene = sounding;
        }

        // The two write groups' workers talk to the window, not to the panel they
        // are drawn in: each blocks on a confirm dialog, and the Setup panel can be
        // closed. Polled and drawn here so closing that panel mid-write cannot
        // strand a thread on a question nobody can be shown.
        self.write.tick(ui);
        self.sync.tick(ui);
        self.restore.tick(ui);

        // **The close guard, and it has to be here.** `App::on_exit` runs after
        // the decision to close has been taken, so it can tidy up but cannot
        // refuse; egui reports the request as viewport input and `CancelClose`
        // withdraws it. Drawn from the shell rather than from the Session panel
        // for the same reason the two write workers are: that panel can be
        // closed, and a question nobody can be shown is a window that will not
        // shut.
        if ui.ctx().input(|i| i.viewport().close_requested())
            && (self.setup.writing_disk() || !self.session_file.allow_close())
        {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if self.session_file.guard_ui(ui, &self.session) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }

        // Cmd+Z and Cmd+Shift+Z, read here rather than in the Edit panel because
        // that panel can be closed and a shortcut that only works while a panel is
        // showing is a shortcut nobody finds. Same reason the close guard is here.
        stepped |= edit::shortcuts(ui, &mut self.session, &mut self.roll, &mut self.history);

        // The spacebar, read here for the same reason and *before* the bar is
        // drawn: PLAY is disabled while the transport runs, so taking the key
        // first is what lets one frame both start the transport and draw the
        // button as unavailable. It changes the engine, never the session, so it
        // joins neither `edited` nor `stepped`.
        transport::shortcuts(
            ui,
            &mut self.engine,
            &self.session,
            &mut self.recorder,
            self.selection,
        );

        // **The recorder, after the keys and before anything draws.** After, so
        // R-while-stopped can arm and start the transport in the same frame that
        // reads the key. Before, so a note played this frame is already in the
        // track when the roll paints it rather than a frame later.
        //
        // It reports an edit the way a panel does, and it opens its own history
        // step off `before` — a take is one undo step, and the guard further
        // down is what keeps that step open across the frames of the take.
        edited |= self.recorder.tick(
            ui.ctx(),
            &mut self.engine,
            &mut self.session,
            self.selection,
            &mut self.history,
            before.as_ref(),
        );

        // The rail's letters — E, H, G, S, K — and Cmd+S, read here for exactly
        // the same reason and in the same place: a key that only works while the
        // panel it belongs to is open is a key nobody finds. Neither is an edit.
        // The rail's letters move which panel is showing, which is desk state;
        // the save writes the session out and reports what happened in the
        // console, since with the Session panel closed there is nowhere else it
        // could say so.
        //
        // Bare letters first, then the command chord: they cannot collide (each
        // read matches its modifiers exactly, so S and Cmd+S are different keys),
        // and reading the rail first is what lets a letter and a save land in the
        // same frame without either eating the other's event.
        rail::shortcuts(ui, &mut self.bars, &self.session);
        self.session_file.save_shortcut(ui.ctx(), &self.session);

        // **Auto-connect, before the panels are drawn.** It may give a box its
        // ports, and a strip drawn from the old routing would be a frame behind —
        // the same reason `PortsPanel::poll` asks for a repaint when a handshake
        // lands. Held off while anything is talking to a box: those hold the
        // ports open, and re-enumerating underneath one is not a state to be
        // good at.
        //
        // Its answer reaches the engine and the dirty flag the way `edited`
        // does, because a routing change has to reach the engine or the box
        // would be bound and silent until the next note moved — but it is kept
        // as its own flag rather than folded in, because it is the one change in
        // this app that no person made, and `session_file` below is the one
        // place that difference matters.
        edited |= digi_roll_studio::ui::devices::poll_patch_reads(&mut self.session, ui.ctx());
        let identified = self.ports.poll(&mut self.session, ui.ctx());
        let talking = self.transfer.busy()
            || self.write.busy()
            || self.restore.busy()
            || self.sync.busy()
            || self.mixer.busy()
            || self.presets.busy()
            || digi_roll_studio::ui::devices::patch_reads_busy()
            || self.ports.busy();
        let reconnected =
            self.autoconnect
                .tick(&mut self.session, &mut self.ports, talking, ui.ctx())
                || identified;

        // The ports as of the last enumeration, for rebinding a session off
        // disk. The cached list rather than a fresh one: it is what every other
        // view of the desk uses, so a load agrees with what Setup is showing.
        // **After auto-connect**, because that is now the thing that moves the
        // list most often — Setup's Refresh is no longer the only one, and
        // reading it first would rebind a loaded session against ports that
        // were enumerated a frame ago.
        let available_in: Vec<PortRef> = self
            .ports
            .inputs()
            .iter()
            .map(|p| PortRef {
                id: p.id.clone(),
                name: p.name.clone(),
            })
            .collect();
        let available_out: Vec<PortRef> = self
            .ports
            .outputs()
            .iter()
            .map(|p| PortRef {
                id: p.id.clone(),
                name: p.name.clone(),
            })
            .collect();

        self.mixer
            .tick(&self.session, &available_in, &available_out, ui.ctx());

        // **Both of these panels get an explicit frame, and it is a zero-margin
        // one.** `egui::Panel`'s default frame carries `Margin::symmetric(8, 2)`
        // *outside* the `Ui` the body paints into, so a bar or a rail that fills
        // its own `Ui` edge to edge still leaves a sliver of the theme's default
        // panel fill around it — a pale seam under the transport bar and down the
        // rail's outer edge, at exactly the two places the v2 design puts a 1px
        // border. Each body already paints its own background (`transport::ui`
        // fills `PANEL_BG_RAISED` and draws the bar's bottom border, `rail::ui`
        // fills `INSET_BG`), so the frame here only has to get out of the way;
        // the fill is repeated on the rail's so a resize frame cannot flash the
        // default colour before the body has drawn.
        egui::Panel::top("transport")
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                edited |= transport::ui(
                    ui,
                    &mut self.engine,
                    &mut self.session,
                    &mut self.bars.setup_open,
                    // The song-import dialog lives on the SongPanel; the
                    // transport's scene popup shares it (§5.1's two entry
                    // points, one dialog).
                    self.song.import_mut(),
                    &mut self.recorder,
                    self.selection,
                );
            });

        // **The console takes the window's floor before the rail takes its
        // column**, so the strip runs the full width rather than stopping where
        // the centre column starts — a log that changed width when a tool panel
        // opened would read as part of that panel. `exact_size`, for the tool
        // panel's reason: this is a fixed strip plus, when it is open, a bounded
        // scrollback, and an auto-sizing panel with a `ScrollArea` in it takes
        // everything it can see.
        //
        // **Whatever it takes, it takes from the roll and never from the TRACKS
        // grid.** That is the whole point of it being here rather than inside
        // the pane, whose height is fixed and whose rows are the thing worth
        // protecting.
        egui::Panel::bottom("console")
            .exact_size(self.console.height())
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.console.ui(ui));

        // 86px, not 88: `design_handoff_digi_roll_ui_v2/README.md` §2b and its
        // sizes table both say 86, and the rail's rows are drawn to that width.
        egui::Panel::left("rail")
            .exact_size(86.0)
            .frame(egui::Frame::NONE.fill(digi_roll_studio::ui::INSET_BG))
            .show(ui, |ui| rail::ui(ui, &mut self.bars));

        // Both side panels are opened and closed the same way, and both need the
        // same dance: `show_collapsible` holds a `&mut` to the open flag for the
        // whole call — including drag-to-collapse, which it uses to set it — so
        // the panel's own × cannot touch it. Each body reports the click instead,
        // and it is applied here, after the borrow has gone.
        let tool = self.bars.tool;
        let mut tool_open = self.bars.tool_open;
        // 330px — the v2 width for the left panel (§2c's body-columns table).
        // Grew from 272 with the panels themselves: the slider rows are now
        // `[ label 62px ][ track flex:1 ][ value 38px ]`, and at 272 the track
        // between the two fixed ends was down to a stub.
        //
        // **`exact_size`, not `default_size`, and that is load-bearing.**
        // `default_size` sets only the *initial* width and leaves the maximum
        // unbounded. A v2 section header ends in a `Separator` and the panels
        // are full of plain labels, and both of those ask for every pixel they
        // can see — so an unbounded panel got all of them: the tool panel grew
        // over the roll, over Setup, over the whole centre column, which is the
        // one thing this layout may never do. The roll is always visible.
        //
        // Pinning it also fixes the second half of the same bug. A label only
        // wraps against a known width; in an auto-sizing panel there is none,
        // so the prose ran off the edge and was clipped rather than wrapped.
        // 330px is §2c's own figure for this column, so the spec width and the
        // width that makes the text behave are the same number.
        // Kit builder uses a wider bounded workspace while retaining room for Setup.
        let panel = egui::Panel::left("tools")
            .exact_size(if tool == digi_roll_studio::ui::rail::Tool::Presets {
                (ui.available_width() - 100.0 - if self.bars.setup_open { 320.0 } else { 0.0 })
                    .clamp(330.0, 1100.0)
            } else if tool == digi_roll_studio::ui::rail::Tool::Mixer {
                // Give patch names and graphical readouts room while keeping
                // the centre usable on smaller windows.
                (ui.available_width() - 300.0 - if self.bars.setup_open { 320.0 } else { 0.0 })
                    .clamp(330.0, 420.0)
            } else {
                330.0
            })
            .show_collapsible(ui, &mut tool_open, |ui| {
                tools::ui(
                    ui,
                    tool,
                    &mut self.session_file,
                    &mut self.edit,
                    &mut self.harmony,
                    &mut self.generate,
                    &mut self.song,
                    &mut self.presets,
                    &mut self.mixer,
                    // One desk, one person: the +Drive browser joins the rule
                    // the four Setup groups already hold over each other.
                    self.transfer.busy()
                        || self.write.busy()
                        || self.sync.busy()
                        || self.restore.busy()
                        || self.autoconnect.busy()
                        || self.ports.busy()
                        || digi_roll_studio::ui::devices::patch_reads_busy(),
                    &mut self.session,
                    &mut self.engine,
                    self.selection,
                    &mut self.roll,
                    &mut self.history,
                    &available_in,
                    &available_out,
                )
            });
        let tool_outcome = panel.map(|r| r.inner).unwrap_or_default();
        if let Some(selection) = tool_outcome.selection {
            if self.selection != selection {
                self.roll.clear_selection();
                self.workspace.cancel_gesture();
            }
            self.selection = selection;
        }
        self.bars.tool_open = tool_open && !tool_outcome.close;
        if !self.bars.tool_open || tool != digi_roll_studio::ui::rail::Tool::Presets {
            self.presets.stop_audition();
        }
        edited |= tool_outcome.edited;
        stepped |= tool_outcome.stepped;
        // **Not folded into `edited`.** A session just read off disk needs the
        // engine rebuilt around it, but it is not unsaved work — folding the two
        // together would mark a file dirty the instant it was opened.
        let mut reloaded = tool_outcome.reloaded;

        let mut setup_open = self.bars.setup_open;
        // Pinned for the same reason the tool panel is, above — §2c's 320px.
        let panel = egui::Panel::right("setup")
            .exact_size(320.0)
            .show_collapsible(ui, &mut setup_open, |ui| {
                setup::ui(
                    ui,
                    &mut self.session,
                    &mut self.engine,
                    &mut self.setup,
                    &mut self.ports,
                    &mut self.autoconnect,
                    &mut self.transfer,
                    &mut self.write,
                    &mut self.sync,
                    &mut self.restore,
                    self.presets.busy() || self.mixer.busy(),
                    self.selection,
                )
            });
        if let Some(response) = panel {
            let (changed, close) = response.inner;
            edited |= changed;
            setup_open &= !close;
        }
        self.bars.setup_open = setup_open;
        self.song_import_dialog(ui);
        edited |= self.setup.tonverk_dialogs(
            ui,
            &mut self.session,
            &mut self.session_file,
            &mut self.presets,
            !self.engine.is_playing()
                && !self.history.is_open()
                && !talking
                && !self.autoconnect.busy()
                && !self.transfer.busy()
                && !self.write.busy()
                && !self.sync.busy()
                && !self.restore.busy(),
        );

        if reloaded || stepped {
            self.workspace.cancel_gesture();
        }
        if digi_roll_studio::ui::tracks::track(&self.session, self.selection)
            .is_some_and(|t| t.children().is_some())
        {
            self.workspace
                .focus_kit_slot(self.presets.tonverk_slot(), &mut self.roll);
        }
        egui::CentralPanel::default().show(ui, |ui| {
            edited |= self.workspace.ui(
                ui,
                &mut self.session,
                &mut self.engine,
                &mut self.selection,
                &mut self.roll,
                self.recorder.take_open(),
            );
        });

        if digi_roll_studio::ui::tracks::track(&self.session, self.selection)
            .is_some_and(|t| t.children().is_some())
        {
            self.presets.focus_tonverk_slot(self.workspace.kit_slot());
        }

        // One change-tracking path, not two: the flag the engine snapshot is
        // keyed off is the flag the session file is keyed off. An undo counts —
        // it is a change relative to what is on disk.
        //
        // `settings` joins them here and nowhere else. The Generate panel's
        // settings are saved with the session (`Session::generator`), so moving
        // one is work you can lose; but no note moved, so it must not reach the
        // history step below or the engine sync under it — see `tools::Outcome`.
        // **The crash copy left behind by a previous run, offered once.** Drawn
        // from the shell for the close guard's reason and one of its own: it has
        // to be the first thing on screen at launch, and the Session panel starts
        // closed. `look_for_recovery` is called every frame and reads the disk on
        // the first one only — the shell has no other "first frame" hook, and a
        // second look would re-raise a modal that had just been answered.
        //
        // Here rather than beside the close guard because this is the first point
        // in the frame where the port lists exist: a recovered session is
        // re-pointed at the desk as it is *now*, the same as an `Open`, and the
        // list is read after auto-connect for the reason spelled out up there.
        // Accepting it counts as `reloaded` for exactly the same reasons an
        // `Open` does, and it is `reloaded` and not `edited`: `recover` sets the
        // dirty flag itself, because recovered work has still never reached a
        // file.
        if let Some(line) = self.session_file.look_for_recovery() {
            digi_roll_studio::ui::console::post(ui.ctx(), line);
        }
        reloaded |=
            self.session_file
                .recovery_ui(ui, &mut self.session, &available_in, &available_out);

        self.session_file
            .mark_edited(edited || stepped || tool_outcome.settings);
        // **Auto-connect is dirty work, but it is not work to recover.** It
        // marks the session unsaved exactly as it did before — the desk really
        // has changed — but it must not start the crash copy's clock, or a
        // launch with a box plugged in writes a copy of a session nobody has
        // touched, and the *next* launch offers it back. An offer like that
        // appears every single run and teaches you to dismiss the modal without
        // reading it, which costs you the one run it was built for.
        //
        // Nothing is lost by leaving it out: auto-connect re-adds whatever is
        // actually plugged in within a scan of the next launch, which is the
        // same argument `SessionPanel::confirm_new` makes for a New session
        // starting with no boxes at all.
        if reconnected {
            self.session_file.mark_reconnected();
        }

        // **Where an undo step begins and ends.** `begin` on the first frame of a
        // change, `commit` when the pointer comes up — so a drag across forty
        // frames is one step and a keypress is its own. A gesture that changed
        // nothing back to nothing is dropped inside `commit`. `core::history` has
        // the whole argument, including why the desk is not in it.
        //
        // A load or a history move abandons any open step rather than committing
        // it: it would be measured against music no longer in the window.
        if reloaded {
            self.presets.reset_multi();
            digi_roll_studio::ui::tracks::clear_clipboard(ui.ctx());
            self.roll.clear_selection();
            self.workspace.cancel_gesture();
            self.mixer.reset();
            self.history.clear();
            // The session on screen is a different one, so the Generate panel's
            // rows are too: it takes the settings that came with the file, or
            // its defaults if the file carries none. Told rather than left to
            // notice, because Session is the tool drawing when either path that
            // replaces a session runs — see `GeneratePanel::session_replaced`.
            self.generate.session_replaced(&self.session);
        } else if edited || reconnected {
            if let Some(before) = before {
                self.history.begin(before);
            }
        }
        // **A take holds the step open the way a drag does.** Without the
        // second clause this commits on every frame the pointer happens to be
        // up, which for a hands-on-the-keyboard take is every frame — one undo
        // step per note, and Cmd+Z would walk a bar back a note at a time
        // instead of removing the take. `Recorder::finish` commits the step
        // itself when the take ends.
        if !ui.ctx().input(|i| i.pointer.any_down()) && !self.recorder.take_open() {
            self.history.commit(&self.session);
        }

        if reloaded {
            self.engine.sync_loaded(&self.session);
        } else if edited || reconnected || stepped {
            // Also picks up a routing change — identifying a box gives it an out
            // port, and the engine has to be rebuilt around the new connection.
            self.engine.sync(&self.session);
        } else {
            self.engine.reroute(&self.session);
        }

        // **The crash copy, last thing in the frame.** After the engine sync so
        // that what reaches the disk is the session this frame settled on rather
        // than one halfway through being changed, and after `mark_edited` so the
        // edit that just happened is on the clock. Nearly every call returns
        // without touching the disk — see `ui::recovery` for the two-second
        // debounce and the twenty-second ceiling that overrides it.
        self.session_file.autosave(&self.session);
        // egui draws when something asks it to, and a debounce that fires two
        // seconds *after* the last edit has, by definition, nothing else asking.
        // Without this the copy of your last change waits for whatever happens to
        // request the next frame — which, with your hands off the keyboard, could
        // be minutes. Same argument as `console::post`'s repaint.
        if self.session_file.autosave_pending() {
            ui.ctx()
                .request_repaint_after(digi_roll_studio::ui::recovery::QUIET);
        }
    }
}

/// The window icon — mark C, the 256px master out of `icons/`.
///
/// **Not decoration: without this the app wears egui's own icon.** The default
/// `ViewportBuilder` ships a white `e` on black, so an unset icon is not the OS
/// default, it is someone else's branding.
///
/// **This does set the Dock icon on macOS, with no `.app` bundle involved — and
/// the obvious reasoning says otherwise, so it is written down.** winit's
/// `with_window_icon` really is documented "Windows and X11 only", because Cocoa
/// has no per-*window* icon. eframe does not stop there: `native::app_icon`'s
/// `set_title_and_icon_mac` hands the same bytes to
/// `NSApplication::setApplicationIconImage`, which is the *application* icon and
/// is what the Dock and ⌘-Tab read. Checking winit and stopping was how this
/// comment first claimed the opposite.
///
/// So the Dock is the **largest** consumer of the PNG below, which is the one
/// argument for making the master bigger than it is. The bundle this asks for now
/// exists — `packaging/macos/build-dmg.sh` assembles it, and runs the `iconutil`
/// recipe from `icons/README.md` to get the `.icns` that the Finder and the
/// installer read. This PNG is still what the Dock shows once the app is running.
///
/// The bytes are embedded rather than read at run time so the binary stays a
/// single file. Reaching out of the crate into the workspace's `icons/` keeps one
/// copy of the mark instead of a drifting duplicate — which does mean `icons/`
/// is now a build input, not just a design folder, so it has to be committed.
fn icon() -> egui::IconData {
    // 256px. Enough for a magnified Dock tile (128pt @2x) with nothing spare, so
    // this is the size to raise first if the Dock ever looks soft — 512 would be
    // the safer master, and the only reason it is not that today is that 1024
    // would put 468 KB of never-drawn pixels in the binary.
    const PNG: &[u8] = include_bytes!("../../../icons/windows/icon-256.png");
    // Embedded at compile time, so a failure here means the committed PNG is
    // broken — a build mistake, not a run-time condition, and one worth being
    // loud about rather than launching with a silently missing icon.
    eframe::icon_data::from_png_bytes(PNG).expect("icons/windows/icon-256.png is not a valid PNG")
}

/// Winit's macOS Quit menu sends terminate: directly to AppKit, bypassing
/// the window close request. Route it through our single window so Cmd+Q
/// gets the same unsaved-work and transfer guards as the close button.
#[cfg(target_os = "macos")]
fn guard_quit_menu() {
    use objc2::{sel, MainThreadMarker};
    use objc2_app_kit::NSApplication;

    let Some(main) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(main);
    let Some(menu) = app.mainMenu().and_then(|m| m.itemAtIndex(0)).and_then(|i| i.submenu()) else {
        return;
    };
    for index in 0..menu.numberOfItems() {
        if let Some(item) = menu.itemAtIndex(index) {
            if item.action() == Some(sel!(terminate:)) {
                // SAFETY: performClose: is an NSWindow action with the same
                // single sender argument. AppKit resolves the responder.
                unsafe { item.setAction(Some(sel!(performClose:))) };
                break;
            }
        }
    }
}

fn main() -> eframe::Result<()> {
    // A reader child must never open the UI, recovery files or MIDI ports.
    digi_roll_studio::ui::tonverk_project::initialize_reader();
    let options = eframe::NativeOptions {
        // Wide enough for the roll to be worth looking at with the rail, a tool
        // panel and Setup all open at once — which is the layout's whole claim.
        //
        // Bumped from 1440 × 900 by the v2 pass, which widened the tool panel
        // from 272 to 330: at the old size the three of them took 736px of a
        // 1440 window and the centre column — now the *only* thing between them,
        // since scenes moved into the transport bar — was left 704. 1600 × 1000
        // puts it back to 864 and keeps the window inside a 1680 × 1050 display,
        // which the README's own 1900 × 1120 would not.
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1600.0, 1000.0])
            .with_icon(icon()),
        ..Default::default()
    };
    eframe::run_native(
        "Digi Roll Studio",
        options,
        Box::new(|cc| {
            #[cfg(target_os = "macos")]
            guard_quit_menu();
            // The app's one global style change, and it has to be made before
            // the first frame: egui's labels are selectable by default, which
            // silently ate the click on every custom-painted row in this UI.
            // `ui::install_style` has the whole story.
            digi_roll_studio::ui::install_style(&cc.egui_ctx);
            Ok(Box::new(App::default()))
        }),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn song_import_with_sidebar_closed_protects_unsaved_work_and_selects_the_new_row() {
        use super::*;
        use digi_core::{midifile::track_to_midi_file, Note, Track, TrackKind};
        use std::time::{Duration, Instant};

        struct Sink;
        impl digi_engine::transport::PortSink for Sink {
            fn send(&mut self, _: digi_engine::event::PortId, _: &[u8]) {}
        }
        let mut app = App {
            engine: EngineLink::with_sinks(Box::new(|_| (Box::new(Sink), Vec::new()))),
            session_file: SessionPanel::with_chooser(Box::new(
                digi_roll_studio::ui::session::NativeChooser,
            )),
            session: digi_core::two_box_session(),
            ..Default::default()
        };
        app.bars.tool_open = false;
        app.session.add_song_row(0).unwrap();
        app.engine.sync(&app.session);
        app.engine.set_song_mode(&app.session, true);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Lead.mid");
        let mut lead = Track::new(0, TrackKind::Audio);
        lead.notes.push(Note::new(0.0, 72, 1.0, 100, 0.0));
        std::fs::write(&path, track_to_midi_file(&lead, "Lead", 50, 120.0)).unwrap();
        assert!(app.song.import_mut().begin_import_from(&path, &app.session));

        let ctx = egui::Context::default();
        let frame = |app: &mut App, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.song_import_dialog(ui);
                },
            );
            output.textures_delta.clear();
            output
        };
        frame(&mut app, vec![]);
        let output = frame(&mut app, vec![]);
        let pos = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == "IMPORT" => {
                    Some(t.pos + t.galley.size() / 2.)
                }
                _ => None,
            })
            .expect("the import modal is visible without the Song panel");
        assert!(!app.session_file.is_dirty());
        for pressed in [true, false] {
            frame(
                &mut app,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        assert!(app.session_file.is_dirty());
        assert!(app.session_file.autosave_pending());
        assert!(!app.session_file.allow_close());
        assert_eq!(app.history.depth(), (1, 0));
        let until = Instant::now() + Duration::from_secs(2);
        while app.engine.song_position() != Some((1, 0)) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(app.engine.song_position(), Some((1, 0)));
        assert_eq!(app.engine.playing_scene(), 1);
    }

    /// The icon decodes, and to the size the name claims.
    ///
    /// `icon()` panics on a bad PNG and is called before the first frame, so
    /// without this the first thing to find a broken or moved asset is a launch.
    /// Cheap to check here instead: the bytes are already in the binary.
    #[test]
    fn icon_decodes_at_256() {
        let icon = super::icon();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
    }

    /// The committed `.ico` is a well-formed multi-size icon.
    ///
    /// `icons/windows/icon.ico` is a *committed build input*, same as the PNG
    /// above: `build.rs` hands it to the Windows SDK's resource compiler, and
    /// Inno Setup reads it for the installer's own icon. It is committed rather
    /// than generated at build time so that neither CI nor a Windows box needs
    /// an image library — `packaging/windows/make-ico.py` regenerates it, and
    /// only runs on macOS.
    ///
    /// Which leaves a committed binary that nothing on this machine reads. Both
    /// consumers are Windows-only, so a truncated or wrongly-rebuilt file would
    /// get through a full green run here and surface as a failed release build,
    /// or — worse, because `rc.exe` is happy with a valid-but-thin icon — as a
    /// shipped installer wearing a blurry 256 scaled down into every slot.
    /// DEVELOPMENT.md lesson 2, and lesson 9: the check that cannot run where
    /// the asset is consumed should run where it is *edited*.
    ///
    /// So this parses the container by hand and asserts the contract
    /// `make-ico.py` claims: six sizes, 32-bit, the small ones as DIBs with the
    /// doubled height an ICO wants, and the 256 as a PNG.
    #[test]
    fn windows_ico_has_all_six_sizes() {
        const ICO: &[u8] = include_bytes!("../../../icons/windows/icon.ico");

        let u16_at = |o: usize| u16::from_le_bytes([ICO[o], ICO[o + 1]]);
        let u32_at =
            |o: usize| u32::from_le_bytes([ICO[o], ICO[o + 1], ICO[o + 2], ICO[o + 3]]) as usize;

        assert_eq!(u16_at(0), 0, "reserved");
        assert_eq!(u16_at(2), 1, "type 1 is an icon; 2 would be a cursor");
        let count = u16_at(4) as usize;
        assert_eq!(count, 6, "16, 32, 48, 64, 128, 256");

        let mut sizes = Vec::new();
        for i in 0..count {
            let e = 6 + 16 * i;
            // A byte cannot hold 256, so the format spells it 0. Every real
            // packer relies on this and every hand-rolled parser forgets it.
            let width = if ICO[e] == 0 { 256 } else { ICO[e] as usize };
            let height = if ICO[e + 1] == 0 {
                256
            } else {
                ICO[e + 1] as usize
            };
            assert_eq!(width, height, "entry {i} is not square");
            assert_eq!(ICO[e + 2], 0, "entry {i} claims a colour palette");
            assert_eq!(u16_at(e + 6), 32, "entry {i} is not 32-bit");

            let len = u32_at(e + 8);
            let off = u32_at(e + 12);
            assert!(
                off + len <= ICO.len(),
                "entry {i} runs {} bytes past the end of the file",
                off + len - ICO.len()
            );
            let payload = &ICO[off..off + len];

            if width == 256 {
                assert_eq!(
                    &payload[..8],
                    b"\x89PNG\r\n\x1a\n",
                    "the 256 should be the PNG itself, not a quarter-megabyte DIB"
                );
            } else {
                // BITMAPINFOHEADER. The height is stored doubled because the
                // struct describes the colour rows *and* a 1-bit AND mask
                // beneath them, even at 32-bit where the alpha channel has
                // already made the mask redundant.
                let dib = |o: usize| {
                    u32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]])
                        as usize
                };
                assert_eq!(dib(0), 40, "entry {i} is not a BITMAPINFOHEADER");
                assert_eq!(
                    dib(4),
                    width,
                    "entry {i} DIB width disagrees with the index"
                );
                assert_eq!(
                    dib(8),
                    height * 2,
                    "entry {i} DIB height should be double the icon height"
                );
            }
            sizes.push(width);
        }

        assert_eq!(
            sizes,
            vec![16, 32, 48, 64, 128, 256],
            "ascending, and none of the sizes Windows draws are missing"
        );
    }
}
