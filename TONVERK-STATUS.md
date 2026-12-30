# Tonverk checkpoint — 2026-12-30

**Local import build** in `dist/tonverk-velocity-20261230/`. ProjectV19
note overrides and sequence defaults use the upper seven bits of the
velocity byte. The conversion matches all recorded held-TRIG byte pairs.
Bytes 0 and 1 would produce MIDI velocity zero and still trigger a warning.
Group overrides retain their separate handling. The original bytes remain
in the session and the offline writer's restrictions are unchanged.

The condition reader consumes all seven optional scalar fields between pitch
and velocity and checks the complete lock list. A05 T1 S3 step 30 has two
such fields alongside a 3:4 condition. Studio keeps those extra values in
the embedded records. Offline playback fired step 30 on pass three and
the adjacent 4:4 hit on pass four.

The operator confirmed these three A05 T1 held-TRIG values on the device.

| Subtrack | Step | ProjectV19 record | Hardware and Studio |
| --- | ---: | --- | --- |
| S4 | 13 | Event 13, velocity byte 170 | VEL 85 |
| S5 | 8 | Event 54, velocity byte 149 | VEL 74 |
| S3 | 30 | Event 38, ratio with two additional scalars | COND 3:4 |

Comparing the five-pattern import with its earlier session showed exactly
102 corrected velocities and one recovered condition. All 258 event times,
70 FILL flags and 5,588 source records matched. Reimport to apply the new
decoder to an existing session. Native audio playback remains unverified.

## 2026-12-29

**Local import build** in `dist/tonverk-128-20261229/`. The preview offers
checkboxes, selection across banks and a bank filter. Studio reserves matching
slots before displacing occupied ones. Apply can extend the selected Tonverk
through H16. Undo leaves blank slots available for scene references.

Two hardware saves confirmed H16 T1 at sequence 2032. With default settings
the save had one step-1 event and a KitV2 shell but no H16 pattern object.
With per-track settings the save contained all 16 compact track links, ending
in `f0 0f` through `ff 0f` (2032–2047). T1 was half speed with events on
steps 1 and 17 of 32. Both imports kept the track muted because the kit had
no machine selector. Both passed H16-only import, undo, redo and reopen.
The first layout uses inferred default positions only for unclaimed sequences
with events and a matching kit when the pattern object is absent.

A synthetic native database exercised all 128 patterns together, 2,048
sequence references and 271,875 records. The reader, preview, apply, undo,
redo and session round trip passed. The 44-save archive check passed.
The full bank sweep is synthetic. Hardware write-back remains disabled.

## 2026-12-19

**Build 31 includes the native project reader.** Setup IN, Session and Kit
Builder use the same built-in RocksDB and Snappy reader. The packaged Mac
executable matched 185,759 records across 44 archived saves and five SD
backups with no Python on its search path. The local test app and verified
disk image are in `dist/tonverk-reader-31/`. All four packaging scripts
exercise the reader before distribution. Python remains a research tool
for comparing old captures and testing offline writes. See the
[reader guide](tools/TONVERK-PROJECT-READER.md).

**Build 30 labels the columns by pattern.** Project instruments shows the
saved slot and its name when present. Use the bank buttons to switch between
populated banks, and Previous or Next for more columns within a bank.
The test app is in `dist/tonverk-patterns-30/`. The current card has unnamed
patterns in bank A. Named patterns and later banks have synthetic UI coverage.

**Build 29 shows audio tracks by kit.** In **TV → Project instruments**,
select a saved project and compare tracks T1–T8 across the populated kits.
Select a cell to review the instrument and its source before import. The
Melodic library pickers now explain both paths before the first selection.
The local test app is in `dist/tonverk-tracks-29/`.

**Build 28 groups Kit Builder by box.** Select **DN2** or **A4** for the
existing track and preset grid. Select **TV** for **Tonverk kit**, **Multi
Player** and **Project instruments**. Kit Builder remembers the last TV tab
when switching boxes. TV also works without a Tonverk in the session, so
local drafts and USB Disk Mode imports remain accessible. The test app is in
`dist/tonverk-kit-28/`.

