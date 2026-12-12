# Read-only Tonverk project research tools

This milestone inventories a copied **ProjectV19** snapshot. It does not load
music into the DRS session, play it, write a project, or access MIDI. The running
app can remain open. Multisample authoring and 256-step editing are separate.

## Extract from a copied project

Use a complete saved project folder, including CURRENT, MANIFEST, OPTIONS, SST
and WAL files. Never select an individual SST or the live `.system` database.
The user must save and copy from hardware after confirming its current state;
these commands do not retrieve unsaved hardware work.

The Python bridge is a **development dependency only**, pinned to the reader
used on the captured OS 1.5.1 project. It is not a shipping-app dependency and
has not completed a Windows/Linux native-database compatibility spike.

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

# Optional display assumption only; not a verified V19 hardware timing law:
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

## What the captured project currently yields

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

The next gate is a small controlled V19 capture set: second pattern/kit, one
mapping change, one pitch override, one length change, late-page events and
non-default note duration/velocity. Recheck device state and preserve current
work first. Only then generalize decoding and design editable parent-scoped
lanes/session migration. Existing DRS editing remains at 128 steps.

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
