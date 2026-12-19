# Tonverk P5 offline project export

## Studio pattern edits

Build 24 keeps **Setup → OUT → Export project…** disabled. The native
project writer runs only in offline tests. It creates a new project in a
private temporary directory and normally removes it after verification.
The isolated pitch trial can retain a verified local copy as described below.

`ProjectPlan` compares selected slots with the immutable ProjectV19 import.
It uses the original pattern IDs even when import assigned different DRS
slots. Select patterns from one source only. On recognized Subtracks,
Single Player and Multi Player tracks the offline writer supports the following.

- Add a new note with explicit pitch, delete a note or move it within the
  same native sequence. Copy a chord or a drum row within that sequence.
  Drum Steps keeps the stored source pitch on a row copy. The planner uses
  the destination trigger pitch on its private clone, as playback does.
- Change velocity to a measured value of 1, 63–66, 72, 86–88, 100 or 127.
- Change length to 1–30,720 whole ticks at 120 ticks per step.
- Change pitch or place a note off-grid by an exact number of ticks within
  its step. The resulting schedule must stay inside the loop.

The planner matches surviving notes by native sequence and event ID.
It preserves unchanged overrides, including alternate velocity encodings.
New notes use sequence defaults where they match. New IDs start above the
largest event or event modifier ID in the original sequence. Moving a note
keeps its ID and updates both the event and its tick references. The group
follows a whole-step move. Microtiming keeps the original step group.

For a move, an emptied tick retains the observed empty list `0200`. For a
deletion, the writer removes the tick record if the last reference goes away.
The latter policy reverses a captured addition. We have no independent
hardware capture of a delete. Unchanged sibling references retain their order.

Alt-drag, clipboard placement, Duplicate bar and Copy into retain the original
`NoteSource`. An optional `tonverkCopy` flag on the Studio note distinguishes a
copy from its original across save and reopen. The flag is absent on ordinary
notes. It never enters the native database. Copies receive fresh IDs in time
and pitch order, even if the original moved or was deleted. Unchanged copies
retain raw velocity and duration overrides. Import and editor ID repair do
not mark copies. Track length changes remain unsupported.

For older sessions with multiple unmarked claims on one event, the note at
the imported pitch, step and microtiming keeps the ID. Without a unique
match the plan fails. A lone unmarked claimant is treated as a survivor.
Copies must match their complete source and cannot clone locks or modifiers.
Different pitches can share a tick. Swaps are checked at their final positions.

The writer rejects foreign or altered sources, collisions at the same pitch and
tick, broken references, unsupported timing, implicit pitches in a sequence
being restructured, and edits to modifiers, automation or track settings.
Within-group timing edits can preserve an existing group lock, as in 18 → 19.
Studio routing, mutes and solos stay local.

**Single Player held TRIG trial.** Ordinary note edits target events.
`ProjectPlan::single_player_trig` separately tests two held edits on an
isolated on-grid note with event velocity byte 129 and duration 1,200 ticks.
First set VEL 63 on an unmodified group. After reimport, set LEN 8 on
that exact velocity group. Neither step rewrites the event. Shared groups,
extra edits, unknown events, locks and other transitions are rejected.
Staging accepts only these two group transitions, one per batch.
Setup OUT remains disabled.

The writer checks the entire source against the import, applies one RocksDB
batch to a private copy, and checks every record after staging and again
after copying to a new folder. It preserves unknown records and asset
references. It does not copy external samples or instruments.

Run from the repository root with the private OS 1.5.1 archives present and
`DRS_TONVERK_PYTHON` set to the [pinned reader](TONVERK-PROJECT-READER.md).

```sh
cargo test --offline -p digi_core --test all tonverk_export
cargo test --offline -p digi_roll_studio --lib p5_ -- --include-ignored --nocapture
```