**Build 27 browses saved projects directly from Kit Builder.** In USB Disk
Mode choose **Project instruments → From Tonverk**, select a saved project
and instrument, then **Prepare import** and open the draft. This keeps
verified local WAVs and adds no patterns or project sources. Nine mappings
passed across three projects on the mounted card. Two mappings in
`Decoding_A00` had missing WAVs. See [the direct import checks](TONVERK-PROJECT-IMPORT-NOTES.md#browsing-saved-projects-over-usb--build-27).
The separate app in `dist/tonverk-usb-27/` uses the reader on this Mac.

**Build 26 added Project instruments in Kit Builder.** The operator reports
that the studio Tonverk now runs **OS 1.5.2**. The [release notes](https://www.elektron.se/release-notes/tonverk-os-release-notes)
describe playback fixes for swing with per-track scale and pattern recall
with many locks. No change to the save format is listed. Build 26 used
existing **OS 1.5.1** backups. Build 27 also read the current card.

See [instrument import and offline checks](TONVERK-PROJECT-IMPORT-NOTES.md#native-instruments-in-kit-builder--build-26).
The local test build lives in `dist/tonverk-instruments-26/`. The separate
launcher selects the existing Python reader for copied project folders.
Extracted JSON and session sources need no Python.

**P5 editor round trips pass offline. Setup OUT remains disabled.**
Pitch 72 passed Save As and separate reload. The subsequent Single Player
VEL 63 edit survived reload and DRS reproduced its group record offline.
The operator reported that [auditioning in Multi Player 0.6.1.22](#audition-in-build-22)
worked well. [Build 24](#build-24) separates pattern and instrument transfers on `codex/tonverk-multi-player`.
The installed app is unchanged.

| Phase | Evidence at handoff |
|---|---|
| P1 — sequence model | Format 3 supports 256 steps, eight child rows per drum track and shared automation. |
| P2 — saved-project import | ProjectV19 import is read-only. All 44 private saves passed the archive test. Unknown records survive. Some machine selectors, modifiers and pitch semantics remain unresolved. |
| P3 — editors and MIDI | [Live checks](#p3-live-validation--december-14) passed for playback, mutes, solo, LUMI recording and page tracking. User confirmed Undo/Redo in Steps 19 and track clearing in Steps 20. |
| P4 — Kit Builder | [Diagnostic kits](#hardware-evidence-and-limits) loaded and round-tripped on OS 1.5.1. All eight slots, the measured layer boundaries and five variation modes were heard. |
| P5 — native project export | Exact copy, zero-edit writer, two S3 edits and one S5 edit verified through Save As on OS 1.5.1. The three individual edits and one three-trig batch survived separate reloads. Pitch 72 preserved all 213 events through Save As and the pitch survived a separate reload. Copies, pitched chords, swaps and repeated exports after deletions have offline coverage. |
| P6 — live integration | Live pattern fetch, write and automatic sound assignment remain unverified. |

## P5 pitch trial — December 17

The operator reported Multi 64 R1 active and approved one transfer to a new
**DRS P5 Pitch 72** project. The piano roll changed A03 T8 step 1 on Decode
12 from MIDI 60 to 72. Only sequence 39 event 0 byte 6 changed. DRS reopened
the export at C6, VEL 64, LEN 10, with D5 on step 2. The original parameter
page is the only difference from Decode 13.

Three reads verified all ten exported files and 241 unchanged files in 28
previous projects. All 4,241 logical records matched the export. The 26
sample paths and three visible instrument paths matched the SD reader backup
on the card. The Mac safely ejected Tonverk. The pre-load baseline is
`local/tonverk-p5-card-20261214/usb-baseline/pitch-72-17/pass-3.json`.
The private local run is `local/tonverk-p5-pitch-72-pkSdHd/`.

**Held step 1 confirmed in the same loaded project.** The operator read
VEL 64 / LEN 10 on A02 T8 S1 (Subtracks) and VEL 100 / LEN 1/4 on
A03 T8 (Single Player). Both notes store event velocity 129 and duration
1,200 ticks. A03 retained those fields after the machine change. The USB
readback matches every musical record of the hardware-authored Decode 13.
Both A02 and A03 step 1 lack a group modifier. Single Player changes to
held VEL and LEN in other tests used group records. See the
[comparison](TONVERK-PROJECT-IMPORT-NOTES.md#pitch-72-panel-check--december-17).
The import preview now flags pitched tracks with per-note expression.

**Hardware Save As retained the event fields.** The operator saved
**DRS P5 Pitch 72 R1**. Three reads agreed on all 259 files in 30
named projects. The eight R1 files were the only additions. All 251
previous files matched by name, size, SHA-256 and modification time.
The Mac safely ejected Tonverk. The new baseline is
`local/tonverk-p5-card-20261214/usb-baseline/save-pitch-72-17/pass-3.json`.

DRS reopened R1 in format 3. All 213 events survived byte for byte.
A03 T8 step 1 still holds MIDI 72, raw velocity 129 and duration 1,200
ticks without a group 0 modifier. The only differences from the transfer
are Source → Trig on the selected page and an added group 1 record on
**step 2**. It matches a default-value example from Decode 38. Its cause
is unknown.

**Separate reload confirmed.** On DRS P5 Pitch 72 R1, the operator
read C6 on A03 T8 step 1 and D5 on step 2. Both held trigs showed
VEL 100 / LEN 1/4. Step 1 has explicit event expression and step 2
has none. The panel does not distinguish them in this trial. Load
warnings were not reported either way. Playback remains unverified.
No further transfer is authorized.

**Held VEL 63 confirmed.** Starting from R1, the operator set A03 T8 step 1
VEL to 63 and saved **DRS P5 Pitch V63**. Three reads agreed on 267 files
across 31 named projects. The eight new files were the only additions.
Every prior file matched by name, size, SHA-256 and modification time.
The Mac safely ejected Tonverk. The new baseline is
`local/tonverk-p5-card-20261214/usb-baseline/pitch-v63-18/pass-3.json`.

Tonverk added only sequence 39 group modifier 0. All 4,242 previous records
matched. After switching to R1 and reloading V63 the operator confirmed
C6 / 63 / 1/4 and D5 / 100 / 1/4. Studio now uses the confirmed VEL 63 for
this isolated Single Player case. It retains the event's 1,200 ticks as
10 steps in the roll. The held length is still the sequence default.
The opt-in held-trig writer reproduced all 4,243 records offline.

**LEN 8 capture.** The operator saw LEN 8 (1/2) and saved **DRS P5 Pitch L8**.
All three reads agreed on 275 files in 32 named projects. All 267 previous
files matched, including modification times. The Mac safely ejected Tonverk.
The baseline is `local/tonverk-p5-card-20261214/usb-baseline/pitch-l8-19/pass-3.json`.
All 213 events and 134 ticks matched V63. Group 0 gained duration 2.0 and
switched to the other measured VEL 63 float. Nine kit parameters also
changed for unknown reasons. The offline writer preserves the V63 kit
and velocity bytes. Its length-only result reimports at C6 / 63 / 8.
This output has not been transferred or played on the device.

## Offline P5 handoff after build 24

The offline writer work continues from `59b709c` on
`codex/tonverk-multi-player`. Build 24 remains at `2fd158b`. No app
installation, card write, MIDI or hardware validation in this round.

The [editor round trips](tools/TONVERK-PROJECT-EXPORT.md#editor-round-trips)
passed for Single Player, Multi Player and Subtracks. Session save/reopen
now distinguishes a copied note from its original even after a swap or
deletion. Older sessions with ambiguous duplicates fail safely. Two native
exports after deleting a middle chord voice matched all 4,240 records.
Reimport, swaps, another copy and a pasted chord preserved the remaining
IDs and allocated new ones above the highest survivor. Same-pitch collisions
and the unmeasured VEL 93 from the default chord taper still block export.

Verification passed for 2,482 offline workspace tests (port enumeration
skipped), 19 Python tests and all-target workspace Clippy with warnings
denied. The private tests passed for the 44-save import archive, three
pitch-series captures and seven opt-in P5 tests including the pitch-only
and held-trig trials, the earlier comparisons and the mixed batch.

The [hardware sequence](tools/TONVERK-PROJECT-EXPORT.md#recommended-hardware-sequence)
starts with the pitch trial above. Independently measure deletion, ID
allocation and whole-step moves before trying combined edits.

## Build 24

The Apple Silicon build in `dist/tonverk-disk-24/` uses this Mac’s pinned
Python reader for saved projects. [Setup IN](tools/TONVERK-PROJECT-READER.md#setup-and-usb-disk-mode)
imports patterns. **Export project…** in Setup OUT stays disabled for every
session. Use **Kit Builder → Tonverk kit** or **Multi Player → Send to Tonverk…**
to send the active draft. Setup now shows slot arrows and puts routine help in
tooltips. MIDI overwrite warnings remain visible.

The [P5 writer](tools/TONVERK-PROJECT-EXPORT.md#studio-pattern-edits)
created five new projects in temporary storage from edited imports. All
comparisons passed against archived hardware saves, preserving the original
front-panel selections. The app excludes the native project write path.
No physical Tonverk transfer or reload was tested with build 24.

## Setup disk transfers in build 23

The local Apple Silicon build in `dist/tonverk-disk-23/` uses the existing
pinned Python environment on this Mac for project previews. See the
[Setup instructions](tools/TONVERK-PROJECT-READER.md#setup-and-usb-disk-mode).
The user chooses a saved project for IN or a drum kit or Multi Player draft
for OUT. MIDI playback and the experimental P5 writer are unchanged.

The 2,471 standard tests and workspace Clippy passed. Both opt-in checks
passed, covering the 44-save archive and comparison of five staged projects
with their local originals in the verified SD-reader backup. The earlier USB
capture of Copy R1 failed the existing checksum check as expected. In a
separate mounted exFAT disk image test, discovery found the test volume,
the staged Copy R1 snapshot matched the verified source, and all 88 Buzzard
WAVs matched after export. A repeated export to the same folder was refused.
Physical USB mode transitions, device loading from this build and discovery
on Windows and Linux remain unverified.

## Multi Player — December 17

The [M0 offline pilot](TONVERK-MULTISAMPLE-PLAN.md#run-the-offline-pilot)
converted all 88 Buzzard samples to a reproducible instrument bundle. All
128 modeled key selections matched. The 2,455 standard tests and separate
44-save archive check passed, as did workspace Clippy. On December 17 the
operator confirmed Buzzard loaded and sounded great on Tonverk. The
[native R1 comparison](TONVERK-MULTISAMPLE-PLAN.md#december-1617-results-and-native-export)
matched all 88 WAVs byte for byte and all key assignments. DRS preserved the
slightly changed native velocity centres.

The [Kit Builder editor](TONVERK-MULTISAMPLE-PLAN.md#using-the-editor)
is available in `dist/tonverk-multi-22/` with a local Buzzard R1 session.
Sessions containing this draft require format 4. Both SFZ and native editor
exports matched all 88 expected WAVs. The 2,466 standard tests, separate
44-save archive test and workspace Clippy passed. The app and mounted disk
image passed signature verification. Native loop and layer edits have yet
to be checked on the device.

### Audition in build 22

- Click or glide on the Multi Player keyboard to hear the mapped WAV
  through the computer. The local Buzzard R1 session needs no MIDI device.
  The editor previews one variation at a time before trim and looping.
- Click or glide on the main piano roll keyboard to send a 350 ms note to
  the selected track at the current note velocity. The track needs a MIDI
  output and the receiving device needs its own sound loaded.
- In Drum Steps, enable **Audition** beside the view tabs. Clicking a track
  cell or row name then plays the new-note pitch or the selected subtrack's
  trigger on its parent channel. The toggle starts off. Step edits, mute,
  solo and focus changes do not trigger previews.

A recording sink verified channel and port overrides, retrigger and release
while stopped. Local checks verified all 128 Buzzard R1 key assignments.
Silent WAVs exercised the macOS player during repeated editor clicks.
On December 17 the operator tried build 22 and reported that auditioning
worked well. Separate live Tonverk checks for the piano roll and Drum Steps
remain unconfirmed.

M0 is checkpointed at `4cac586` and P5 at `953b375`.

## P5 handoff — native saved-project export

### Three simultaneous velocity edits — December 16

The [multi-64 export](tools/TONVERK-PROJECT-EXPORT.md#three-simultaneous-edits)
uses the hardware save **DRS P5 Writer Zero R1**. On A01 T1 the source
velocities are 87 on S3 step 13, 87 on S5 step 3 and 88 on S5 step 11.
The three replacement bytes are 129, 129 and 128. Each displays 64.
The bridge verifies all three original values before submitting one
RocksDB batch to a private staging copy. It accepts only the complete
measured plan. No arbitrary project editing or live writes.

The export in `local/tonverk-p5-20261216-batch-multi-64/` reopened in
format 3 with three velocities of 64. Independent reads matched all
4,273 records of Decode 36 and S5 V64 R1. Only byte 6 of sequence 0
events 33, 43 and 45 changed from Writer Zero R1. All 215 other events
and 4,055 non-event records matched. All six offline modes passed in
`local/tonverk-p5-20261216-batch-<mode>/`. The 2,447 Rust tests include
the separately run 44-archive and CoreMIDI checks. All 17 Python tests,
workspace Clippy and changed-file Rust formatting passed.

The operator confirmed all three control velocities on Writer Zero R1.
The ten native files transferred to **DRS P5 Multi 64**. Three reads
agreed on all 233 files in 27 named projects, including 223 unchanged
prior files. The USB readback matched Decode 36 across all 4,273 records.
The Mac safely ejected the Tonverk. The pre-load baseline is
`local/tonverk-p5-card-20261214/usb-baseline/multi-64-16/pass-3.json`.
The operator loaded the batch on A01 without warnings and read VEL 64
on S3 step 13 and S5 steps 3 and 11. Save As to **DRS P5 Multi 64 R1**
succeeded without warnings. All three captures matched the export and
Decode 36 across all 4,273 records. DRS reopened R1 in format 3 with all
three velocities at 64, all 41 sample paths and five mapping entries intact.
The Mac safely ejected the Tonverk after recapture. Spotlight remained
enabled. The current baseline covers 241 files in 28 named projects,
including 233 unchanged files from before Save As. Private receipts are
under `local/tonverk-p5-card-20261214/usb-baseline/save-multi-64-16/`.
Use `pass-3.json` for the next comparison.

**Separate reload passed.** After recapture the operator switched back
to **DRS P5 Writer Zero R1**, confirming 87, 87 and 88 on A01 T1 S3
step 13, S5 step 3 and S5 step 11 respectively. Loading **DRS P5 Multi
64 R1** then returned 64, 64 and 64. Neither load produced warnings.
The last reported project was DRS P5 Multi 64 R1 on A01. The stored
bytes were checked on the Save As captures. Playback was outside this
test. This result covers one fixed batch on ProjectV19.

### S5 step 11 hardware check — December 16

The new [offline export](tools/TONVERK-PROJECT-EXPORT.md#s5-step-11-offline-comparison)
uses Decode 35, changing A01 T1 S5 step 11 from VEL 88 to 64. Reimport
matched all 4,273 records of Decode 36. Step 11 stores byte 128 and
step 3 retains 129, even though both display 64. Only event 45 byte 6
changed. All five offline modes passed under
`local/tonverk-p5-20261216-review-<mode>/`. The hardware test used **review-s5-64**. The first development run stopped before writing and has
no verified receipt. Independent reads of the final output and both
hardware archives confirmed the one-byte difference and unchanged
dependencies. All 2,445 Rust tests passed, including the separately
run CoreMIDI enumeration and 44-archive checks. All 15 Python tests,
workspace Clippy with warnings denied and changed-file Rust formatting passed.

The operator loaded **DRS P5 S5 V64** on A01, read VEL 64 on T1 S5
steps 3 and 11 and saved **DRS P5 S5 V64 R1**. Both the initial load
and Save As completed without warnings. All three captures of R1 matched
the export and Decode 36 across all 4,273 records. Step 3 retained 129
and step 11 retained 128. DRS reopened R1 in format 3 with all 41 sample
paths and five mapping entries intact.

The Mac safely ejected the Tonverk after transfer and recapture. Spotlight
remained enabled. Three reads agreed on all 223 files in 26 named
projects, including 215 unchanged files after Save As. The S5
private baseline is
`local/tonverk-p5-card-20261214/usb-baseline/save-s5-64-15/pass-3.json`.
See the adjacent `STATUS.md` and `controls.json` for the full comparison.

The operator switched to **DRS P5 Velocity 64 R1** and confirmed VEL 87
on S5 step 3 and VEL 88 on step 11. A separate reload of **DRS P5 S5 V64 R1**
returned both steps to VEL 64 without warnings. Last reported project
was DRS P5 S5 V64 R1 on A01. No playback, general export or live pattern
transfer was tested.

### Velocity 63 hardware check — December 16

The operator reported V100 idle and loaded **DRS P5 Velocity 63** on
A01 without warnings. On T1 step 13, S3 showed VEL 63 and S2 and S5 both
showed the default 100. Save As **DRS P5 Velocity 63 R1** succeeded
without warnings. Three reads agreed on all 205 files in 24 named
projects, including 197 unchanged earlier files. R1 preserved all 218
events. Only the selected T1 subtrack changed, from S3 to S5. Against
each of Writer Zero R1 and Velocity 64 R1, only event 33 byte 6 differed.
DRS reimported VEL 63 with all 41 sample paths and five mappings intact.

After safe ejection the operator loaded Velocity 64 R1 and then Velocity
63 R1, reading 64 and 63 respectively on A01 T1 S3 step 13. Reload warning status was not separately
reported for those two projects. No playback test. Spotlight remained enabled. Private receipts
and latest baseline are under
`local/tonverk-p5-card-20261214/usb-baseline/save-velocity63-14/`
(`pass-3.json`). Keep private evidence out of Git.

### Transfer baseline — December 14

The export is already on the card. All ten native files matched the
local export. All 197 files across 23 named projects were stable across
three reads, including the 187 unchanged earlier files. The card readback
matched all 4,273 logical records of the hardware reference **DRS P5 V063**.
Spotlight indexing was enabled. The Mac safely ejected the Tonverk in
0.77 seconds. The private pre-load baseline is
`local/tonverk-p5-card-20261214/usb-baseline/velocity63-14/pass-3.json`.

### Hardware result — December 14

The zero-edit and VEL 64 exports loaded on A01, saved under new names and reloaded
without warnings. After switching between the two **hardware resaves**,
the operator read T1 S3 step 13 as VEL 87 on Writer Zero R1 and VEL 64
on Velocity 64 R1. Their 4,273 logical records differed by exactly one
byte. The other 217 events matched. See the
[export results and limits](tools/TONVERK-PROJECT-EXPORT.md#hardware-results).

The [eight follow-up saves](TONVERK-PROJECT-IMPORT-NOTES.md#p5-held-velocity-follow-up--december-14)
passed offline import and format 3 save/reopen. The local importer
recognises four additional explicit velocity bytes. The installed app
is unchanged. The local writer now supports two measured edits on the
original trig. The [87 to 63 export](tools/TONVERK-PROJECT-EXPORT.md#vel-63-offline-comparison)
matched all 4,273 records of DRS P5 V063 offline. At that checkpoint only 87 to 64
had passed hardware reload. Rechecking Decode 36 confirmed that
events 43 and 45 on the same subtrack store 129 and 128 respectively
for VEL 64. Playback and general project export remain untested.

Spotlight indexing was restored on the Tonverk volume before both
follow-up captures. Keep private evidence under
`local/tonverk-p5-card-20261214/` out of Git.

### Original trial procedure

Start offline on the same checkout. Preserve the running DRS sessions,
private archives and receipts. Leave the separate multisample proposal
and generated image alone. The last hardware save in the decoder series
was Decode 43. The later playback tests used a different disposable
project. Recheck the active project before any hardware work.

1. **Unchanged copy.** Use the complete local `33-c3-s1/capture/DRS Decode 33`
   under `local/tonverk-p2-validation-20261212/`. Verify the source file list,
   sizes and SHA-256s against `capture-receipt.json`. Export to a fresh local
   directory, refusing collisions and overlapping paths. Verify every copied
   file and recheck the source. Use the [isolated reader](tools/TONVERK-PROJECT-READER.md)
   on a disposable copy to compare all 4,273 logical records against
   `33-c3-s1/extracted/records.json`. Keep receipts and reader sidecars
   outside the exported project. An exact copy establishes the baseline.
   Exercise any database writer with zero edits separately.
2. **One measured edit.** Import 33, change only A01 T1 S3 step 13 from
   VEL 87 to 64 and export another fresh copy. Compare the entire reopened
   record set against `34-c3-s13/extracted/records.json`. The two captures
   were rechecked on December 14 against their file receipts and snapshot
   hashes. Only byte 6 (zero-based) of sequence 0 event 33 changed, from
   `af` to `81`, at tick 1440. See the [exact record](TONVERK-PROJECT-IMPORT-NOTES.md#p5-reference-pair).
   Use 34 only for verification. Reject ambiguous targets and unsupported
   edits. Never infer a general inverse velocity formula from this pair.
3. **Hardware acceptance.** After offline verification, agree on a new
   disposable destination with the user. Check the unchanged export first,
   then the single edit. Load, inspect, save under new names and recapture
   each for comparison. Verify unrelated patterns, kits, routing, sample
   references and opaque records. Account for hardware-generated changes
   explicitly. Expand editing support only after these checks.

Format 3 embeds logical records. Native database files and referenced audio
remain external. Preserve paths and report missing dependencies. Never open
an archive or mounted card directly with the database library. Keep the
first implementation local, with no hardware writes, transport or MIDI.
See the [write acceptance criteria](TONVERK-INTEGRATION-PLAN.md#9-verification-and-write-acceptance).

## P3 live validation — December 14

**Playback and external-keyboard recording passed the live checks below.**
The user confirmed Undo and Redo in Tonverk Steps 0.6.1.19.
Native pattern transfer and sound recall remain outside P3.

Used the separate Tonverk Steps 0.6.1.18 test app with the local Drum Steps
UI changes and the 0.6.1.17 rehearsal. The build has isolated recovery and
auto-connect off. The only DRS hardware output was Elektron Tonverk, with
clock output off. No native project transfer. See the private working copies
and observations in `local/tonverk-p3-live-20261214/`.

- **Playback and row controls.** User confirmed audible A01 playback with
  DRS-Layer-RR-Check on T8, receive channel 8, and confirmed row mute and
  solo. The first sweep looped during a control timeout. The user tried
  grid edits, then we reopened the intact 16-hit baseline. DRS showed
  stopped and zero sounding. No per-hit audio measurement.
- **Physical input.** Playing the Tonverk Subtracks keys produced no USB
  notes in our input-only trial. We did not test a MIDI SRC machine.
  The Mac saw LUMI Keys BLOCK directly alongside the existing synth bus.
  The user confirmed live thru to the T8 kit at the mapped octave.
- **A04 recording.** The user played freely into T8 at 120 BPM, LEN 32.
  DRS reported 22 placements over two passes and one replacement. S1–S8
  held 4, 5, 6, 3, 2, 1, 0 and 0 hits respectively. The independent input
  log matched all 21 retained pitches and velocities. The first C was
  replaced on the same step 4.02 seconds later. Step 18 retained D, E and
  F at velocities 65, 127 and 63. No notes spilled into the parent.
- **Undo and persistence.** One Cmd+Z cleared the entire take. Edit →
  History → Redo on a flat track restored it. The saved `P3-LUMI-T8.json`
  was byte-identical to the snapshot taken before Undo. Reopening showed
  A04 T8, 21 hits and zero sounding. The user confirmed audible playback
  of the reopened take, a stopped hardware sequencer and no stuck sound
  after Stop. S7 and S8 were not played during the recorded take.
- **A02 three-track playback.** With Tonverk on A01, DRS played a second
  drum kit on T1/channel 1, a rising four-note phrase on T2/channel 2 and
  the diagnostic kit on T8/channel 8. The user confirmed that muting the
  T8 parent left T1 and T2 playing. Tonverk's sequencer stayed stopped
  and DRS stopped cleanly. T8 was still muted when inspected after Stop.
  Cleared the mute and verified the original pattern data before A03.
- **A03 playback and page tracking.** DRS ran two 256-step parents at 120 BPM. T8 was
  at 1× and T1 at ½×. With Follow on T8, DRS displayed page 7 at bar 7,
  page 6 at bar 22 and page 9 at bar 41. This confirms two T8 wraps in
  the editor. The user confirmed the listening check for the bursts around
  16, 32, 48 and 64 seconds and clean Stop. These are expected times from
  `A03-expected.txt` alongside the session copies. No timing jitter or
  per-note audio measurements were made. Left DRS stopped on A03 T8,
  page 1, Follow off, REC disabled and zero sounding. Tonverk stayed on
  the disposable A01. No hardware save requested.
- **Redo follow-up.** Cmd+Shift+Z failed in 0.6.1.18. In `ui/edit.rs`,
  egui's Cmd+Z matcher consumed the shifted event first. The fix checks
  Cmd+Shift+Z first. A regression test exercises Undo, Redo and Redo
  with an empty stack.
- **Track clearing in 0.6.1.20.** Checked the separate local build in
  `dist/tonverk-steps-20/` with auto-connect off and an offline copy of
  the A04 T8 take. Mac Delete cleared 21 hits, Undo restored 21 and
  Redo cleared them again. The Clear menu removed only the four S1 hits
  when requested and all 21 when targeting T8. Edit → History now works
  on a drum parent. Restored 21 hits and left playback stopped, no ports.
  The user confirmed track clearing works in Tonverk Steps 0.6.1.20.
  The workspace rerun with two test threads passed (2,437 passed, one
  ignored), as did Clippy. The first run failed the song-mode stop check
  once. It also passed three isolated repetitions.

## Sequencing and migration follow-up — December 12

Reviewed `ba5bc8a` against the controlled comparisons. The branch already
contained the 256-step model (`cf7f7d6`), importer (`0511f64`) and Drum Steps
(`c3b7548`). The follow-up keeps the decoder unchanged. In particular, a
stored tick, group, native event ID and modifier remain separate when
copying music. Tested speeds remain 1× and ½×.

- **Shift+C / Shift+V** in Tracks now remembers the Tonverk device, pattern,
  physical parent and lane role. You can paste T8 into T8 of another pattern.
  Paste reads the source at that moment and keeps destination routing.
  Other devices continue to follow the current scene. Opening a session
  clears the clipboard.
- **Duplicate bar** in Drum Steps extends the selected drum parent by up to
  16 steps through step 256. All eight rows, shared locks and child locks
  copy together in one undo step. If the extension already has hidden hits
  or locks, increase LEN to reveal them first.
- Session loading repairs duplicate editor IDs within a Tonverk lane.
  Native IDs remain unchanged. Fractional timing now round-trips exactly,
  including the tested −59 through +59 ticks in 1/120-step units. Flat
  formats 1 and 2 remain readable. Use Save As to keep an older copy before
  saving nested or extended data in format 3.

**Offline checks** — 2,431 workspace tests, the separate 44-save archive
test, five Python reader tests and all-target Clippy passed. The workspace
run required macOS port enumeration. No MIDI was sent. The running app,
hardware, saved sessions and multisample work were left alone. The December
14 section above records the subsequent P3 live checks.

## P3 — Drum Steps and MIDI, offline implementation

Local work above `0511f64` and the measured P2 conversions below. The
running DRS session and existing archives are preserved. No installation,
app restart, native write or live MIDI test during this offline phase.

### Using the editor

1. Select Tonverk T1–T8 in Tracks and choose **Drum Steps**. Existing
   Subtracks parents open automatically. On an unassigned track, empty
   rows or existing trigger notes appear immediately. The first edit
   saves the eight rows with that edit in one undo step. Imported pitched
   machines and tracks with other pitches keep their original layout.
2. Each row edits one child. The parent determines LEN, speed and output.
   Click or paint hits, Shift-click to select, Shift-drag for velocity.
   Edit length and signed microtiming in the detail row. The PROB, COND
   and FILL strip uses the same child notes. Pages follow the parent up
   to step 256. Changing device, pattern or parent cancels held brushes.
3. M and S affect the child locally. Parent mute and desk solo still apply.
   **Copy into** replaces one sequence, all eight sequences or a complete
   parent from the current pattern. The last option includes shared data
   and machine settings, keeping destination routing. Undo restores the edit.
4. Click the parent in **Tracks**, then press Delete or Backspace to clear
   all eight rows and shared locks in this pattern, including stored events
   beyond LEN. **Clear…** in Drum Steps also offers just the selected row
   and its locks. Both keep kit, routing, length and mix. Cmd+Z restores
   the entire edit. In the grid, Delete removes selected hits only.
5. Kit Builder and the selected row share slot focus. The draft stays
   independent. No sample assignment, audio transfer or hardware loading
   happens when selecting a row.

### Playback and recording

DRS plays the notes on the parent's configured output and channel. Use
a matching kit, dedicated receive channels and a destination that will
not also play the hardware pattern. The editor warns about shared routes
within the selected Tonverk. DRS does not query hardware routing. The
existing parent mute silences scheduled notes. Keyboard thru follows
the selected route separately. An unbound output permits silent recording.

- All eight children share the parent's cursor, swing, scale and wrap.
  S1–S8 always send 60, 62, 64, 65, 67, 69, 71 and 72 respectively,
  including after copying from a different child. PRE history is per
  child. NEI reads the preceding sibling within the same parent. These are
  DRS playback rules. Native condition equivalence is unverified.
- REC arms the parent. Incoming trigger pitch picks the child, allowing
  simultaneous hits in one undoable take. Other keys are filtered on
  drums. Events carry the sounding slot and lane across the thread queue.
  A changed destination cannot divert queued hits into the new lane.
- Native automation, lock-only playback, child NRPN output, retrigs,
  hardware sound recall and automatic suppression of duplicate hardware
  playback remain outside this implementation. Shared lock counts are
  displayed separately. Missing selectors stay Unknown and initially muted.

### Offline verification

**2,425 workspace tests passed**, plus the private 44-save archive test.
All-target Clippy with warnings denied, scoped formatting and whitespace
checks passed. Original archive receipts and follow-up copies still match.
Headless egui tests cover parent selection, eight-row editing, late pages,
mute/solo, gesture cancellation and undo/redo. Simulated MIDI tests include
two drum parents, a pitched track, half speed, local conditions, shared
note-offs, scene changes, thru filtering and eight-child recording. Reopening
the 31 subset scheduled both A02 T8 step 129 hits at velocities 1 and 127.

For the subsequent live rehearsal and its limits, see
[P3 live validation](#p3-live-validation--december-14).

## P2 hardware follow-up — Decode 32–43, December 12

[Controlled comparisons and limits](TONVERK-PROJECT-IMPORT-NOTES.md#p2-hardware-follow-up--2026-12-12)
from `0511f64`. Both batches were verified and safely ejected. The last
reported save was **DRS Decode 43**, A01 T2 back on Single Player. The
disposable project still contains test edits. Recheck the active hardware
state before further work. Original archives and the DRS session were left
alone. Private evidence is in `local/tonverk-p2-validation-20261212/`.

- Observed T1 raw → displayed VEL pairs were 145 → 72, 172 → 86,
  174 and 175 → 87, 177 → 88. Both 128 and 129 displayed 64.
- T4 held LEN 10, 64 and 128 yielded group 2.5, 16.0 and 32.0.
  The LEN 64 payload matched all three original T2 boundary note groups.
- T2 and T4 showed Single Player with absent selectors. T2 switched to
  Multi Player with Anemone (selector 1) and back (explicit 0). Mapping 5
  persisted as inactive. Other absent selectors remain unverified.

### Importer follow-up

New imports use the measured velocity pairs above and convert group 16.0
to LEN 64. Raw values remain intact. No interpolation or event/group
precedence rule was added. Missing selectors still yield Unknown and a
muted track. Explicit zero is Single Player even with a stale mapping.
Reopening an existing DRS session preserves its editable notes. To apply
these conversions to an earlier snapshot, re-import into untouched slots.

- All **44 saved projects** matched their extracted snapshots. The private
  archive test accounted for **8,291 event instances** after undo, redo and
  format 3 save/reopen, with zero velocity or duration placeholders. The
  totals include repeated material. On 31, all 51 measured T1 velocities
  and three T2 boundary lengths survived reopening.
- [Four native subsets](crates/protocol/tests/fixtures/tonverk-os151-p2/README.md)
  cover the measured pairs, T4 length and T2 selector changes. Separate
  synthetic cases retain warnings for unmeasured or conflicting values.
- **2,414 workspace tests passed**, plus the opt-in archive test and five
  Python tests. All-target workspace Clippy with warnings denied, scoped
  rustfmt and whitespace checks passed. No app restart, installation,
  hardware writes or MIDI messages.

## P2 complete — read-only saved-project import, December 12

Built on `cf7f7d6` and `ba5bc8a`. In **Setup → + Add a box**, add a Tonverk
if the session has none. No port binding is required. In **Session → Import
Tonverk Project**, choose a local copied project folder, an extracted
`records.json`, or a previously embedded snapshot. Review the coverage and
track details, pick a Tonverk and select destinations or Skip per pattern.
Import while stopped. Use the scene slot picker to view the imported pattern.
[Reader setup and verification](tools/TONVERK-PROJECT-READER.md) covers the
optional Python dependency for folders. JSON and embedded sources work without it.

- [App workflow](crates/app/src/ui/tonverk_project.rs) builds a preview off the
  UI thread. [Core conversion](crates/core/src/tonverk_import.rs) rechecks
  the device ID and every slot on Apply. Only untouched slots qualify. A name,
  route, mute or length edit protects even an empty slot. The entire selection
  applies atomically in one undo step. Scenes, tempo, device ports and the
  standalone kit draft stay unchanged.
- Format 3 embeds all logical key/value records once per SHA-256 fingerprint,
  including skipped patterns, opaque data, sample paths and mapping bodies.
  Consider those paths private when sharing sessions. Audio and database files
  stay external. Reopen verifies checksums and source references. Undo, redo
  and recovery carry the source along with the editable music. Save As keeps
  the older session file available to earlier builds.
- The importer follows compact track references and looks up a matching
  KitV2 by source slot within A01–H16. Hardware captures cover A01–A03 and
  a sparse A05 with a distinct T1 Subtracks mapping. The importer uses
  explicit machine selectors 0/1/2 and only the active
  mapping field (86 for Multi Player, 168 for Subtracks). Zero is valid.
  Missing mapping bodies are flagged. Single Player sample assignment remains
  unknown. Missing kit links keep their source and use muted unknown tracks.
  Bus, send and mix sequences retain timing and raw records only.
- ProjectV19 stores swing once per pattern in `PatternMetadataV2`. A05
  changed from `32` to `3c` hex when set to 60%, with no event changes.
  Studio applies this at playback across tracks and children, preserving
  source ticks and microtiming. Missing data defaults to 50%. Values outside
  50–80% or with the wrong byte count also produce a warning.
- Source ticks use the observed 120-tick grid. Speed 1× or ½× stays separate.
  Notes use a grid anchor plus signed microtiming. A03 T8 event 20 keeps
  tick 245, group 2 and a +5/120 offset. Lock trigs stay distinct, even without
  a parameter. Group PAN and other automation are preserved without generating
  p-lock values. Missing, multiply referenced, opaque or contradictory events
  and positions beyond the 256-step editor stay in the embedded source with
  diagnostics. No default pitch is substituted.

### Native acceptance

Re-read **all 32 complete saved folders** from both December archives using
the app's isolated folder reader. Compared every logical record to each
archived extraction. Checked the 258 native files and 32 JSON files against
their hash receipts. Across those saves, **5,669 event instances** produced
4,904 child notes, 589 main-lane notes and 176 lock trigs. All 80 out-of-loop
instances survived. The offline test checks the complete set of sequence ID,
event ID and stored tick triples after undo/redo and format 3 save/reopen,
rejecting duplicates. Counts include repeated material across saves.

**31-child-velocity** has 4,272 records and 218 events. All 218 have model
entries. The last column below counts a subset of the main notes.

| Pattern | Child notes | Main notes | Lock trigs | Total | Outside loop |
| --- | ---: | ---: | ---: | ---: | ---: |
| A01 | 67 | 2 | 2 | 71 | 1 |
| A02 | 69 | 2 | 2 | 73 | 1 |
| A03 | 47 | 24 | 3 | 74 | 1 |
| Total | 183 | 28 | 7 | 218 | 3 |

- A02 T8 has all eight children on sequence 23, mapping 0. At step 129,
  children 1 and 4 keep raw velocities 2 and 255 (display 1 and 127).
  Child 1 step 1 retains raw 129 and 1,200 ticks. Child 7 step 7 retains
  raw 127 (display 63). A03 T8 is Multi Player with mapping 5 and 22 notes.
- Each T2 has two explicit notes and one lock trig but no explicit selector.
  The machine stays Unknown and the track starts muted. Event 2 stays at
  tick 15,360, step 129 of a 128-step loop, in all three patterns.
- Nine T3 notes use the observed Chirp modifier candidates 67/71/72 for
  children 5/7/8. Only A02 had direct grid readback. Identical copied records
  use the same placement. No fourth note was added. Audible modifier precedence
  remains unverified. Three T1 lock trigs are held on their parents because
  their child scope is unknown.
- Only measured velocity pairs and group values receive display conversions.
  At `0511f64`, 51 T1 notes used velocity 100 and three T2 boundary notes
  used a one-step placeholder. The follow-up above resolves these cases.
  Event and group conflicts still receive flagged placeholders.
  The editor uses finite tick durations within the grid, including the stored
  450-tick default as 3.75 steps. This is a timing projection. Event modifiers,
  special durations, conditions, routing and sound recall can affect hardware
  playback. All raw records survive for later interpretation.

### Checks and next milestone

- 2,411 workspace tests passed. The one opt-in archive test also passed
  separately. Tests include all 32 committed controlled subsets, the original
  structural fixture, synthetic corruption, a headless egui Apply click and
  isolated recovery after an edit. The first sandbox run blocked macOS port
  enumeration. The full rerun passed with OS port-list access. No MIDI messages,
  live device connection, running app changes, installation or release.
- All-target workspace Clippy with warnings denied, five Python tests, scoped
  rustfmt and whitespace checks passed. Workspace-wide `cargo fmt --all -- --check`
  still reports pre-existing differences in 184 files. Comparing the touched
  Rust files against `cf7f7d6` found no new formatting differences.
- The subsequent P2 measurements and P3 editor work are recorded above.

## Sequencing model and session migration — December 12

Local continuation on top of `ba5bc8a`. The decoder and native records are
unchanged. The controlled saves below establish a shared parent sequence,
independent child overrides and a stored schedule distinct from group identity
and speed. Capture 31 supplies two events on tick 15,360 for a model test.
The mixed desk and editing tests use synthetic sessions.

- [Lane model](crates/core/src/lanes.rs) — `LaneAddress` binds a device ID,
  pattern slot, physical parent and Main, Subtrack(0–7) or Supertrack lane.
  Existing tracks stay flat by default. An explicit Subtracks machine has
  eight copy-on-write child sequences, each with local name, mute, solo,
  notes, lock-only trigs and p-lock lanes. The physical parent owns timing,
  routing and shared locks. An empty Subtracks parent still occupies a slot.
- Single Player, Multi Player, Subtracks and unknown selectors are distinct.
  Kit and active mapping references belong to the parent. Zero is a valid
  mapping. The offline Kit Builder draft remains unassigned. A trigger pitch
  comes from the addressed child independently of the note's pitch.
- Source sequence, event, stored tick, group, modifiers, explicit pitch,
  candidate pitch, raw overrides and defaults remain separate from DRS note
  IDs and editable positions. A copied note gets a new DRS ID. Out-of-loop
  events stay visible through `Lane::out_of_loop`. No velocity law, modifier
  precedence or new hardware speed ratio is assumed.
- [Project format](crates/core/src/project.rs) — ordinary sessions still save
  as 1 and standalone kit sessions as 2. Nested data, Tonverk source metadata,
  extended lanes or positions beyond step 128 need **format 3**. Older builds
  refuse these files. Use Save As to keep an older copy. Existing flat Tonverk
  tracks remain flat. Short Tonverk lock arrays are padded without moving
  values. Oversized arrays are rejected. Legacy padded storage stays intact.
- Tonverk flat MIDI tracks support up to 256 steps in LEN, Duplicate bar,
  Piano Roll, Drum Steps, MIDI import and generation. DT2/DN2 remain at 128,
  A4/Syntakt at 64 for new edits. The previous editor allowed saved 128-step
  studio loops on 64-step boxes. Those files remain readable. No wire layout
  changed.
- [Acceptance tests](crates/core/tests/all/tonverk_sequence.rs) cover two
  drum parents and one pitched track, steps 128/129/255/256, child, all-child
  and parent copies, undo/redo, save/reopen, malformed data and migration.
  Separate tests exercise recovery, both flat editors, MIDI import, generation,
  recording and scheduler wrap. **2,400 workspace tests passed**, plus four
  Python snapshot tests, all-target Clippy with warnings denied, scoped
  formatting and whitespace checks. The existing port-list test used macOS
  CoreMIDI access. No MIDI sent, hardware test, app restart, installation,
  packaging or release. The user's working session and multisample proposal
  were left alone.

**Historical handoff before P2** — P2 is a separate saved-project conversion step. Preserve opaque
records in the immutable snapshot and report unresolved events. P3 still needs
parent selection, child Drum Steps and Kit Builder controls, addressed
playback and recording. The current app protects nested parents from flat
note editing. It does not schedule children or perform live Tonverk writes.

## Earlier controlled experiments — Decode 14–31

Read the [December 12 comparisons](TONVERK-PROJECT-IMPORT-NOTES.md#controlled-follow-up--2026-12-12)
before using the older capture history below. Full copies, hashes and logical
record comparisons live under `local/tonverk-controlled-captures-20261212/`.
The archived 13 baseline was verified again before these experiments.

- 14–15 and 21: Single Player stores explicit grid pitches. A change from C5
  to D5 left the original C6 and C5 intact. A new note picked up D5.
- 16–19: a yellow trig adds a lock-only event without requiring any parameter
  payload. AMP PAN 32R adds identical group data on a note or a yellow trig.
  A +1/384 offset moves the note five ticks later and leaves its group intact.
- 20–21: half speed changes one track byte. Existing ticks and the observed
  120-tick spacing stay intact. Other playback ratios remain unverified.
- 22–26: Single Player group velocity and duration floats are separate from
  Subtracks per-event overrides. LEN 128 and 10 gave 32.0 and 2.5. The user
  corrected the earlier velocity report. VEL 63 was read back after 27 and
  matches the unchanged bytes in 24–27. D5→G5 changed just the event pitch.
- 27: Multi Player uses explicit selector 1. A03 track 8 loaded 4 Toys
  (mapping 3, parameter 86) without touching any sequence.
- 28: changing to Anemone changes parameter 86 from 3 to 5. The next save
  omits the previous mapping and its 30 sample references.
- 29–31: A02 track 8 subtracks 7 and 8 store 71 and 72, completing the set
  60/62/64/65/67/69/71/72. The user confirmed held VEL 63 on subtrack 7
  step 7, stored as raw byte 127. The last full save has 4,272 records and
  218 events. All new source/archive hashes matched before safe ejection.
- A02 track 3 Chirp: the three saved notes without explicit pitch match
  modifier candidates 67, 71 and 72 on subtracks 5, 7 and 8 at steps 9, 21
  and 25. An extra red trig 3 in the working grid is absent from every
  saved A02 (05–31). No cause assigned. The user revisited earlier projects.
  Confirm the current state again before any hardware work.

Validation on December 12 covered 2,384 passing workspace tests including
38 snapshot tests, four Python refusal tests, all-target workspace Clippy
with warnings denied, scoped formatting and whitespace. All 32 archived
projects, extracted records and structural subsets passed hash and subset
checks. The four-platform packaging run predates these experiments.

**Decoder handoff before the model work above** — review the decoder changes, then build the 256-step parent/child
model and versioned session migration. Keep the stored tick, group, event
identity and modifier sources separate. Ambiguous overrides, unobserved speed
ratios and a universal velocity conversion remain unresolved. No app importer,
playback changes or native writes were introduced.

### Original December 12 starting prompt (completed above)

> Continue from the December 12 checkpoint on `codex/tonverk-project-import`.
> Review the decoder and the model audit in TONVERK-PROJECT-IMPORT-NOTES.md.
> Start the 256-step model, parent-scoped lanes and session migration. Test
> two Subtracks parents and one pitched track through save/reopen, copy and
> undo at steps 128, 129, 255 and 256. Preserve existing device limits and
> local work. Keep the app session, hardware and multisample proposal untouched.

## Saved-project decoder history — December 11

- Draft [PR #17](https://github.com/zooloo303/digi-roll-studio/pull/17) contains
  the decoder foundation. Its [four-platform rehearsal at 4c2708b](https://github.com/zooloo303/digi-roll-studio/actions/runs/48896591985)
  passed on macOS, Windows, Linux and Arch; release creation was skipped.
  No merge, release or installation is part of this decoder checkpoint.
- Added `digi_protocol::tonverk_project::Snapshot`: immutable original records,
  explicit ProjectV19/object-version gates, bounded compact decoding and
  reference-integrity diagnostics. Unsupported fields and modifiers stay raw.
- Added a text/JSON inventory example and a development-only RocksDB extraction
  helper. The helper opens a private copy read-only, checks source/database
  hashes, and records its temporary configuration sidecar. No new shipping
  dependency, MIDI action, app-session edit or native project write.
- Re-extracted **1,723 records** exactly; the inventory retains all **51 events**
  and **32 tick records**, including the event at tick 15,360. Parent/machine/kit
  associations are labelled candidates. Effective child-pitch/modifier rules
  are still unresolved; no playable DRS import or 256-step editor is exposed.
- Added a native 455-record structural fixture, 10 Rust tests and four Python
  refusal tests. Workspace validation: **2,356 passed, 0 failed**; all-target
  Clippy with warnings denied, new-file formatting and whitespace checks passed.
- Original app, captured project/assets, multisample proposal and unrelated
  uncommitted work remain preserved. The latest device operation was safe ejection
  after the controlled 02–04 captures below; recheck state before hardware use.

Usage: [read-only project tools](tools/TONVERK-PROJECT-READER.md).
Evidence and model audit: [import notes](TONVERK-PROJECT-IMPORT-NOTES.md).
Next gate: controlled captures for a second pattern, mapping change, pitch
override and non-default duration/velocity. Native late-page captures are now
verified below. Keep multisample
authoring as an independent follow-up.

### Controlled captures 00–13

The user reconfirmed normal mode, idle, `DRS Import Snapshot` loaded and track 8
available, then saved `DRS Decode 00` and enabled USB Disk Mode. Copied all eight
project files (167,829 bytes) with matching source/destination SHA-256 hashes,
reverified after local inspection, and safely ejected Tonverk. The fresh baseline
contains 1,722 records; candidate sequence 7 (track 8) remains empty. Historical
differences are not attributed to any controlled edit. Evidence:
`local/tonverk-controlled-captures-20261211/00-baseline/`.

The user completed the requested track 8/subtrack 1/step 1 note and saved
`DRS Decode 01`. All eight files (167,862 bytes) were copied and hash-verified;
1,724 extracted records show exactly two added records: sequence 7 event 0
(`020200013c00010000`) and tick 0 (`020100`). The decoded note has explicit pitch
60 and schedule 0. Only three UI-selection records changed otherwise. This
establishes this track/child/step association for the capture, not the remaining
subtracks, timing scale or pattern-kit relationship. Source/archive hashes were
rechecked and the volume safely ejected. Evidence: `01-first-note/` beside the
baseline. App state and multisample follow-up remain untouched.

The user saved 02–04 in normal mode, then confirmed USB Disk Mode, active pattern
**A01** and external Octatrack clock at **170 BPM**. All three complete projects
were copied, hash-verified twice, and safely ejected. The user subsequently read
track 8 SPEED and confirmed **1 (1×)**. Local subfolders: `02-second-note/`, `03-length/`,
`04-boundary-notes/`.

- 02: subtrack 2 at step 2 adds pitch 62 at tick 120 to sequence 7.
- 03: track 8 length changes from 3,840 to **30,720 ticks**; Page Autocopy adds
  fourteen notes repeating the first two at 32-step intervals. Other sequence
  lengths and pattern metadata stay unchanged.
- 04: subtracks 3/4/5/6 at steps **128/129/255/256** add pitches 64/65/67/69 at
  ticks **15,240/15,360/30,480/30,600**. Twenty events on nineteen ticks remain;
  step 129 contains both subtrack 1's copied note and subtrack 4's added note.

Added five unchanged native fixture subsets and three regression tests. All
thirteen focused decoder tests and **2,359 workspace tests** pass; all-target
Clippy with warnings denied, scoped formatting and whitespace checks pass.
The [four-platform rehearsal at 1d27331](https://github.com/zooloo303/digi-roll-studio/actions/runs/48903828422)
passed all tests and packages on macOS, Windows, Linux and Arch; release creation
was skipped. Draft PR #17 remains unmerged.
This verifies 120 ticks per step for these
captures and six child pitches sharing the parent sequence, not a universal speed
rule, effective pitch overrides, cross-pattern kit associations or app editing.
Remaining captures: mapping replacement, another pattern/kit, duration/velocity,
and pitch/modifier precedence. Multisample authoring stays separate.

05/06 are now copied and hash-verified, with the newly referenced instrument's
14-file folder captured too. Tonverk was safely ejected. 05 has 2,998 records:
A02 uses kit 1 and sequences 16–31 (track 8 is sequence 23); A01's kit 0 and
sequence 7 stay unchanged. Track 8 event/tick bytes match across the copy.
06 has 3,003 records: only kit 1/node 804/parameter 168 changes (f32 4 to 0),
plus a new mapping 0 named **DRS Modes and Boundaries** and four sample records.
Both patterns' notes and A01's instrument remain unchanged. Mapping zero is
valid. Two native fixture subsets and regression tests capture this evidence.
Local evidence: `05-pattern-copy/` and `06-instrument-change/` in the controlled
capture folder. Remaining gates are duration/velocity, pitch/modifier precedence,
other machine types and broader allocation/speed behavior. No next hardware edit
has been requested at this checkpoint; recheck current state before proceeding.
Validation for 05/06: **2,361 workspace tests**, all fifteen snapshot tests,
all-target Clippy with warnings denied, scoped formatting and whitespace pass.
Only fixtures, tests and documentation changed; production decoder behavior is
unchanged from the four-platform-tested implementation.

Next capture session: the user freshly confirmed normal mode, stopped/not
recording, `DRS Decode 06` on A02, with no changes since capture. Requested 07:
track 8 / subtrack 1 / step 1, hold the existing trig and set TRIG VEL to 64,
leaving duration and all other notes/settings unchanged; save as `DRS Decode 07`
and stay in normal mode. The user reported this completed; 07 is not yet captured.
Requested 08: on the same held note, change only TRIG LEN to a different finite
value, report its old/new displayed values, retain VEL 64, save `DRS Decode 08`,
then enable USB Disk Mode for a combined 07/08 capture.

07/08 are now copied and twice hash-verified; Tonverk is safely ejected. Each has
3,003 records. VEL 64 produces raw velocity **129** on sequence 23/event 0; 07's
only other differences are two UI fields. The user reported LEN changed from
the default to **10**, then confirmed the default as **1/4 note**. 08 changes exactly the
same event, inserting optional duration **1,200 ticks**. The sequence default
duration remains **480 ticks**; other notes, A01 and kit/mapping records stay
unchanged. Added bounded optional-duration decoding and separate sequence-default
duration reporting, two native fixtures and three tests (eighteen focused tests
pass). Velocity conversion, special duration values and pitch/modifier precedence
remain unverified. No further hardware edit has been requested.
Validation: **2,364 workspace tests**, all eighteen snapshot tests, all-target
Clippy with warnings denied, scoped formatting and whitespace pass. The complete
08 snapshot retains and decodes all **142 events**, including the duration override.

Next session: user freshly reconfirmed normal mode, stopped/not recording,
`DRS Decode 08` / A02, unchanged. Requested two separate saves at track 8 step
129 (page 9/trig 1), where subtracks 1 and 4 share tick 15,360/group 128:
09 sets only subtrack 4's held-trig VEL to 127; 10 then sets only subtrack 1's
held-trig VEL to 1. Preserve lengths and all other notes/settings; save each
checkpoint before the next edit, then enter USB Disk Mode.

09/10 are now copied and twice hash-verified; Tonverk is safely ejected. Both
have 3,004 records and retain all 142 events. 09 changes only event 17's velocity
to raw **255** (displayed 127), plus one empty tick at 480. 10 changes only event
8's velocity to raw **2** (displayed 1). Both notes remain on tick 15,360/group
128, retaining independent overrides and shared tick references `[8, 17]`.
Step 1's previous velocity/duration override, A01 and kits remain untouched.
The empty tick has no note; its cause is not inferred. Added two native fixtures
and two tests without decoder logic changes. Displayed/raw pairs 1→2, 64→129,
127→255 do not justify a general velocity conversion. Further hardware steps
have not been requested; recheck device state before continuing.
Validation for 09/10: **2,366 workspace tests**, all twenty snapshot tests,
all-target Clippy with warnings denied, scoped formatting and whitespace pass.

Next session: user confirmed normal mode, stopped/not recording, `DRS Decode 10`
on A02, unchanged. Requested 11: copy A02 to unused A03 with grid recording off,
save as `DRS Decode 11`. Requested 12: on A03 track 8, use FUNC+SRC to assign
Single Player, leaving other controls and notes alone; save `DRS Decode 12`.
The user subsequently requested inspection with the volume mounted. Both are
now copied and twice hash-verified, then safely ejected. Each has 4,241 records.
11 gives A03 kit 2/sequence 39 with all twenty track-8 notes preserved; native
copy omits only A02's empty tick at 480. 12 changes the source selector from 2
to 0 plus three opaque kit parameters and one compact track flag. No sequence
data changes. The decoder now labels explicit selector 0 as Single Player and
2 as Subtracks, leaving missing/unobserved selectors unresolved and stale
Subtracks mapping fields uninterpreted on Single Player. Added two native
fixtures and three tests. The formerly assumed direct-mute flag at byte 61 is
now correctly described as unresolved. **2,369 workspace tests**, all twenty-three
snapshot tests, all-target Clippy with warnings denied, scoped formatting and
whitespace pass. Text/JSON inspector smoke tests retain all **213 events**.

Requested 13: after leaving USB Disk Mode, with 12/A03 stopped, hold track 8
step 1 and raise TRIG NOTE exactly one octave, preserving velocity/duration and
all other notes. Report old/new displayed pitches, save `DRS Decode 13`, then
enable USB Disk Mode. The user reported **C5 → C6**, saved 13 and requested
inspection. 13 is copied and twice hash-verified; Tonverk is safely ejected.
It has 4,241 records/213 events. Only sequence 39/event 0's explicit pitch changes
**60 → 72**, plus the UI page selection. Duration 1,200, raw velocity 129,
group/schedule 0, default note 60 and all modifiers/other notes stay unchanged.
Added one native fixture and regression test without decoder logic changes.
This verifies direct pitch editing; modifier/default precedence remains open.
No further hardware edits are requested at this checkpoint.
Validation for 13: **2,370 workspace tests**, all twenty-four snapshot tests,
all-target Clippy with warnings denied, scoped formatting and whitespace pass.

## Completed kit-builder milestone

- Tonverk Kit Builder imports `.eldrum` and portable DRS kit drafts; exports a
  new folder with the mapping, unchanged WAVs, draft and hash manifest.
- Eight subtracks, velocity layers, ordered sample variations and all five
  round-robin choices: Forward, Ping-pong, Reverse, Random, Random no repeat.
  Unknown mapping fields and imported strategies are preserved.
- Draggable stepped velocity bands, precise numeric centres, visible adjacent
  Add/Remove buttons, sample actions, concise status and contextual help.
- **Velocity tester** is visual only. The AMP **Velocity to Volume → Off** tip
  explains how to select layers without velocity also scaling volume. This is
  a manual Tonverk setting; DRS does not write it.
- Session save/reopen, crash recovery, Undo/Redo, missing-file repair, portable
  paths, WAV/region validation and asynchronous export of a captured draft.
- MIDI-only Tonverk connection by OS port names. Eight audio-track note outputs;
  bus/send/mix tracks are guarded. Clock defaults off. No invented identity,
  OS readback, dump family, pattern transfer or mixer support.

## Hardware evidence and limits

The user reported OS **1.5.1**, UI FW **34**, and authorized track **8** for the
session's diagnostic kit. This is historical authorization; recheck the current
track contents/device state before another hardware session.

Confirmed: channel-1 note/helper and DRS sequencer playback; all eight subtrack
pitches on channel 8; low/high layers; Forward cycling through three variations;
DRS export loaded on Tonverk; Tonverk-exported kit imported/re-exported by DRS.
All 48 WAVs stayed byte-identical. Tonverk's returned native centres were retained
exactly; they differ slightly from the original authored values.

Follow-up: the user reconfirmed Tonverk idle in normal mode and designated track
8. The DRS re-export loaded successfully; the user confirmed all eight low/high
pairs through checkpoint 0.6.1.16's sequencer after correcting the diagnostic
generator's zero-based channel field. The initial silent attempt went to channel
9 and is excluded from acceptance.

The focused kit acceptance follow-up is complete, with these measured limits:

- All five modes were heard: Forward ascending, Ping-pong 1–2–3–2 without
  repeated endpoints, Reverse descending, Random with repeats, Random no repeat
  without consecutive repeats in its 24-note passage.
- Spoken layer labels resolved conflicting tone-only reports. Authored centres
  32/127 and 112/127 selected low at 71, high at 72. Their native-exported centres
  gave the same result. Authored 32/127 and 96/127 selected low at 63, high at 64.
  Thus the tested authored mathematical midpoints selected the upper layer.
  This does not establish a universal internal tie rule after native quantization.
- Forward continued across a pause, reselecting the same kit, and switching to
  the other diagnostic kit and back. Spoken sequences established the last two:
  1–2–3–1, then 2–3–1–2, then 3–1–2–3. Do not assume a kit load resets its position.
- A native export retained all five strategy tokens and all four WAVs unchanged.
  Its mapping is a regression fixture; exact returned velocity values survive
  codec round trips.

These are finite observations on the session's OS 1.5.1 hardware, not exhaustive
randomness or reset guarantees. Other MIDI channels/input, clock/transport,
power-cycle resets and a general exact internal tie law remain separate coverage.

At the kit-builder checkpoint, pending work included saved Tonverk project/pattern import, live pattern fetch/write,
256-step editing, parent-scoped Subtracks lanes and kit association, audio preview,
audio conversion, or live kit assignment. At that checkpoint DRS sequencing was limited to
128 steps and triggered a loaded Subtracks kit via its parent MIDI channel.

## Historical Kit Builder build and local state — December 11

The packaged checkpoint was **0.6.1.16**, including the tester rename and AMP tip:
`dist/tonverk-checkpoint/Digi-Roll Studio.app` and its sibling DMG.
The `/Applications` installation was not replaced and no release was published.
Checkpoint 0.6.1.16 was left open on the preserved `05-ui-working.json`, with the
24.5 first-layer centre visible, playback stopped and zero sounding notes.
The saved working file's SHA-256 is unchanged from the start of the follow-up.

Local-only acceptance material: `local/tonverk-hardware-20261211/`.

Follow-up preparation is under `followup/`: a five-mode/boundary diagnostic kit,
isolated note passages, copy receipt and acceptance results. Both the existing
re-export and new kit were copied into new SD folders (58 files, every hash
verified), then the volume was safely ejected. The saved Tonverk working copy is
unchanged. The observed app session was separately preserved as
`06-resume-current-app.json`. Spoken diagnostics and their verified SD copy
receipt are under `spoken/`; source speech is under `speech-source/`.

- `04-hardware-roundtrip.json`: saved hardware round-trip baseline.
- `05-ui-working.json`: copy preserving the user's subsequent UI edit before
  the 0.6.1.15 restart; restored at the end of this follow-up without rewriting it.
  Preserve any later unsaved edits before another build/session switch.
- `hardware-export/`: captured Tonverk mapping plus WAVs and capture receipt.
- `DRS-Reexport-Hardware/`: DRS re-export whose hardware reload now passed.
- `followup/native-modes-export/`: native five-mode mapping plus four unchanged
  WAVs, with a separate capture receipt.
- `followup/acceptance-results.json`: detailed observed results and limits.
- `followup/23-app-at-finish.json`: separately saved visible app state before
  final restoration. A test-session recovery prompt briefly appeared on app
  reopening; its files and prompt were absent by the time a copy was attempted.
  Its cause/content is unverified; no recovery snapshot was archived.
- Last observed hardware state: normal mode, stopped, spoken diagnostic kit on
  track 8. The user disabled Velocity to Volume during the boundary checks;
  its state after subsequent instrument loads was not separately read back.
- Original diagnostic bundles, MIDI test sessions and hash comparison receipts
  are also in that folder. Generated audio, sessions, ports and receipts are
  excluded from Git; the synthetic and hardware-authored mapping fixtures are
  included under `crates/protocol/tests/fixtures/`.

## Validation

Review preparation, 2026-12-11:

- `cargo test --workspace --offline -q`: **2,346 passed, 0 failed** with
  macOS CoreMIDI access. The sandbox-only attempt failed the existing port
  enumeration test; no notes or transport were sent by either test run.
- `cargo clippy --workspace --all-targets --offline -- -D warnings`: passed.
- `rustfmt --edition 2021 --config skip_children=true --check` on all 12
  added Rust files: passed; `git diff --check`: passed. A broader check also
  reports pre-existing formatting differences in shared modules; those were
  left intact.
- The running app was not restarted, opened on another session, or rebuilt
  in place. All initially pending files were backed up with hashes under
  `local/tonverk-review-20261211/initial-worktree/` before review preparation.
- The multisample proposal and its plan cross-references remain separate
  local follow-up work, outside the kit-builder/acceptance PR.

Follow-up validation: all **7 Tonverk protocol tests passed**, including the new
native five-mode fixture. Clippy passed for protocol/app all targets with warnings
denied; the diagnostic helpers built and completed their note passages. Formatting
and `git diff --check` passed. Production app code was not changed in this follow-up;
the new examples, fixture/test and evidence updates remain local changes for review.

Previous packaged-checkpoint validation:

- `cargo test --workspace --offline`: **2,345 passed, 0 failed**. The existing
  CoreMIDI enumeration test requires access to macOS MIDI services outside the
  sandbox; the final full run had that access. No notes or transport were sent.
- `cargo clippy --workspace --all-targets --offline -- -D warnings`: passed.
- `rustfmt --check` on the new Tonverk modules, examples and tests: passed.
- macOS Apple Silicon package 0.6.1.16 and app/DMG signature verification: passed.
- Native interaction evidence is recorded in the kit validation document;
  the final wording changes were packaged without replacing the active app.

Hardware tests are manual and separate from these results. The full-suite check
also exposed an existing order-dependent generator test; that test now pins its
PartIds using the existing helper, without changing production generation.

## Earlier handoff — December 11

Review/import continuation, 2026-12-11:

- Merged [PR #16](https://github.com/zooloo303/digi-roll-studio/pull/16) contains
  the kit-builder commit, acceptance commit `d1b4f99`, and portable filesystem
  fixture fix `98e9c8e`. The first CI run found a Windows-invalid quoted WAV
  filename in test setup; protocol quoted-string coverage remains intact.
  Local tests after the fix: 2,346 passed; Clippy and formatting passed.
  Four-platform rehearsal at the revised commit:
  [run 48886071066](https://github.com/zooloo303/digi-roll-studio/actions/runs/48886071066).
  **macOS, Windows, Linux and Arch all passed**, all four artifacts uploaded,
  and release creation was skipped. PR #16 merged as `0785d03`; nothing was
  installed over the running app.
- The user confirmed stopped/not recording, saved **DRS Import Snapshot**,
  and entered USB Disk Mode. Its complete database and 25 assets were copied
  and hash-verified under `local/tonverk-project-import-20261211/`; the card
  was safely ejected. No MIDI was sent and the active DRS app was untouched.
- Read-only inspection found **ProjectV19**, newer compact records, one
  stored pattern, 16 sequences and 51 events. All captured database bytes
  remain unchanged. See [saved-project inspection](TONVERK-PROJECT-IMPORT-NOTES.md)
  for candidate parent/machine/mapping links, the sequence-boundary event,
  and the 256-step model audit. These notes are a separate decoder follow-up,
  not an implemented importer or part of PR #16.

Planning update, 2026-12-11: [Tonverk multisamples within Kit Builder](TONVERK-MULTISAMPLE-PLAN.md)
now describes SFZ/WAV-folder import, `.elmulti` export, migration and hardware
acceptance gates, with a pinned GitHub converter review. This is a proposal;
no multisample implementation or hardware conversion test has begun. Saved-project
import remains an independent next milestone.

1. Preserve any unsaved edits before any app-session/build switch. The decoder
   and database bridge operate offline and leave the active app untouched.
2. Review the decoder foundation independently from kit building and multisamples.
   The review URL and remote build results belong in its PR.
3. Recheck device state, then capture controlled changes to verify candidate
   associations and timing. Extend the 256-step/parent-scoped model only after
   those read-only comparisons. Live pattern access remains a separate gate.

Historical opening prompt (superseded by the December 12 handoff):

> Continue Tonverk from TONVERK-STATUS.md on codex/tonverk-project-import.
> Preserve app/local work. Use the read-only V19 decoder and obtain controlled
> captures for unresolved pattern/machine/mapping/pitch/timing associations.
> Recheck current device state before any hardware action. Keep multisample
> authoring separate; do not infer hardware laws from synthetic boundary tests.

Details: [kit evidence](TONVERK-KIT-VALIDATION.md),
[MIDI connection evidence](TONVERK-CONNECTION-VALIDATION.md),
[broader roadmap](TONVERK-INTEGRATION-PLAN.md).
