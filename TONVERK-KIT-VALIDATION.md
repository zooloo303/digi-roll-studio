# Tonverk Kit Builder — implementation and validation

Implemented on 2026-12-11 from `eb1e264` (PR #15 baseline), on branch
`codex/tonverk-kit-builder`. See [TONVERK-STATUS.md](TONVERK-STATUS.md) for the
current checkpoint and next-session handoff. The kit workspace is file-based;
this branch also adds a separate MIDI-only Tonverk connection, documented in
[TONVERK-CONNECTION-VALIDATION.md](TONVERK-CONNECTION-VALIDATION.md). It does not
read hardware patterns or assign instruments over MIDI.

## Using it

Open **Kit Builder → TV → Tonverk kit**. No connected device is required.

1. Open the **Kit** menu and choose **New kit** or **Import kit…**
   (`.eldrum` or `.drs-kit.json`).
2. Select one of eight subtracks; name it and add velocity layers.
3. Drag each layer rectangle horizontally to move its velocity centre, or use
   the numeric centre for precise editing. **+ Add** and red **− Remove** sit
   together; Remove clears the selected layer's assignments, not its WAVs.
   Add WAV files as ordered variations. Each sample's **Actions** menu offers
   **Move earlier / Move later**. Choose **Forward**, **Ping-pong**, **Reverse**,
   **Random**, or **Random no repeat** for round-robin selection.
   The optional **Velocity tester** shows the nearest centre, including ties,
   and is explicitly visual-only. On Tonverk, optionally turn **AMP settings →
   Velocity to Volume → Off** to select layers without velocity also scaling
   their volume; this tip is in the heading tooltip and panel help.
4. **Actions → Relink WAV…** repairs a sample reference everywhere it is shared, keeping its
   imported loop/trim settings. Remove a variation and add a new sample to
   replace it without carrying those settings to unrelated audio.
5. Save the DRS session normally. Draft changes participate in Undo/Redo and
   crash recovery. Drafts can be incomplete; native export requires samples in
   every layer present. Clear an unused subtrack rather than leaving an empty
   layer there.
6. **Export kit…** chooses the name of a new directory. It contains
   `Kit.eldrum`, flat WAV files, `Kit.drs-kit.json` (names and mapping for DRS),
   and `manifest.json` (source filenames, SHA-256 hashes, audio metadata,
   mapping version, and validation status). Copy the entire folder when moving
   a kit. Reopening the DRS draft after a move resolves its relative samples.

Session files keep external sample locations; they do not embed audio.
Use a bundle for portability. Sessions with kits are format 2 so earlier DRS
builds refuse them rather than discarding the kit. Sessions without kits still
save as format 1. The workspace currently holds one offline kit draft per
session, without implying a pattern/parent association.

## UI refinement after hardware acceptance

The user's annotated screenshot identified excessive instructions, long paths
and confusing removal controls. Applied the
[frontend-design skill](https://github.com/anthropics/skills/blob/main/skills/frontend-design/SKILL.md)
to the existing DRS visual system: one kit toolbar, eight subtrack pads,
and a layer column beside the selected layer's samples. Narrow layouts stack
the editing areas. Existing colours and fonts are retained.

Persistent instructions moved to the panel's **?** help. Success messages
are short and dismissible, with paths under **Details**; errors stay visible.
The test-velocity control is collapsed under **Velocity tester** and
says that it plays no sound. Removal commands state their scope:
**Subtrack → Remove all layers**, visible **− Remove** for the selected layer,
and **Actions → Remove from layer**. None deletes source WAV files.

Native review verified layer selection, sample reordering and Undo, adding
and removing a layer, clearing a subtrack and restoring it with Undo, plus
the preview disclosure. The restored instrument was compared against the
hardware capture and is semantically unchanged. The first visual pass found
a divider stretching to the window bottom and centred sample labels; both
were corrected. A layout regression assertion keeps the wide editor and
collapsed preview within 750px. Headless checks retain 330/640/1100px widths
and exact native velocity values. All **732 app tests** passed; targeted
layout checks and Clippy passed after the visual refinements.

That initial UI pass was build `0.6.1.13`. Subsequent stepped-band and direct
manipulation refinements are recorded below; the current packaged checkpoint
is listed in [TONVERK-STATUS.md](TONVERK-STATUS.md). The installed application
was not replaced.

## Supported subset and preservation

- Real TOML parsing and serialization, mapping version 0, drum pitches
  `60, 62, 64, 65, 67, 69, 71, 72`. Sparse slots keep their pitch identity.
- All nested velocity layers and ordered sample slots are retained. Imported
  normalized centre values are not quantized by merely drawing or exporting.
- Unknown keys at every scope, strategy strings, key centres, loop/trim data,
  and shared-WAV regions survive semantic round trips. Comments/formatting do
  not. Unknown fields are preserved, not interpreted or hardware-validated.
- Authoring offers `Forward`, `PingPong`, `Reverse`, `Random`, and
  `RandomNoRepeat`, with readable names and descriptions. Unknown imported
  strategy strings remain unchanged. All five pass software round-trip checks;
  All five have now completed the focused audible checks recorded below.
- WAV subset: RIFF PCM, 48 kHz, 16/24-bit, mono/stereo. Other audio formats are
  rejected with a reason. Audio is copied byte-for-byte: no normalization,
  resampling, downmixing, loop rewriting, or destructive conversion.
- Export checks RIFF/chunk bounds, frame alignment, region bounds, missing
  references and empty/duplicate-centre layers. Shared source files are copied
  once. Generated filenames avoid basename, quoting and case collisions.
- Native import resolves relative files inside the chosen kit folder and
  refuses escaping paths/symlinks. Missing references remain editable and can
  be relinked explicitly. Export refuses existing destinations and cleans up
  its newly created bundle on failure. Export runs on a captured draft in a
  worker, so changing the selected slot/session cannot redirect it.

## Evidence and sources

This is an independent implementation based on the format examples reviewed
in §11 of `TONVERK-INTEGRATION-PLAN.md`; no third-party converter code was copied.

- [elmconv format specification, pinned revision](https://github.com/asatamax/tonverk-elmulti-converter/blob/d2f515453a8670a65e8a5efafd639379023f2c50/docs/ELMULTI_FORMAT_SPEC.md):
  nested mapping structure and loop/trim field names. Its claims about lower
  velocity thresholds are not adopted as Tonverk's centre-selection behavior.
- [Kit Forge writer](https://github.com/synnys/Tonverk-Kit-Creator/blob/main/app.py):
  independent corroboration of the eight pitches and minimal drum mapping.
- [Community round-robin experiment](https://www.elektronauts.com/t/subtrack-round-robin/238226):
  `Forward` and `Random` file spellings. This is community evidence, not a DRS
  hardware acceptance result.

`tonverk-synthetic-layered.eldrum` is a synthetic fixture, not a device capture.
Tests cover multiple centres, three variations, sparse/all-eight slots,
Unicode/quoted names, unknown fields/strategies, shared regions, immutable
stereo audio, portable reopening after source deletion, missing-file repair,
destination collisions, path containment, invalid WAVs/regions, session
migration and undo. Headless UI coverage includes 330/640/1100px layouts.

Initial offline validation on 2026-12-11 (superseded by the checkpoint in
[TONVERK-STATUS.md](TONVERK-STATUS.md)):

- `cargo test --workspace --offline -q`: all **2,335 tests passed** (14 new).
  The existing CoreMIDI enumeration test needs an unrestricted test process;
  the first sandbox-only run could not enumerate ports.
- `cargo clippy --workspace --all-targets --offline -- -D warnings`: passed.
- New Rust modules/tests and the preview harness passed `rustfmt --check`;
  `git diff --check` passed.
- The offline native preview verified variation reordering, layer switching,
  unknown-mode retention and the 640px layout. It exposed truncated slot
  summaries and missing arrow glyphs; these were replaced with the shared
  multiline tile renderer and text buttons, then covered by the final
  headless layout/regression run. The native import/export dialogs and final
  corrected tile appearance have not had a separate UI acceptance pass.

Run the isolated preview with
`cargo run -p digi_roll_studio --example kit_builder_preview -- --tonverk`.
It has no MIDI engine and uses synthetic mappings with unresolved samples;
import a local kit or relink its WAVs before trying export. The preview does
not provide the main application's session save/undo shell.

## Remaining hardware acceptance

Acceptance session continued on 2026-12-11. The user designated **track 8**
for a temporary test kit. `tonverk_acceptance` creates diagnostic material
without opening MIDI, using the production exporter/importer: eight subtracks,
two centres (32/127 and 112/127), three Forward variations per layer, and 48
short mono PCM16 48 kHz tones. Higher layers are an octave above lower layers;
the three variations form a root/major-third/fifth sequence. Sources peak at
0.16 with short fades. This is synthetic acceptance material, not a native
hardware capture.

Local output: `local/tonverk-hardware-20261211/`. The packaged application
successfully imported its `DRS-Layer-RR-Check/Kit.eldrum` through the native
file dialog and exported `DRS-UI-Layer-RR-Check/` through **Export bundle**.
The UI showed all eight slots with two layers, centres 32 and 112, Forward
mode and three samples. The exported mapping and all 48 WAVs matched the
initial bundle byte-for-byte; both manifests' audio hashes verified. This
completes the native import/export-dialog check for this diagnostic kit.
The new acceptance example also passed Clippy with warnings denied.

Generated sessions provide a channel-1 sequencer check, a channel-8 sweep of
all slots at both velocities, and channel-8 round-robin checks. All have clock
off and 128-step loops, with silence after the test passage.

The user enabled USB Disk Mode. Copied the UI-exported bundle to the new
`/Volumes/Tonverk/User/Drum Sets/DRS-Layer-RR-Check` directory: **51 files,
952,388 bytes**. Every destination file was read back and SHA-256 matched its
source; `local/tonverk-hardware-20261211/sd-copy-receipt.json` records the
hashes. No existing kit was replaced. `diskutil eject /Volumes/Tonverk`
completed successfully. Opened `02-kit-track8-slots.json` for testing after
the user loaded `Kit.eldrum` on hardware track 8.
The user confirmed that `Kit.eldrum` loads on Tonverk and described three
tones per subtrack. This validates loading the exported native instrument on
OS 1.5.1. Ran the
channel-8 slot sweep from the app for the full test passage, then stopped it;
the UI returned to stopped with zero sounding notes. **The user confirmed
all eight low/high pairs**, validating subtrack triggering on channel 8 and
both authored layers at velocities 32 and 112. Layer boundaries/ties remain
untested.

Then opened `03-kit-track8-round-robin.json` and played its full twelve-note
passage: six notes at velocity 32, then six at 112, all pitch 60/channel 8.
Stopped playback afterward; UI shows stopped with zero sounding notes.
Repeated this passage at the user's request after an interruption; the user
confirmed hearing the replay, then explicitly confirmed the three tones
repeated in the same order twice at low pitch and twice an octave higher.
**Forward round-robin traversal passed on subtrack 1 in both layers.** Starting
variation/reset behavior is not assumed: earlier manual audition and the
slot sweep may have advanced each layer's round-robin position.

The tested path now passes: DRS native import/export, loading on OS 1.5.1,
app sequencer playback, all eight subtrack pitches on channel 8, both authored
velocity centres, and three-sample Forward cycling on subtrack 1. This does
not validate every strategy, boundary, fixture or firmware version.

## Hardware export back into DRS

The user exported the track-8 instrument on OS 1.5.1 to
`User/Drum Sets/DRS HARDWARE ROUNDTRIP/DRS HARDWARE ROUNDTRIP.eldrum` and
enabled USB Disk Mode. Captured all **49 files / 928,675 bytes** locally in
`local/tonverk-hardware-20261211/hardware-export/`, with per-file SHA-256
read-back verification recorded in `hardware-capture-receipt.json`. Safely
ejected the volume afterward.

Imported that captured `.eldrum` through the packaged app's native dialog.
All eight subtracks, 16 layers and 48 ordered sample slots appeared, and
**Check samples** reported all references ready. Exported it again through
the app into `DRS-Reexport-Hardware/` and saved a separate DRS session as
`04-hardware-roundtrip.json`. Playback remains stopped.

Comparison result (`roundtrip-comparison.json` in the local acceptance folder):

- All 48 WAV files are byte-identical across the DRS original, Tonverk export
  and DRS re-export; all bundle audio hashes verified.
- Subtrack pitches/key centres, layer/sample ordering, Forward modes, the
  instrument name and all other mapping fields are unchanged.
- Tonverk changed each lower velocity centre from `32/127` to `0.2509804`,
  and each upper centre from `112/127` to `0.87843144`. DRS preserves these
  returned values exactly through display and export. They display as about
  31.9 and 111.6 on DRS's MIDI-scaled view. This observation does not establish
  a general hardware conversion formula or velocity-boundary behavior.
- The export filename was renamed, but Tonverk retained the internal name
  `DRS Layer RR Check`; DRS correctly shows that internal name.

The hardware-authored mapping is retained as the regression fixture
`crates/protocol/tests/fixtures/tonverk-os151-layered-roundtrip.eldrum`.
Its new codec test checks all eight pitches, exact returned centres, modes,
48 ordered sample names and semantic encode/parse equality. Headless UI
coverage now draws this capture at all three test widths and asserts that
drawing does not change its values. Targeted Tonverk protocol/app tests passed.
The capture contains only the generated diagnostic mapping, no serial or
user musical material; its WAVs remain in the local acceptance folder.

The DRS → Tonverk export → DRS import/re-export path passed for this kit.
In the follow-up session, the user reauthorized track 8 with Tonverk idle, loaded
the re-export, and confirmed all eight low/high pairs from checkpoint 0.6.1.16's
sequencer. **Hardware reload of the re-export passed.** An initial silent attempt
used an incorrect zero-based channel in the new diagnostic generator (wire
channel 9); it was corrected to stored channel 7 / wire channel 8 before the
successful replay. It is not counted as kit evidence. Playback ended stopped
with zero sounding notes.

The follow-up below covers the scoped velocity/midpoint and variation-position
checks and captures native files with all five modes. General internal tie rules,
power-cycle resets and hardware clock/transport behavior remain unmeasured.
Local audio preview, audio conversion, multiple parent-scoped drafts, project
import and live assignment remain separate work.

### Follow-up mode listening checks

The user loaded `DRS-Modes-Boundaries/Kit.eldrum` on the reauthorized track 8.
The first five subtracks share the same three distinguishable tones and select
Forward, PingPong, Reverse, Random and RandomNoRepeat, respectively. The bundle
was made and reopened by the production file layer using
`tonverk_acceptance_followup`; copied mapping/WAV hashes were verified.

Finite `tonverk_play_passage` checks send only channel-8 note-on/note-off messages
through the MIDI backend. They do not send clock, transport, CCs or stored writes,
and are separate from the app-sequencer reload check above. All passages completed
with each note-off sent. The user confirmed:

- Forward: ascending three-tone cycle, 12-note passage.
- PingPong: ascending/descending; a requested replay confirmed
  low–middle–high–middle without duplicated endpoints, 12-note passages.
- Reverse: descending three-tone cycle, 12-note passage.
- Random: unordered selection with consecutive repeats, 24-note passage.
- RandomNoRepeat: unordered selection without consecutive repeats in its
  24-note passage. This is finite listening evidence, not statistical proof.

Detailed local results and transfer receipt: `local/tonverk-hardware-20261211/followup/`.

### Spoken boundaries and round-robin position

Initial sine-tone boundary reports conflicted. The user disabled AMP Velocity
to Volume, but adjacent tones still proved hard to identify. Those reports are
retained in the local log as inconclusive and superseded by explicit speech.
`DRS-Spoken-Acceptance` uses locally synthesized PCM16/48 kHz words, peak 0.16,
with the same mapping centres. Its eight bundle files were copied/read back with
matching hashes and the volume was safely ejected. The user loaded it on track 8.

Each boundary passage repeated its two velocities four times, speaking the
selected layer's word. The user explicitly confirmed low–high for all three:

| Subtrack | Authored centres | Low word | High word |
| --- | --- | --- | --- |
| 6 | 32/127, 112/127 | MIDI 71 | MIDI 72 |
| 7 | Native 0.2509804, 0.87843144 | MIDI 71 | MIDI 72 |
| 8 | 32/127, 96/127 | MIDI 63 | MIDI 64 |

The two authored mathematical midpoints (72 and 64) selected the upper layer.
The native export quantizes the stored centres, so these observations do not
prove a universal rule for exact internal hardware ties. DRS's visual tester
continues to expose mathematical ties rather than pretending to implement that
unmeasured internal rule. No velocity-selection algorithm was changed.

For Forward, the user confirmed that two four-note tone passages continued their
cycle across a pause, including reopening the MIDI output. Spoken numbers made
instrument-load behavior explicit: the first group was **1–2–3–1**; after the
user reselected the same kit it was **2–3–1–2**; after switching to the tone kit
and back, without intervening manual triggers, it was **3–1–2–3**. Thus position
survived all three tested actions. This does not cover hardware transport,
power-cycling, project changes, other modes or every layer.

### Native all-mode capture

The user exported `DRS Acceptance Modes/DRS Acceptance Modes.eldrum`. All five
native files were copied and hash-verified into `followup/native-modes-export/`.
All four WAVs are byte-identical to DRS's originals. The five strategy tokens and
sample order remained unchanged. Boundary subtracks 6/7 returned centres
`0.2509804, 0.87843144`; subtrack 8 returned `0.2509804, 0.75294125`.
Other mapping fields are unchanged apart from quote formatting.

`crates/protocol/tests/fixtures/tonverk-os151-modes-boundaries.eldrum` retains this
user-owned diagnostic mapping. Its regression test checks pitches, all five
modes, ordered sample references, exact returned centres and semantic TOML
encode/parse equality. WAVs, sessions and receipts remain local-only.

Follow-up validation: all seven Tonverk protocol tests passed, protocol/app
all-target Clippy passed with warnings denied, and the helpers built and ran.
Formatting and whitespace checks passed. No production app behavior changed.


## Stepped velocity display — 2026-12-11

Kit Builder now shows each velocity layer as a band on a shared 1–127 scale,
ordered visually from soft to hard. Original layer indices and stored order are
preserved. Each row retains its sample count, with a centre tick and a selectable
band. Selecting the row updates the sample editor and precise centre control.
Ranges are derived from the existing nearest-centre preview for integer MIDI
velocities; they are not exported fields or measured hardware boundaries. Ties
appear in every matching band and the hover text explains this limitation.
Very narrow bands keep their range in the accessible label and tooltip.

Added coverage for unsorted and duplicate centres, shared tie velocities, empty
and single layers, and fractional centres with no integer MIDI coverage. Existing
synthetic/hardware fixture rendering at 330/640/1100 px still checks that drawing
preserves the draft and fits the available width. Native selection was checked
against the hardware capture: layer 1 exposes WAVs 001–003 and layer 2 exposes
004–006, preserving their returned centres. Local test build: 0.6.1.14 in
`dist/tonverk-steps/`; the installed application is unchanged.

## Direct layer editing and round-robin choices — 2026-12-11

Build 0.6.1.15 (`dist/tonverk-drag/`) adds horizontal dragging of the layer
rectangle itself. A click selects without changing the centre; a drag retains
its grab offset and clamps to 0–127. Stable layer IDs keep the gesture attached
to its original layer when it crosses another centre and the visual order
changes. The numeric centre remains available for precise entry. Add and a red
Remove button are adjacent and visible; the intermediate Layer menu is removed.
Remove clears the selected layer's assignments and keeps the WAV files.

All five modes are offered, with manual-facing names and descriptions:
Forward (FWD), Ping-pong (P-P), Reverse (REV), Random (RND), and Random no repeat
(RNR). Native identifiers are Forward, PingPong, Reverse, Random, RandomNoRepeat,
corroborated by https://www.elektronauts.com/t/subtrack-round-robin/238226/77
and the user's OS 1.5 manual excerpt. Unknown imported tokens still display and
round-trip unchanged. These choices describe sample selection, not audio reversal.
Only Forward has been auditioned on our hardware fixture so far.

Validation: 11 targeted Tonverk app tests passed, including real egui pointer
frames (click, multiple drag frames, crossing another layer, both bounds), all
five strategy encode/parse round trips with preserved sample order, and existing
330/640/1100 px layout/draw invariance. App all-target Clippy passes with warnings
denied. The local signed app/DMG build passed signature verification. Native UI
inspection confirmed the visible Add/Remove controls and five menu choices.
The gesture uses the existing pointer-bounded session history; kit-history
Undo/Redo is covered by the existing core tests.

The user's intermediate edit (subtrack 1's first centre 24.5) was preserved in
`local/tonverk-hardware-20261211/05-ui-working.json` before restarting the app.
The updated app is open on that working copy. No notes or transport were sent.

User-provided hardware guidance: Tonverk's AMP settings include Velocity to
Volume. Turning it Off allows velocity to select sample layers without also
scaling their volume; sample recordings can still have different loudness.
This optional setup tip is included in the Velocity layers heading tooltip and
Kit Builder help. It is a manual hardware setting, not a DRS control or an added
instrument-file field. The visual-only preview has also been renamed Velocity
tester. These wording changes are included in checkpoint build 0.6.1.16.
