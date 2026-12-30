# Read-only Tonverk project research tools

The separate [P5 offline export experiment](TONVERK-PROJECT-EXPORT.md)
uses this reader for verification. Folder import remains read-only.

## Setup and USB Disk Mode

For patterns, open **Setup → Data Transfer** with Tonverk in the session.
**OUT → Export project…** stays disabled during offline testing. If the disk
is already mounted and MIDI is unavailable, add Tonverk with **+ Add a box**.
Setup checks mounted volumes for the three user directories below. A renamed
card or an SD reader can match. The app cannot identify the USB mode from
MIDI. Check the displayed disk path, especially with more than one card.

1. Stop playback. Save the project on Tonverk before importing.
2. For patterns, click **IN → Import project…**. For instruments, select
   **Tonverk kit** or **Multi Player** in **Kit Builder**, then click
   **Send to Tonverk…**. If the disk is missing, the dialog waits while
   you connect USB and select
   **Settings → USB Disk Mode** on Tonverk. Press **Yes** twice.
3. **IN** lists saved folders under `User/Projects`. The app copies the
   selected database to temporary local storage and verifies each file.
   Only this copy goes to the reader described below. Preview the patterns,
   choose untouched slots and confirm. Samples and unsaved edits stay on
   Tonverk.
4. **Kit Builder** sends the active draft, even without MIDI. Confirm
   the disk and a new folder in `User/Drum Sets` or
   `User/Multi-sampled Instruments`. The app stages the bundle locally,
   verifies the copied WAVs and copies the native mapping last. It leaves
   existing folders alone. An interrupted export may leave a partial new
   folder. Project and pattern write-back remain unavailable.
