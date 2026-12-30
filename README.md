# Digi-Roll Studio

Sequence several Elektron devices from one desktop app. Edit notes in Piano Roll
or Drum Steps, record from a MIDI keyboard, then arrange patterns into scenes
and songs. Each device can play its own pattern on a shared clock.

**v0.7.1** fixes [Tonverk project import](#tonverk-saved-projects) across
A01–H16, including Subtracks, velocities, swing and conditional trigs.
You can now choose individual patterns. See the
[v0.7.1 release notes](RELEASE-NOTES-0.7.1.md) for reimport instructions.

[Download the latest published release](https://github.com/zooloo303/digi-roll-studio/releases/latest)
for macOS Apple Silicon, Windows x64, Linux x86_64 or Arch Linux.
If you need to keep using v0.6.1, choose **Session → Save As…** before adding
Tonverk material. Older versions cannot open the newer session formats.

## Supported devices

| Device | Tracks | Max steps | Pattern transfer | Editable in Mix |
| --- | --- | ---: | --- | --- |
| Digitakt II (DT2) | 16 | 128 | Fetch and write | — |
| Digitone II (DN2) | 16 | 128 | Fetch and write | Level, pan, pattern mute, global mute |
| Analog Four (A4) | 4 synth, FX and CV | 64 | Fetch and write synth tracks | Level, pan, global track mute |
| Syntakt (ST) | 12 plus FX | 64 | Fetch and write on OS 1.40 | Global mute on audio tracks |
| Tonverk (TV) | MIDI notes on T1–T8 | 256 | Import saved patterns from disk | — |

Add a device in **Setup → + Add a box**. Check its MIDI ports and track
channels before pressing **Play**. Tonverk clock output starts off.

Digi-Roll Studio is a native Rust app built from
[digi-roll](https://github.com/zooloo303/digi-roll), the browser piano roll
for Digitakt II and Digitone II.

The SysEx implementation builds on
**[elk-herd](https://github.com/mzero/elk-herd) by mzero** (BSD-2-Clause).
See [`CREDITS.md`](CREDITS.md) for the original work and licence terms.

Pattern writes and restores were verified on **Digitakt II 1.17 (0082)**,
**Digitone II 1.12 (0062)** and **Analog Four 1.56 (0204)** for v0.6.0.
Previously verified builds remain supported. On Analog Four, assign a saved kit
and save the destination pattern before writing. Syntakt pattern writes require
**OS 1.40 (0082)**. OS 1.42 remains outside the pattern-write allowlist.

## ⚠ This app writes to your boxes

**Start with a spare project.** This is beta software. Playback can send MIDI
notes, clock and transport. Mixer edits and preset auditions change the current
sound or mute state on the hardware. Save any working kit you want to keep.

In **Setup → Data Transfer → OUT**, check the destination slot and selected
tracks before confirming. Sending a pattern can overwrite several tracks at once.
Restoring a backup replaces the whole destination slot. For these pattern
operations Studio follows five rules.

1. Read and back up the destination. If the backup fails, stop.
2. Check the OS build against the list of verified versions.
3. Show exactly what will change and ask for confirmation.
4. Apply only the agreed changes.
5. Read the result back and compare it byte for byte.

Tonverk uses a separate disk workflow. Importing a project leaves the source
untouched. **Send to Tonverk** writes an instrument to a new folder on the disk.

**Auto-connect** in Setup checks unclaimed Elektron MIDI ports every three
seconds. A keyboard selected under **Record Input** plays through to the
selected track even when recording is off. Recording changes the session.

## Importing MIDI files

- **One track.** Select the destination and choose **Edit → Import…**.
  A single part that fits replaces the selected track immediately. For longer
  or multi-part files, choose the part, starting bar and length.
- **Whole song.** Choose **Import MIDI File…** in **Song** or **Scenes**.
  Map the parts, choose a pattern length and check the starting slot for each
  device. Use the preview to check how many notes, patterns and rows will be
  added before clicking **Import**.

Studio reuses identical patterns and extends the session into later banks as
needed. For example, 19 unique patterns starting at A01 fit through B03 when
all slots are free. Leave **overwrite occupied slots** off to protect existing
work, including named or configured patterns with no notes. If space runs out,
try an earlier starting slot or a longer pattern. A song can hold 99 rows
including existing rows.

Import affects the session only. **Save As…** before a large import if you
might want to roll it back completely. Undo restores pattern contents but
leaves added banks, scenes, song rows and tempo changes in place.

## Sessions and recovery

Studio saves sessions as JSON. **Save** updates your chosen file. While you
edit, Studio also keeps a separate recovery copy. After an unexpected quit,
the next launch offers to recover it. Closing the recovery prompt by quitting
leaves that choice available next time. In stopped pattern mode, opening or
recovering a session restores the selected scene.

v0.7.1 reads session formats 1–4. A Tonverk kit needs at least format 2,
imported projects, Subtracks and loops over 128 steps need at least format 3,
and a Multi Player draft needs format 4. Keep the original WAV files for preview and export.

## Status

The v0.7.0 hardware checks covered Tonverk sequencing, project import and
instrument export, plus the Digitone II and Analog Four mixer. Digitakt II
and Syntakt had software coverage only for this version. See the
[release checks](RELEASE-CHECKS-0.7.0.md) for the scope of each test and the
[v0.6.1 notes](RELEASE-NOTES-0.6.1.md) for the previous release.

<details>
<summary>Editor features, protocol details and earlier hardware tests</summary>

| Feature | Details |
| --- | --- |
| SysEx seven-bit, framing, pattern decode/encode | ported and **verified** against real DT2/DN2 captures |
| Trig conditions, p-lock lanes, pattern settings | ported both directions, against the committed captures |
| Core model | per-device track counts and pattern lengths, scenes and a song of scenes — `PLAN.md` §2 |
| Safe write | all five rules as one function, and **run on hardware** — one track of one slot, from the app's own button, verified byte-identical on a DT2 and a DN2 |
| Backups and restore | a local store of the last 50 patterns overwritten, plus 10 pre-restore snapshots; a store failure aborts the write. **A restore has been run on both boxes**, byte-identical |
| MIDI I/O | on `midir`; enumeration, identity handshake, dump reads and writes, all **tested on DT2, DN2 and A4** — including the A4's DIN pacing, which is part of the contract rather than a tuning knob |
| Engine, transport, clock | **verified on hardware** — a DT2, a DN2 and an A4 playing one clock in sync |
| Analog Four | **a full transfer peer of the digis since 2026-08-31**, and every claim here was made by the box. Plays: clock and transport receive, notes on channels 1-6 (four synth voices, FX, CV), 64-step patterns, all fourteen published CC/NRPN parameters swept. Transfers: `0x64` fetches any of 128 slots, the write goes back DIN-paced through the same safe-write ceremony, and a round trip — off the box, edited in the roll, back on — ran first time. Carries: velocity, note length, micro-timing and trig condition as named lanes, thirteen p-lock parameters that read, draw and edit, and — since 2026-09-02 — chords, as the trig's note plus the ARP menu's NO2–NO4 offsets, which is how the factory A01 plays them; they sound on a polyphonic kit with the arp off. Names its tracks' sounds off the box's **edit buffer**, which no digi can answer. The FX and CV tracks are read-only and byte-exact by decision — their p-lock id space has never been swept |
| Session file | a whole session round-trips through JSON, wired to Save/Open with a close guard, **hardware-confirmed through a save/quit/reopen cycle**. Saving is manual, but a crash is not the end of the work: unsaved edits are copied aside to the per-user data directory two seconds after the last edit (every twenty seconds if the edits never stop), and the next launch offers the copy back. The chosen file itself is still only written by a deliberate Save, so "quit without saving" still means what it says — see `crates/app/src/ui/recovery.rs` for why |
| Drum Steps | Native track-by-step editor beside Piano Roll: sixteen-step pages, toggle/paint/erase, shared selection and undo, velocity and existing trig/p-lock lanes, per-track playheads and optional page follow. Uses the same pattern data and write workflow. Offline preview and design: [`DRUM-SEQUENCER.md`](DRUM-SEQUENCER.md) |
| Velocity, micro-timing | in the model, written to hardware, settable in the Edit panel and the roll |
| Ghost tracks | the pattern's other tracks drawn translucent behind the one you are editing, each in its own colour — GHOSTS in the TRACKS header, right-click a cell to leave a track out. A ghost of another length is drawn once, to its own loop point, rather than tiled or drifted |
| Harmony | key, scales, chord draw with a ghost, harmonise. A four-note chord written to a box and fetched back intact |
| Generator | seeded, nine modules, per-genre; a six-row arrangement has played and been synced to both boxes byte-identical. A **Chord lead** role (2026-09-02) transcribes the Analog Four's factory A01 — pedal tones held over a root that leaps octaves — and has played from an A4, as chords, through its ARP offsets |
| Kit builder (`K`) | Track grid with explicit load destination, name/bank/tag filters with Match any/all, and selected-track or all-auditioned-track revert. Working-kit observations are labelled as historical; recovery backups are session-only and survive failed verification. Save wanted kits on the hardware. Full-kit saving is separate. Browsing uses the selected box's whole +Drive soundbank library, searched and filtered by tag across every bank at once. Tags live inside each preset file, so the panel scans — cancellable, resumable, and cached per bank so a second open is instant and works with the box switched off. **Three libraries indexed whole on hardware**: a DN2's 1,189 presets (of which 388 are Digitone mk1 files, a second container format), an A4's 869, a DT2's 148. All three tag tables are calibrated **exactly** — 24 of 24 captures, checked against Overbridge's filter grid rather than the boxes' own screens, because an A4 truncates its tag row at four and shows only some of what a preset carries. The digis share one 32-cell table; the A4's overlaps it in **two** positions |
| Preset load | double-click puts a preset on a track, **tested on DT2, DN2 and A4**. Two routes, one gesture: a digi addresses one kit track's sound, and the A4 — which looked for three days like a box that could not do this at all — has its whole working kit fetched, one 350-byte sound spliced in, and the kit sent back. That box replaces a track with an **init sound** rather than refusing a preset saved by an older OS, so the load converts the struct version first; the conversion is two bytes and was measured off the box's own sound pool, not derived. Foreign container formats are refused by magic and say so by name, per destination. What has not been run is REVERT, the mk1 refusal message, and the OS-build gate through this path |
| +Drive writes | the file-write trio (`0x57`/`0x58`/`0x59`) is implemented in `digi_midi` and hardware-verified for a **single chunk**, behind a second allowlist disjoint from the read one. **The app itself never calls it** — the only caller is one example, so nothing you can press writes a file to a +Drive. Above 16 KiB is refused rather than guessed, so no whole project has been written back. `0x5A` Move, `0x5B` Copy and `0x5C` **Delete** are implemented nowhere in this workspace and nothing can reach them |
| Copy-track | the in-app whole-track copy works — Shift+C/Shift+V in the TRACKS grid, re-reading the source at paste time so it survives a scene change. Clicking a cell and pressing Delete clears that track — trigs and p-lock lanes, undoable, with the track's own name, channel, port, length and scale left alone. Shift+Up/Shift+Down transposes the selected track an octave and Alt+Up/Alt+Down a semitone — the whole track, moved whole or refused, never clamped or dropped — with the same four moves on buttons in the Edit panel. The **box-to-box** copy, which translates p-lock lanes between two boxes' payloads by parameter name, is ported and still has **no caller** |
| Song mode | rows of scenes with play count, length, mute and an END row, plus the `LST` trig condition it makes answerable. **Run on hardware 2026-09-04, no issues** — the §9 ledger entry is closed. Per-row tempo is deliberately not built: the session has one clock |
| Live recording | a keyboard on the RECORD INPUT plays through to the selected track's box; REC arms, PLAY runs the take, STOP ends it as one undo step. Notes land on the armed track's own grid under polymeter and SCALE, overdubbing every pass like the box's LIVE REC, with QUANT to snap and a four-note cap per step. **Played on a DT2 and an A4 the day it was built**, 2026-09-05. Not yet done: a recorded pattern written back and fetched byte-exact, a recorded triad read off the A4's screen, and a measured thru latency — `PLAN.md` §12 |
| Earlier platform checks | A DN2 connected and accepted a write on Windows. On Arch Linux the installed package detected a DN2 over ALSA and read its OS build. |

</details>

See [PLAN.md](PLAN.md) for open work. Song rows play from Studio. Sending
an arrangement to the device’s own song slots remains unavailable.

## Working mixer

1. Open **Mix** (or press **M**), choose a Digitone II, Analog Four or
   Syntakt and click **Read from box**. Keep the pattern and kit steady
   during the read. Each card shows the patch name when available.
2. Expand **MIDI channels** and match the device’s receive channels. Use a
   dedicated output port, enable **RECEIVE CC/NRPN** and give each editable
   track a unique channel. Leave Auto and FX channels free. Analog Four also
   reserves Performance and CV channels and needs confirmation of the receive
   settings. Studio remembers these assignments per device model and port
   pair, separately from session note channels.
3. Release a level or pan slider to apply a change. Centre pan reads `-`.
   **M** and **G** apply immediately. The green **G** carries across patterns.
   On Analog Four it mutes the sequencer track while allowing manual notes.

| Device | Level | Pan | Pattern mute (M) | Global mute (G) |
| --- | --- | --- | --- | --- |
| Digitone II | CC95 | CC89 | CC110 | CC94 |
| Analog Four | CC95 | CC10 | — | CC94 |
| Syntakt | Read-only | Read-only | Read-only | CC94 on audio tracks |

Syntakt FX controls remain read-only. Studio checks the working state before
sending one CC and reads it back afterwards. If an Analog Four reply is
delayed or inconsistent, Studio checks again without resending the edit.
If verification fails, use **Read from box** before trying another change.
Disconnecting or changing ports clears the snapshot.

These edits affect the hardware’s working state. Save changes on the device
to keep them. Studio’s local mute and solo controls remain independent.

## Tonverk saved projects

Studio includes a project reader on every platform. No Python installation
is required. Start with a saved **ProjectV19** project.

**Already imported in v0.7.0?** Existing sessions keep your edits. Use
**Session → Import Tonverk Project…** and choose the **Embedded** copy
to reimport selected patterns into untouched slots without reconnecting.

1. **Save on Tonverk.** Stop playback and save the project before entering
   **Settings → USB Disk Mode**. Unsaved changes stay on the device.
2. **Preview patterns.** In **Setup → Data Transfer → IN → Import project…**,
   check the disk and choose a project. For a local copy or an embedded
   source, use **Session → Import Tonverk Project…**. Studio reads a verified
   private copy of the database and offers untouched destination slots.
3. **Choose patterns.** Uncheck any rows to skip, or click **Clear all** and
   check just the patterns you want. **Select all** and **Clear all** work
   across banks, even when the bank filter is active. Check the destination
   beside each pattern and review any placeholder or mute warnings. Studio
   offers A01–H16 and adds banks only as needed when you confirm. Select
   the destination slot in your scene to view it.
   For pattern imports you can safely eject the disk once the
   preview is ready. After ejecting, press **No** on Tonverk.
4. **Play the pattern.** Match the kit and receive channels on Tonverk.
   Keep its own pattern stopped to avoid doubled notes. Studio imports the
   saved swing percentage. Adjust **Pattern Swing** in **Drum Steps** or
   **Swing** in **Edit** for all tracks and subtracks in that pattern.
   In **Drum Steps**,
   select a Subtrack to see **COND** and **FILL**. Fill-only hits stay visible
   on the grid. Turn on **FILL** in Studio’s transport to hear them.

If Studio reports an invalid `CURRENT` file, a checksum failure or a UTF-8
error while reading a saved folder, leave the original save intact. Safely
eject the disk, press **No** on Tonverk and retry USB Disk Mode. If the
error persists, power down after ejecting and leaving USB Disk Mode. Use an
SD card reader to copy the whole folder from `User/Projects` to your
computer. Choose **Session → Import Tonverk Project… → Copied project folder…**
and select that fresh copy. A second copy from the same USB connection can
contain the same incorrect bytes even when both copies match.

Studio sends Subtrack trigger notes on the parent channel. Native parameter
locks and sound recall are unavailable during MIDI playback. Saved sessions
can include the full imported source and original file paths, even for
patterns you skipped. Check before sharing a session.

### Tonverk instruments

Open **Kit Builder → TV** to build a layered drum kit or a pitched
**Multi Player** instrument. **Project instruments** imports a saved instrument into
a draft. You can also browse your own [melodic library](TONVERK-MELODIC-LIBRARY.md).
Multi Player preview uses `afplay` on macOS or `ffplay` on Windows and Linux.

**Send to Tonverk…** writes the instrument and WAVs into a new folder. Wait
for **Export verified** before safely ejecting the disk. Press **No** on
Tonverk, then load the instrument on the intended track. Studio cannot write
Tonverk projects or patterns back to the device. See the
[project import and USB transfer guide](tools/TONVERK-PROJECT-READER.md#setup-and-usb-disk-mode).

## Build

Building from source requires Rust 1.95+, a C++20 compiler and libclang.
Linux builds also need the ALSA development headers. See the
[platform build requirements](packaging/README.md#built-in-tonverk-project-reader).

```sh
cargo build --release
cargo test --workspace          # no hardware required
cargo run -p digi_roll_studio   # the app
```

### Packaging

```sh
packaging/macos/build-dmg.sh          # Digi-Roll-Studio-<ver>-macOS-AppleSilicon.dmg
packaging/linux/build-tarball.sh      # Digi-Roll-Studio-<ver>-Linux-x86_64.tar.gz
packaging/linux/build-pkg.sh          # digi-roll-studio-<ver>-1-x86_64.pkg.tar.zst
```

The Windows installer is built on Windows, by
`packaging\windows\build-installer.ps1`. Each artefact is built on the platform
it runs on: pushing a `v*` tag runs all four on CI and drafts a release with the
four assets attached — see [`packaging/README.md`](packaging/README.md), which
also explains why the macOS bundle has to be ad-hoc re-signed after it is
assembled and not before, and why Linux ships two downloads rather than one.

On Linux the tarball installs per-user into `~/.local` with the `install.sh`
inside it and needs no root; on Arch and derivatives prefer the package, which
is the only one of the four that can declare the libraries eframe and wgpu
`dlopen` at runtime and so refuse to install where the app would not start.

The automated tests use committed captures and simulated devices. They run
without hardware. See [DEVELOPMENT.md](DEVELOPMENT.md) for a list of examples
that communicate with real devices and the safety precautions for each.

## Workspace

- `crates/core` — session/device/pattern/track model, edit ops, import/export, project file; the MIDI-file scorer and the import fitter, and the rules of a recorded take
- `crates/protocol` — SysEx seven-bit, Elektron protocol, pattern structs, byte lanes (trig conditions, p-locks, swing), safe-write, copy-track and the backup stash; the gen-1 Analog Four format in its own `a4_*` modules rather than behind a generation flag; the +Drive file API and preset/sound decoding
- `crates/generator` — seeded pattern generator
- `crates/midi` — port enumeration and I/O, on `midir`; the live input a keyboard is recorded from
- `crates/engine` — transport, clock, scheduling; thru and note placement for recording
- `crates/app` — egui UI

## Documents

- **[`PLAN.md`](PLAN.md)** — the architecture, the model, and the rules that are
  not up for renegotiation. Source comments cite it by section (`PLAN.md §7 rule
  3`); those numbers are stable. Its §9 and §10 are four fifths of it and are a
  **hardware ledger** rather than a plan — what has touched a box, and every
  Analog Four offset with the screen reading that graded it. §11 and §12 are
  the MIDI-import and live-recording designs, folded in with what was built
  and what each still owes.
- **[`DEVELOPMENT.md`](DEVELOPMENT.md)** — how it was built, the hardware examples
  by safety class, your boxes' own MIDI settings that this app cannot reach, and
  twenty-one lessons that each escaped a green test suite at least once.
- **[`packaging/README.md`](packaging/README.md)** — how the four downloads are
  built, why the asset filenames are load-bearing, and the three Windows-only
  things that never show up in a `cargo run`.
- **[`CREDITS.md`](CREDITS.md)** — elk-herd, digi-roll, and the third-party
  notices.

## License

GPL-3.0-or-later — see [`LICENSE`](LICENSE).

The elk-herd-derived parts of `crates/protocol` and `crates/midi` are
BSD-2-Clause, © mzero. BSD-2 is GPL-compatible, so the combined work ships under
the GPL while those files keep their original notices; [`CREDITS.md`](CREDITS.md)
reproduces the BSD-2 terms in full, as it must. Keeping that attribution intact is
`PLAN.md` §7 rule 6 and is not optional.

Not affiliated with, endorsed by, or supported by Elektron. "Digitakt" and
"Digitone" are their trademarks. The protocol knowledge here is
reverse-engineered and public.