| Source | Edited copy compared with | Records checked per copy |
|---|---|---:|
| Decode 33 | 34, 35 and 36 after one, two and three velocity edits | 4,273 |
| 07-velocity | 08-duration after changing length to 10 steps | 3,003 |
| 12-single-player | 13-pitch after changing pitch to MIDI 72 | 4,241 |
| 18-note-pan | 19-microtiming after moving event 20 from tick 240 to 245 | 4,248 |
| 29-child7 | 30-child8 after adding S8 step 8 | 4,272 |
| 30-child8 | 29-child7 after removing S8 step 8 | 4,270 |

All eight comparisons passed. The writer kept the source subtrack selection
for 35, 36, 29 and 30 and the original parameter page for 13. All other
records matched the hardware saves.

A ninth native copy combined deletion, movement and insertion in one batch
on Decode 30. The writer removed events 17 and 21, moved event 20 to step
129 alongside 8, and added 22 on step 256 alongside 19. Reimport confirmed
the note positions, length and velocity. The original project stayed intact.
Separate fixture tests cover two remapped patterns and malformed tick lists.
Hardware loading and playback of these outputs remain untested.

### Editor round trips

The [headless roll tests](../crates/app/src/ui/pianoroll/tests/p5.rs)
drive real egui gestures. Clipboard placement uses the core command directly.
The [drum test](../crates/app/src/ui/tonverk_disk/tests.rs) calls the same
child copy operation as Drum Steps. These tests import into Studio A06,
save and reopen with the Session panel in temporary storage, export a
fresh database and reimport. Session recovery is disabled and no MIDI
ports are supplied. The roll tests also compare source files byte for byte,
check the exact changed keys and compare every reimported note on T8.
Reopening an unchanged output produces no further edits.

| Source | Operation and result | Changed keys | Output records |
|---|---|---:|---:|
| Decode 12, A03 T8 | Delete event 1. Alt-drag event 0 twice, resize and change velocity. Tick 0 holds IDs 0, 20, 21 at pitches 60, 64, 67. | 5 | 4,241 |
| Chord | Delete middle voice 20. IDs 0 and 21 remain. Two fresh exports matched across every record. | 2 each | 4,240 each |
| Sparse chord | Swap pitches at tick 0, exchange events 2 and 3 across steps 33 and 34, then Alt-drag the moved voice. New ID 22 skips the holes. | 8 | 4,242 |
| Swaps | Paste both voices at step 25 and delete original 21. IDs 23 and 24 retain distinct lengths and velocities. | 5 | 4,244 |
| Decode 27, A03 T8 | Draw a Multi Player major triad at step 13. VEL 93 blocks the plan. Shift-drag to 72 yields pitches 60, 64, 67 with velocities 86, 72, 100. | 4 | 4,287 |
| Decode 30, A02 T8 | Copy S8 into S7. Event 20 disappears. S8 keeps 21, S7 receives 22 and tick 840 lists both in that order. | 4 | 4,272 |

Both a move and an Alt-drag onto an occupied pitch and tick failed during
planning after session reopen. Fixture tests also reject ambiguous legacy
copies and altered, foreign or locked sources. The editor's default chord
taper can produce unmeasured velocities. No velocity interpolation is enabled.

### Recommended hardware sequence