5. After the preview appears or export verification finishes, safely eject
   the disk on the computer, then press **No** on Tonverk. See
   [Elektron’s manual §17.1](https://www.elektron.se/media/2026/11/Tonverk-User-Manual_ENG_OS1.5.0_261125.pdf#page=79).

## Import into Digi Roll Studio

Choose **Session → Import Tonverk Project**. You can preview a copied local
ProjectV19 folder or the extracted `records.json` described below. For the latter,
DRS reads JSON directly. Source records embedded in a saved DRS session can be
previewed again from the same menu. No native database, asset or MIDI access
is required to reopen. Use **Setup → + Add a box → Tonverk** for an offline
destination. The app offers only untouched slots and checks them again when
applying the selection. Undo restores the previous contents and source list.

Studio includes a native RocksDB reader with Snappy support in every package.
Kit Builder, Setup and Session use it automatically. No Python setup is
required. To import just an instrument, open **Kit Builder → TV → Project
instruments** and choose **From Tonverk** or **Project folder…**. Allow
the WAV copies to finish before ejecting the disk.

A separate Studio process opens a verified private copy read-only, checks
database checksums and compares SHA-256 inventories of the source and
private files before and after reading. The reader accepts flat local saves
up to 4,096 files and 512 MiB. Studio limits each snapshot to 500,000
records and 64 MiB. Earlier readers may reject sessions with a snapshot
above their 250,000-record limit.
Extracted JSON and embedded sources bypass the database process.

The preview covers the whole source. Skipping a pattern omits it from the
editable slots. Format 3 retains the full snapshot, including original stored
paths. See [P2 results and fidelity limits](../TONVERK-STATUS.md) before
sharing or playing an imported session. The older inspector notes below
describe the history of the decoder.

### Pattern selection and later banks

Use **Clear all**, then check the source rows to import. The bank filter
only changes which rows are visible. The count includes checked rows in
other banks. The destination menu offers untouched slots through H16 and
excludes slots assigned to other rows. To release a destination, uncheck
its row. The preview reserves matching slots first. On confirmation, Studio
adds any required banks on the selected Tonverk only. Undo clears imported
content and leaves added slots available to scenes.

In ProjectV19, a compact track can reference a sequence above 127. Studio
reads the complete variable-length reference. A default-settings save can
also contain events without a pattern object. In that case Studio can
infer track positions from unclaimed sequences in the matching 16-track
block with a KitV2 shell. The preview reports this assumption. Check the
default 1× rate and any muted tracks before playing. Explicit references
take priority. Unknown machine selectors remain muted.

### Velocity and trig conditions

Studio reads note velocity from the event or, if absent, from the sequence
default. Each pair of adjacent bytes starting at an even value gives the same
MIDI velocity. For example, 174 and 175 both give 87. The raw byte stays in
the source. Zero-velocity results and unresolved conflicts with group
settings still produce a warning in the preview.

Select a Subtrack in Drum Steps. A conditional note stays visible even on
passes where it is silent. **FILL ON** plays while the transport’s FILL button
is active. **FILL OFF** plays when it is inactive. A blank FILL cell has no
fill restriction. **COND** shows PRE, NEI, 1ST, their inverses and supported
loop ratios. A ratio such as 2:4 fires on the second of four passes.
Studio also reads conditions accompanied by other scalar modifiers. Those
additional settings remain in the embedded source.

The preview counts FILL and COND as subsets of the notes. Unknown modifiers
and native parameter locks remain in the saved source records. DRS does not
send those locks to the device. The FILL button controls DRS playback.

For a pattern imported in an earlier build, choose **Session → Import Tonverk
Project → Embedded** and import into untouched slots. Select the destination
slot in the current scene. This keeps any edits to the earlier import intact.

## Extract from a copied project

Use a complete saved project folder, including CURRENT, MANIFEST, OPTIONS, SST
and WAL files. Never select an individual SST or the live `.system` database.
The user must save and copy from hardware after confirming its current state;
these commands do not retrieve unsaved hardware work.

For independent research and comparison only, the standalone Python tool
below uses the original OS 1.5.1 capture environment. The offline project
writer experiments also use that environment. These tools run separately
from Studio.

```sh
python3 -m venv local/tonverk-reader-venv
local/tonverk-reader-venv/bin/python -m pip install -r tools/tonverk-research-requirements.txt
local/tonverk-reader-venv/bin/python tools/tonverk_snapshot.py \
  '/path/to/local/copied/project' 'local/new-snapshot'
```

Python 3.9+ is required. The output parent must already exist; the output
directory must not exist. Outputs are `records.json` and `receipt.json`.
The latter records every source-file SHA-256 plus the extracted JSON hash.

The source is only copied and hashed. The database opens a disposable copy with
raw bytes, explicit read-only access and checksum verification. Original source
and database-file hashes must stay unchanged. RocksDict creates its own
configuration sidecar even in read-only mode; this is allowed only inside the
temporary copy and is disclosed in the receipt. No recovery/repair/compaction
is requested. Links, incomplete projects, nested/existing output destinations,
and common Unix mounted-volume source paths are refused. Sources must already
be local copies; this helper does not discover or ingest cards.

## Inspect the extracted records

The Rust inspector uses existing workspace dependencies and never opens the
database or any referenced asset. It accepts a JSON array of objects with
`key` and `value_hex` strings. Duplicate keys, invalid hex and excessive sizes
are rejected instead of silently repaired.

```sh
cargo run -p digi_protocol --example tonverk_project_inspect -- \
  local/new-snapshot/records.json

cargo run -p digi_protocol --example tonverk_project_inspect -- \
  local/new-snapshot/records.json --json

# Optional display conversion, observed at 1x and 1/2x in controlled track 8 saves:
cargo run -p digi_protocol --example tonverk_project_inspect -- \
  local/new-snapshot/records.json --ticks-per-step 120
```

Default output keeps raw ticks. JSON also keeps raw ticks and cannot be combined
with the display conversion option. Derived steps use wide integers and retain
fractional remainders; positions beyond a sequence's length remain present.

`digi_protocol::tonverk_project::Snapshot` owns the immutable complete raw
records. Its JSON re-export preserves every key and value byte, including
unknown fields and schema versions. JSON formatting/order is not preserved.
`inspect()` returns a separate partial inventory and diagnostics. Unsupported
root versions produce no interpreted patterns/sequences. Unsupported child
versions or compact layouts remain opaque; no defaults or empty music are
invented to fill gaps. The summary is not a replacement for the raw snapshot.

The private acceptance test uses the app reader on all 44 saved projects
under `local/tonverk-controlled-captures-20261211/` (00–13),
`local/tonverk-controlled-captures-20261212/` (14–31) and
`local/tonverk-p2-validation-20261212/` (32–43). The normal workspace suite
uses only structural fixtures, including the
[P2 measurements](../crates/protocol/tests/fixtures/tonverk-os151-p2/README.md).

```sh
cargo test --offline -p digi_roll_studio --test all tonverk_project_archives -- --ignored --nocapture
```

## Original one-pattern capture

- 1,723 records; one stored pattern; 16 sequences; 128 kit shells; four mapping
  ids; 23 sample records.
- 51 event candidates and 32 tick records. Every event has exactly one decoded
  tick reference; candidate event schedules agree with their tick keys.
- Candidate Subtracks parents 1/3/8, with candidate mappings 1/2/4. Missing
  machine selectors remain unresolved.
- One diagnostic for an event at the stored sequence length (tick 15,360),
  plus the general partial-decoder diagnostic. No event is clipped or wrapped.
- Raw default velocity 201 is preserved. Explicit pitch candidates are shown
  separately from unresolved pitch/modifier cases; no effective pitch is guessed.

These are observations from one snapshot, not generalized hardware acceptance.
Pattern-to-kit, compact-track sequence references, machine selectors, mapping
parameter 168, note/lock variants and group semantics need controlled captures.
Only observed compact shapes are recognized. Arbitrary modifier and sample
mapping bodies remain raw; there is no promise of hardware-equivalent playback.

## Validation and next gate

The native structural fixture contains an unchanged, documented 455-record
subset without user asset paths or audio. Synthetic tests separately cover
steps 128/129/255/256, fractional ticks, malformed/truncated records, unknown
versions, duplicate/dangling references, schedule disagreements and preservation.
The Python refusal tests require no RocksDB installation:

```sh
python3 -B -m unittest discover -s tools -p test_tonverk_snapshot.py
cargo test -p digi_protocol --test all tonverk_project
```

Controlled captures below extend this baseline. The chronological observations
are limited to the tested cases. Existing DRS editing remains at 128 steps.

### Controlled native timing evidence

The track 8 length/late-page part of that gate is now captured on A01. Separate
native saves establish the first six child pitches (60, 62, 64, 65, 67, 69),
120 ticks per step in this experiment, length 30,720 for 256 steps, and notes at
steps 128/129/255/256. Page Autocopy preserved the first two notes and generated
fourteen copies; step 129 then contains two different children on one tick.
Five curated native snapshots and three tests cover this evidence separately
from the synthetic cases. See the fixture README and import notes for hashes,
exact changes, and limitations. The user separately confirmed track 8 SPEED is
**1 (1×)**, with external clock at 170 BPM. Other speed settings and capture
gates above remain open; no app import or editing behavior changed.

Two subsequent native saves cover copying A01 to A02 and replacing only A02's
track 8 instrument. A01 retains kit 0/sequence 7/mapping 4; A02 gets kit 1 and
sequence 23, with mapping 4 changing to **0** on replacement. The sequence bytes
remain unchanged, and zero is a valid mapping id. Curated fixtures and two more
tests cover these observed associations. Broader slot allocation, speed scaling,
duration/velocity and pitch overrides remain open; no native writer is added.

### Per-note overrides

Controlled 07/08 saves now establish one velocity point (displayed VEL 64 → raw
129) and one finite note duration (LEN 10 → 1,200 ticks at speed 1). JSON note
candidates expose an optional `duration_ticks`; sequences expose the separate
`default_note_duration_ticks` (480 in this capture, also shown in text output).
Absent overrides stay absent. No effective-duration fallback, special/infinite
duration interpretation or general velocity conversion is applied. Unknown
layouts and malformed duration options/varints still remain opaque. Two native
fixture subsets and three tests cover these observations and their bounds.

09/10 further verify independent velocities for subtracks 1 and 4 sharing step
129/tick 15,360/group 128. VEL 127 on subtrack 4 stores raw 255; the subsequent
VEL 1 edit on subtrack 1 stores raw 2 without changing its neighbor. These are
observations, not a general conversion formula. An incidental empty tick at 480
is retained as an empty list, never turned into a note. Two native fixtures and
tests cover these cases; no decoder logic changed for this follow-up.

11/12 add native A03-copy and Single Player evidence. A03 track 8 uses sequence
39/kit 2 and preserves all notes; the machine switch writes explicit selector 0,
while Subtracks uses 2. JSON now includes `machine_candidate` (`single_player`,
`subtracks`, or null), and text output names these two observed machines. Missing
or other selectors remain unresolved. A stale Subtracks mapping field is retained
but not applied to Single Player. Three tests cover copy behavior, labeling and
unknown selectors; unrelated flag changes remain raw and uninterpreted.

13 verifies a direct Single Player pitch edit: displayed C5→C6 changes the
explicit pitch byte 60→72 on one note, preserving its velocity, duration, group,
schedule, sequence default and modifier records. A native fixture/test covers
the existing decoder behavior. Effective pitch when explicit pitch is absent or
modifiers conflict remains unresolved; no playback-equivalent fallback is added.

### Additional controlled observations (14–27)

- Single Player grid notes carry explicit pitch. The `default_note` change
  affects the observed new grid entry and leaves existing pitches intact.
- A lock-only event can have no parameter locks. AMP PAN on both a yellow trig
  and a note produced identical group payloads at 32R. A +1/384 shift moved a
  note by five ticks and kept its group. Do not regenerate groups from ticks.
- `speed_candidate` reports 1 or 0.5 on the observed compact layouts. The grid
  stayed at 120 ticks per step in both. Retain ticks and rate separately.
- `event_modifier_ids` and `group_modifier_ids` include opaque records.
  `group_pan_candidates` recognizes the observed single track 8 PAN layout.
  `group_note_candidates` reports raw duration and velocity floats separately
  from per-event duration ticks and velocity bytes. Other combinations remain
  raw. The inventory applies no conversion or playback precedence.
- Machine selector 1 identifies Multi Player in 27. The mapping candidate uses
  parameter 86. Only Subtracks uses 168. An inactive machine can leave a stale
  value in the same preset. Missing or unrecognized selectors remain unresolved.

See [controlled comparisons](../TONVERK-PROJECT-IMPORT-NOTES.md) for the exact
test conditions and the [native fixture log](../crates/protocol/tests/fixtures/tonverk-os151-controlled/README.md)
for the scope of each subset.

### Mapping replacement and remaining subtracks (28–31)

28 independently changes parameter 86 on a Multi Player instrument change.
A02's last two grid-entered subtracks complete the observed child pitches
60/62/64/65/67/69/71/72. VEL 63 on the seventh child stores event byte 127.
On A03 the same displayed value was a group float near 0.498. Preserve both
representations separately. The inspector exposes `modifier_pitch_candidate`
on the observed Chirp note layout with no explicit pitch. The three candidates
in sequence 18 are 67, 71 and 72. This does not establish general playback
precedence. No playback, app-session mutation or native write is performed.