The [pitch trial](../TONVERK-STATUS.md#p5-pitch-trial--december-17)
passed USB readback and loaded with the intended pitches. The operator
read **64 / 10** on A02 T8 S1 and **100 / 1/4** on A03 T8 while holding
step 1. Both event records contain velocity 129 and duration 1,200 ticks.
Save As to **DRS P5 Pitch 72 R1** preserved all 213 events, including
both sets of raw values. A03 T8 gained a group record on step 2, with
the same payload seen on a default Single Player trig in Decode 38.
The selected parameter page changed to Trig. No other records changed.
On separate reload, the operator confirmed C6 and D5 on A03 T8 steps 1
and 2. Both held trigs showed VEL 100 / LEN 1/4. These results do not
establish playback. See the [panel comparison](../TONVERK-PROJECT-IMPORT-NOTES.md#pitch-72-panel-check--december-17).

On **DRS P5 Pitch V63**, step 1 showed C6 / 63 / 1/4 on reload and step 2
remained D5 / 100 / 1/4. The opt-in piano-roll test reproduced all 4,243
records from a disposable copy of R1. Reimport and a subsequent pitch
change on event 2 preserved both step groups.

**DRS P5 Pitch L8** added group duration 2.0 for LEN 8. The hardware
save also changed the VEL 63 float and nine kit fields. The length-only
test starts with V63 and resizes C6 in the roll. It verifies the captured
duration, the original velocity bytes and all 4,242 other records.
Both L8 versions reimport at C6 / 63 / 8. The hardware save and Studio
export differ in the group velocity bytes and nine kit records.

**Pause transfers here.** Check the held steps after reloading L8. To
isolate the extra changes, use a fresh Save As from V63 without edits
as a control, then repeat only LEN 8 from a fresh reload of V63 under
another unused name. Compare group 0 and kit 2 preset 1504 separately.
Keep the captures as evidence even if the changes do not recur. Once
the discrepancy is understood, a separately approved load of the
Studio length-only copy can check C6 / 63 / 8 against D5 / 100 / 1/4,
followed by Save As, readback and a separate reload.

To verify the three private captures per save and the format 3 round trip,
use the pinned reader and run `cargo test --offline -p digi_roll_studio --test all tonverk_pitch_ -- --ignored`.

To reproduce the pitch-only editor test and retain its local output, set
the pinned reader as above and run the following command.

```sh
DRS_KEEP_P5_PITCH=1 cargo test --offline -p digi_roll_studio --lib p5_roll_pitch_only -- --ignored --nocapture
```

The test creates a unique `local/tonverk-p5-pitch-72-*/` directory. Only
`project/` contains native files. The adjacent JSON files are Studio sessions.
The test accepts no device destination. Keep Setup OUT disabled. Before a separately approved
trial, check the active project, unsaved work, OS and card backup. Use an
unused project name for each transfer and another for each Save As.
Verify the source, exported files, logical changes and asset availability
before transferring. Never open the card database directly.

1. **Pitch only.** Use Decode 12 A03 T8 step 1, MIDI 60 → 72 (C5 → C6
   on the panel). Sequence 39 event 0 should be the sole changed record.
   Compare with 13, accounting for its parameter page. Record held VEL
   and LEN independently on A02 T8 S1 and A03 T8. Raw event values do
   not establish what Single Player displays or plays. Check step 2
   unchanged. Test Decode 07 → 08 length separately.
2. **One insertion.** Use Decode 29 A02 T8 S8 step 8. Expect event 21,
   pitch 72 and tick 840. Check S7 step 7 remains. Compare against 30
   with the original subtrack selection retained.
3. **Measure structural rules on disposable hardware saves.** Starting
   from separate copies of 30, capture a nonfinal deletion (S7 step 7),
   a subsequent addition and a whole-step move individually. Compare
   event numbering, empty versus absent ticks and group changes with
   the planner before transferring these edits. Measure VEL 93 separately.
4. **Chords and swaps.** First add one voice to an existing tick, then
   remove a middle voice and add a new one after reload. Check sibling
   order, identity, pitch, length, velocity and audible playback. Test
   pitch swaps and step swaps separately before combining operations.

At every stage inspect neighbors, other patterns, kits, routing and sample
references. Stop on a warning or unexplained difference. After Save As,
recapture with matching file reads, compare every record on a disposable
copy, then switch to a control and separately reload the resave. Record
playback and panel observations separately from database equality.

### Continuing offline

Start with `crates/core/src/tonverk_export/project/sequence.rs` for note
matching and tick changes. The compact encoders and reference validation
live in `crates/protocol/src/tonverk_project.rs`. The test-only entry point
is `crates/app/src/ui/tonverk_disk/project.rs` with the private RocksDB
operation in `tools/tonverk_stage.py`. Native tests use the local
`tonverk-controlled-captures-20261211` and `tonverk-controlled-captures-20261212`
archives and the earlier P5 copies under `local/`.

## Original fixed trials

The standalone experiment accepts three pinned local OS 1.5.1 ProjectV19 saves,
**Decode 33**, **Decode 35** and **Writer Zero R1**. Each mode selects its own source.
It runs independently of the installed app and running sessions. It offers no
card destination, overwrite, MIDI, transport or general session export.

## December 16 offline results

All six runs under `local/tonverk-p5-20261216-batch-<mode>/` passed.
Each `project/` holds just the exported native files. Use these final runs
for review. Earlier probes include a diagnostic run with a host log path.

| Mode | Files | Reopened logical records | Reimported A01 T1 target |
|---|---:|---|---:|
| `exact` | 8 | All 4,273 match 33. Every file name, size and SHA-256 matches the capture. | VEL 87 |
| `roundtrip` | 9 | All 4,273 match 33 after read-write open and close with zero puts. | VEL 87 |
| `velocity` | 10 | All 4,273 match the independently saved 34 after one put. | VEL 64 |
| `velocity63` | 10 | All 4,273 match DRS P5 V063 after one put. | VEL 63 |
| `s5-64` | 10 | All 4,273 match Decode 36 after one put on Decode 35. | S5 step 11 VEL 64 |
| `multi-64` | 10 | All 4,273 match Decode 36 after one batch on Writer Zero R1. | All three VEL 64 |

The writer runs rotated the WAL and MANIFEST, changed CURRENT and added
an OPTIONS file. Each edit also added a small SST. The original SST was
unchanged. The writer reports RocksDB 9.8.4 and the native save reports
10.4.2. Both use Snappy and table format 5.

The two Decode 33 edits target S3 step 13. Only byte 6 (zero-based) of
`/project/data/sequences/00000/data/events/0000000033` changed from
`af` to `81` for VEL 64 or `7e` for VEL 63. Events 25 and 50 share
tick 1440 and survived unchanged.
The [reference pair](../TONVERK-PROJECT-IMPORT-NOTES.md#p5-reference-pair)
does not establish an inverse velocity formula. Different encodings can
display the same velocity. Other edits, layouts, schemas and projects are
outside this trial.

All 41 stored sample paths and five mapping bodies survived. Four mapping
bodies contain visible instrument paths. A stored path may be inactive.
External samples and instruments are absent from the exported folders.
The tool never resolves or opens asset paths. A separate check found
all 41 WAV paths and four candidate instrument paths in the verified
card backup. Their file hashes matched the backup manifest. Mapping
selection, routing behavior and audible results remain unchecked.

## VEL 63 offline comparison

The writer used Decode 33 and the previously measured byte 126 for
this trig. After the export closed and DRS reimported it, the verifier
checked all three local captures of DRS P5 V063 against the pinned
reader receipt. A second comparison reopened disposable copies of
Decode 33, the export and the third V063 capture. The export and V063
had identical logical snapshots. The export contained ten native files
and the compacted hardware reference contained eleven. All 217 other
events and 4,055 non-event records matched the source. The VEL 63
export was transferred to a fresh folder named **DRS P5 Velocity 63**.
The card readback matched all ten exported files and all 4,273 logical
records. The hardware trial followed on December 16.

## S5 step 11 offline comparison

The new mode imports Decode 35 and changes A01 T1 S5 step 11 from VEL 88
to 64. The exporter uses the measured byte `80` (hex) on event 45 at tick
1200. S5 step 3 also displays 64 but retains `81` on event 43. Normalizing
both to the same value would corrupt the comparison. The planner rejects
other edits, including a change to that neighbor's original byte.

After reopening the exported project, DRS matched the independent Decode
36 save across 4,273 records. Relative to Decode 35, only event 45 byte 6
changed, from `b1` to `80`. The other 217 events and all 4,055 non-event
records were unchanged. See the [hardware results](#hardware-results) for
the subsequent load and Save As.

## Three simultaneous edits

Writer Zero R1 has the same selected subtrack as Decode 36. Their complete
snapshots differ in exactly three bytes, all at offset 6 in sequence 0.
The exporter uses the hardware resave as its source. It checks Decode 36
only after the batch closes and DRS reimports the result.

| A01 T1 | Event | Tick | VEL | Raw byte (decimal) |
|---|---:|---:|---|---|
| S3 step 13 | 33 | 1440 | 87 → 64 | 175 → 129 |
| S5 step 3 | 43 | 240 | 87 → 64 | 174 → 129 |
| S5 step 11 | 45 | 1200 | 88 → 64 | 177 → 128 |

One format 3 session holds all three edits. The native bridge requires
the complete measured plan in the order above. A missing, repeated,
stale or unexpected event prevents submission of the batch. All 215
other events and 4,055 non-event records matched the original. The
different encodings of 87 and 64 remain specific to these trigs.

## Hardware results

On December 14, 2026 the operator tested the first three exports on Tonverk
OS 1.5.1. The December 16 trials targeted VEL 63 on Decode 33 and VEL 64
on Decode 35.
Each transfer used a fresh project folder. Each Save As used another new name.

| Trial | Initial load on A01 | Hardware Save As and recapture | Separate reload |
|---|---|---|---|
| Exact copy C | No warnings | All 4,273 records identical to Decode 33 | Unchecked |
| Zero-edit writer | T1 S3 step 13 showed VEL 87 | Only the selected T1 subtrack changed | VEL 87 |
| VEL 87 → 64 | Same trig showed VEL 64 | Only the selected T1 subtrack differed from Decode 34 | VEL 64 |
| VEL 87 → 63 | Same trig showed VEL 63 | Only the selected T1 subtrack differed from DRS P5 V063 | VEL 63 |
| VEL 88 → 64 | T1 S5 steps 11 and 3 both showed VEL 64 | All 4,273 records identical to Decode 36 | Both VEL 64 |
| Three-edit batch | S3 step 13 and S5 steps 3 and 11 showed VEL 64 | All 4,273 records identical to Decode 36 | All three VEL 64 |

In the three Decode 33 writer trials the operator inspected S3, S2 and S5 in that order.
S2 and S5 both displayed the default 100. The only change relative to
each transferred snapshot was `/project/data/ui_settings/data/subtracks/00000`
from `02` to `04`, consistent with finishing on S5. Comparing the three
hardware resaves directly eliminates this shared UI change. Only byte 6
of event 33 differs (`af`, `81`, `7e`). All 217 other events and all unrelated
records match. After ejection on December 16, the operator explicitly loaded
Velocity 64 R1 and then Velocity 63 R1, reading 64 and 63 in succession.
DRS reopened the VEL 63 resave in format 3. Three USB reads
agreed on all 205 files in 24 named projects, including 197 unchanged files.

**S5 V64.** The operator loaded DRS P5 S5 V64 on A01 and saved it as
DRS P5 S5 V64 R1 without warnings. All three R1 captures retained decimal
128 on step 11 and 129 on step 3. The eight native files differed physically
from the ten-file export, but all 218 events and 4,055 other records matched
the export, including the S5 selection. DRS reopened the save in format 3.
Three reads agreed on all 223 files, including all 215 prior files.
After safe ejection, the operator switched to Velocity 64 R1 and read VEL
87 on S5 step 3 and 88 on step 11. Loading S5 V64 R1 again returned both
to 64 without warnings.

**Multi 64.** The operator confirmed 87, 87 and 88 on Writer Zero R1,
loaded DRS P5 Multi 64 and saved DRS P5 Multi 64 R1 without warnings.
The three R1 captures matched the batch export, Decode 36 and S5 V64 R1
across all 4,273 records. Relative to Writer Zero R1 only the three
velocity bytes listed above changed. All 233 previous project files
were unchanged. DRS reopened the resave in format 3 at 64, 64 and 64.
After safe ejection, the operator switched to Writer Zero R1 and read
87, 87 and 88, then loaded Multi 64 R1 and read 64 on all three trigs.
Both hardware reloads completed without warnings.

The first exact-copy Save As had inconsistent USB reads. A locked SD
reader produced a checksum-valid capture with all events intact. The
discrepancy did not recur in the final trials with Spotlight indexing
disabled on the Tonverk volume. Its cause remains unresolved. Keep the
two original captures separate. Compare every file and reopen a
disposable local copy with checksums enabled before accepting a result.

The hardware evidence covers three source saves from the same project series,
one OS version, three single-trig edits and one fixed three-trig batch.
The CLI receipts describe offline runs only. Separate
hardware evidence is in the private `local/tonverk-p5-card-20261214/SESSION.md`.

## Reproduce privately

Use the [pinned reader environment](TONVERK-PROJECT-READER.md#extract-from-a-copied-project)
and a checkout with Cargo dependencies cached. The December runs used the
existing interpreter below. Each suffix must be new. The only accepted
destinations are new siblings of the archive under the checkout's ignored
`local/` directory.

```sh
PYTHON=local/tonverk-project-import-20261211/reader-venv/bin/python
"$PYTHON" -IB tools/tonverk_export.py exact trial-copy
"$PYTHON" -IB tools/tonverk_export.py roundtrip trial-zero
"$PYTHON" -IB tools/tonverk_export.py velocity trial-edit
"$PYTHON" -IB tools/tonverk_export.py velocity63 trial-edit-63
"$PYTHON" -IB tools/tonverk_export.py s5-64 trial-s5-64
"$PYTHON" -IB tools/tonverk_export.py multi-64 trial-multi-64
```

1. [The bridge](tonverk_export.py) pins the receipt and snapshot hashes in
   `local/tonverk-p2-validation-20261212/33-c3-s1/` or its sibling
   `35-c5-s3/` for the S5 trial. The batch uses three verified captures
   in `local/tonverk-p5-card-20261214/usb-baseline/save-zero-09/`.
   The bridge hashes every native
   file before and after export and verifies the complete copy. The reader
   opens only a disposable copy. No database library opens an archive.
2. [The DRS helper](../crates/core/examples/tonverk_p5.rs) imports the
   reader output into a fresh session, applies the selected edits, saves and
   reopens format 3 in memory. [The planner](../crates/core/src/tonverk_export.rs)
   checks lane, step, pitch, event, group, tick, modifiers and raw velocity.
   Restoring only those velocities must reproduce the entire original session. Unknown
   records stay embedded. No other session fields are written to RocksDB.
3. Writer modes use a private staging copy. The writer checks all original
   target values before submitting a single RocksDB `WriteBatch` for the
   edits. It flushes, reads back each changed event and closes. The zero-edit
   mode skips batch submission. The isolated reader reopens a
   disposable copy of the result. Every key and value is compared and DRS
   reimports the output. Only then does the verifier read the reference
   receipt and snapshot from `34-c3-s13/` for S3 VEL 64, the private Test 12
   `velocity-map-12/` captures for S3 VEL 63 or `36-c5-s11/` for S5 and multi-64.
4. Require a successful exit and `verified.json`. Failed runs can leave
   partial output. Never reuse a run directory. The receipt includes file
   hashes, physical differences, changed keys and verified velocities.
   `baseline.json`, `records.json`, `dependencies.json` and writer logs are
   private evidence outside the project. Keep the entire run out of Git.

Synthetic checks require no hardware or private data.

```sh
cargo test --offline -p digi_core --test all tonverk_export
python3 -B -m unittest discover -s tools -p 'test_tonverk*.py'
```

## Hardware gate

First recheck the active project with the operator. Preserve unsaved work
and agree on a new disposable destination before any transfer. Recheck
the export against its receipt and confirm the destination is unused.
Start with the exact copy. The zero-edit writer run isolates container
compatibility before the velocity edit. For each approved trial, inspect
the target and its neighbors, other patterns, kits, routing and assets.
Save under another fresh name, recapture and compare all logical records,
including opaque values. Explain any device-generated differences before
expanding scope. Follow the [write acceptance criteria](../TONVERK-INTEGRATION-PLAN.md#9-verification-and-write-acceptance).
