# Tonverk saved-project inspection — 2026-12-11

Research follow-up to merged PR #16, separate from its kit-builder implementation.
A read-only record decoder and inventory command are now implemented; no app
importer or 256-step editor has been added. Multisample authoring
remains in the separate `TONVERK-MULTISAMPLE-PLAN.md` proposal.

## Decoder milestone

Branch `codex/tonverk-project-import` starts from PR #16's merge `0785d03`.
`digi_protocol::tonverk_project::Snapshot` retains complete raw records while
producing a version-gated partial inventory with explicit candidate associations.
The command-line inspector shows raw ticks, event/sequence references and
diagnostics without creating a DRS session or touching MIDI. The isolated Python
database bridge reads only a temporary copy and records source hashes. See
[reader usage and limits](tools/TONVERK-PROJECT-READER.md).

The new extraction independently reproduced all 1,723 original records. The
Rust inventory finds all 51 events, all 32 tick records, and the boundary event
without loss; its candidate schedules agree with the tick keys. Original raw
values and unknown modifiers remain intact. A curated native fixture and
separately labelled synthetic corruption/256-step cases cover this foundation.
Full native project import, reliable effective child assignment, editing and
hardware-equivalent playback remain later gates.

## Controlled track 8 captures

Five fresh saves (`DRS Decode 00`–`04`) now provide native evidence beyond the
initial snapshot. The user reported pattern **A01**, external Octatrack clock at
**170 BPM**, and Page Autocopy during the length extension. The user subsequently
confirmed track 8's separate SPEED setting is **1 (1×)**. Each complete saved folder
was copied and hash-verified twice; the volume was safely ejected afterward.
Local evidence: `local/tonverk-controlled-captures-20261211/`.

- 00: 1,722 records, candidate sequence 7 empty. Differences from the historical
  snapshot are preserved and are not treated as a controlled experiment.
- 01: adding track 8/subtrack 1/step 1 adds sequence 7 event 0, explicit pitch 60
  at tick 0, and its tick reference. Other differences are UI selection only.
- 02: adding subtrack 2/step 2 adds event 1, explicit pitch 62 at tick 120, and
  its tick reference. Only the selected-child UI field changes otherwise.
- 03: setting track 8 length to 256 changes sequence 7 length from 3,840 to
  **30,720**. Autocopy adds fourteen events/ticks, repeating the two notes every
  3,840 ticks. Pattern metadata and the other sequences remain unchanged.
- 04: four new notes, listed below, retain all sixteen earlier events. There
  are twenty events and nineteen tick records: step 129 holds two children.

| User-entered subtrack | Step | Explicit pitch | Raw tick | Event id |
| --- | --- | --- | --- | --- |
| 3 | 128 | 64 | 15,240 | 16 |
| 4 | 129 | 65 | 15,360 | 17 |
| 5 | 255 | 67 | 30,480 | 18 |
| 6 | 256 | 69 | 30,600 | 19 |

This establishes **120 ticks per step for this capture**, the six observed
child pitches, and multiple children on the same parent sequence/tick. It does
not establish speed scaling, arbitrary pitch overrides, other machine types,
subtracks 7/8 or cross-pattern kit sharing. The group candidate equals the
zero-based step in these unshifted notes; wider group semantics remain unknown.
The historical sequence 1 event at its stored length is still retained and
diagnosed, not explained or repaired by this experiment.

Five unchanged structural subsets with source/fixture hashes are committed under
`crates/protocol/tests/fixtures/tonverk-os151-controlled/`. Three regression tests
cover checkpoint progression, native autocopy, and the four late-step notes with
the shared tick at step 129. The decoder already handled these bytes without
algorithm changes. App editing remains limited to 128 steps.

### Pattern copy and instrument replacement: 05–06

The user copied A01 to the unused A02 slot, saved `DRS Decode 05`, then changed
only A02 track 8's Subtracks instrument and saved `DRS Decode 06`. Both complete
eight-file databases were copied, hash-verified twice and extracted from private
copies. The newly referenced instrument folder was also copied with verified
hashes (14 files including its four WAVs, definition, draft, manifest and Apple
metadata). Tonverk was safely ejected. Local evidence is in `05-pattern-copy/`
and `06-instrument-change/` alongside the earlier captures.

- **05:** 2,998 records. Copying adds 1,237 records and changes only the existing
  master pattern id from 0 to 1. A02 is pattern 1 with kit 1 and sequences 16–31;
  its track 8 references sequence **23**, whereas A01 track 8 still references
  sequence **7**. Both have twenty events and nineteen ticks at length 30,720.
  Their track 8 event/tick bytes match exactly after removing the sequence prefix.
  All A01 pattern, kit and sequence records remain unchanged.
- **06:** 3,003 records. The only existing record changed is kit 1 / node 804 /
  parameter 168, f32 **4.0 → 0.0**. Mapping **0** is newly added and identifies
  **DRS Modes and Boundaries**, plus four new sample references. Mapping zero is
  therefore valid, not a missing/off sentinel. Both machine selectors stay 2.0;
  kit 0's track 8 mapping stays 4. All patterns and sequences remain byte-identical
  to 05, including both copies of the boundary notes.

This is controlled evidence for the A01/A02 kit and sequence associations and
the track 8 instrument selector in this ProjectV19 layout. It does not prove a
general sequence-allocation formula, all pattern slots, other machine selectors,
or effective pitch/modifier precedence. The full snapshots retain all mapping
and asset bytes; the two 185-record test subsets omit personal mapping/sample
bodies and contain only both pattern headers/track-8 records, both sequences,
and each kit's track-8 selector fields. Two native regression tests cover the
separate parents, copied notes, unchanged source kit, and valid mapping id zero.

### Note velocity and duration: 07–08

Fresh user confirmation: normal mode, stopped/not recording, `DRS Decode 06`
on A02, unchanged since capture. The user set only track 8/subtrack 1/step 1 VEL
to **64**, saved 07, then changed only that note's LEN from its default to **10**
and saved 08. The user subsequently confirmed the default as **1/4 note**. Both eight-file
projects (261,872 and 261,876 bytes) were copied and hash-verified twice before
safe ejection. Both contain 3,003 logical records.

- 06→07 changes only sequence 23/event 0, plus the selected page/subtrack UI.
  The note's velocity override becomes raw **129**; its sequence default stays
  raw 201. This single point does not establish a general MIDI conversion rule.
- 07→08 changes exactly one record: sequence 23/event 0. The note record changes
  from `020200013c0181010000` to `020201b009013c0181010000`. The optional field
  immediately after the note variant becomes present with unsigned varint
  `b0 09` = **1,200**, matching LEN 10 at 120 ticks per step/speed 1. Pitch 60,
  velocity 129, group 0 and schedule 0 stay unchanged.
- The saved sequence default duration remains **480 ticks**. The decoder keeps
  this separate from the explicit override and leaves all other note duration
  overrides absent. The user-confirmed quarter note agrees with 480 ticks at
  this speed. Infinite/special values remain uninterpreted. A01, kit/mapping
  records and every other note are intact.

The decoder now recognizes the bounded optional duration field and exposes
`duration_ticks` on note candidates plus `default_note_duration_ticks` on
sequences. Unsupported option tags, truncated/overflowing/noncanonical varints,
and trailing bytes still produce opaque events with exact raw bytes preserved.
Two additional 185-record native subsets and three regression tests cover the
velocity observation, explicit/default duration distinction and malformed input.
Full velocity conversion and effective pitch/modifier precedence remain open.

### Independent child velocities on one tick: 09–10

The user reconfirmed normal mode, stopped/not recording, 08/A02 unchanged. At
track 8 step 129 (page 9/trig 1), subtracks 1 and 4 already shared tick 15,360 and
group candidate 128. The user set only subtrack 4 VEL to 127 and saved 09, then
only subtrack 1 VEL to 1 and saved 10. Both complete eight-file projects were
copied and hash-verified twice before safe ejection. Each has 3,004 records;
project sizes are 261,902 and 261,903 bytes respectively.

- 08→09 changes event **17** (pitch 65) to raw velocity **255**, preserving
  event 8 (pitch 60) with no velocity override. One additional tick record at
  tick **480** contains `0200`, an empty event list. Its cause is not inferred;
  it is preserved and never treated as an extra note.
- 09→10 changes only event **8** to raw velocity **2**, retaining event 17's
  raw 255. Both keep their schedule, group and absent duration overrides.
- The shared tick continues to reference `[8, 17]`. The earlier step-1 note
  retains raw velocity 129 and duration 1,200. A01, kits/mappings, all other
  notes and modifier collections remain unchanged. Each full capture still
  contains 142 events; sequence 23 has twenty events and twenty tick records
  (nineteen populated, one empty).

Observed displayed/raw velocity pairs are now **1→2, 64→129, 127→255**. These
exclude a universal `2 * displayed + 1` rule; they do not establish the full
conversion or quantization behavior. Keep raw bytes. The two 186-record native
fixture subsets and two tests verify independent child edits despite a shared
tick/group, preservation of previous overrides, and the empty tick record.
No production decoder change was needed for these captures.

### A03 copy and Single Player selector: 11–12

After fresh confirmation of unchanged 10/A02 in normal mode, stopped/not
recording, the user copied A02 to A03 and saved 11, then selected Single Player
on A03 track 8 and saved 12. Both full folders were copied and hash-verified
twice before ejection: 11 has ten files/116,977 bytes, 12 has eight files/354,847
bytes. Both extract to 4,241 logical records despite different database layouts.

- 10→11 adds 1,237 records for pattern 2, kit 2 and sequences 32–47. Existing
  changes are the master pattern id and one UI field. A03 track 8 references
  sequence **39**; its twenty event records preserve the existing note overrides.
  The empty tick at 480 in A02 is absent from the copied A03 sequence. All
  nineteen populated tick lists match; no musical event is lost.
- 11→12 changes only five existing records: kit 2/node 804/parameter 0 changes
  f32 **2.0 → 0.0**; three other kit fields (808/2, 810/9, 814/2) and byte 61
  of pattern 2's compact track-8 record also change. Their wider semantics are
  unresolved. In particular, the earlier source comment calling byte 61 a
  direct-mute bit was not established and has been corrected to an unknown flag.
  All sequence records, A01/A02 and their kits remain unchanged.

The inventory now labels explicit source selectors **0 = Single Player** and
**2 = Subtracks**, as candidates grounded in these captures. Missing, non-finite
or other unobserved selector values remain unresolved, never defaulted. The
previous Subtracks mapping parameter 168 remains stored as zero in kit 2, but
it is not interpreted as a mapping when the machine is Single Player. No Single
Player sample assignment or audible playback is inferred. Two 284-record native
subsets retain the three patterns' track-8 data, all three parent sequences and
the changed selector/opaque fields. Three tests cover A03 copy, machine labeling,
stale mapping preservation and missing/unsupported selector handling.

### Direct pitch edit: 13

The user reported A03 track 8, step 1 changing **C5 → C6**, then saved 13 and
enabled USB Disk Mode. The eight-file project (354,845 bytes) was copied and
hash-verified twice before safe ejection; it contains 4,241 records. Exactly two
records differ from 12: event 0 in sequence 39 changes
`020201b009013c0181010000` → `020201b00901480181010000`, and the selected UI page
changes from Source to Trig. The event's explicit pitch byte changes **60→72**;
duration 1,200, velocity 129, group 0 and schedule 0 are unchanged. The sequence
default note remains 60, all modifier collections remain unchanged, and all
other musical records are intact. This verifies the direct per-note pitch field
on Single Player, not modifier/default precedence for notes lacking that field.
A 284-record native fixture and one regression test cover the change; no decoder
logic change was required. The full capture retains all 213 events.

## Capture and preservation

The user confirmed Tonverk stopped/not recording, saved the loaded work as a
new **DRS Import Snapshot** project, and confirmed USB Disk Mode. Captured the
complete `User/Projects/DRS Import Snapshot` directory: **8 files / 167,874 bytes**,
including CURRENT, MANIFEST, OPTIONS, SST and the empty WAL. Each destination
hash matched a second source read. Copied **25 referenced assets / 4,706,133
bytes** (23 samples and two `.eldrum` definitions); none was missing. Rechecked
all source project hashes, then safely ejected the volume. No MIDI was sent,
no card file was written, and the running DRS app was left untouched.

Local-only evidence is under `local/tonverk-project-import-20261211/`:

- `capture/DRS Import Snapshot/`: original complete capture, unchanged.
- `capture-receipt.json` and `asset-capture-receipt.json`: paths and SHA-256s.
- `card-assets/`: copied assets at their card-relative paths.
- `inspection-copy/`: disposable database copy used for inspection.
- `records.json`: all 1,723 keys and exact value bytes, encoded as hex.
- `read_snapshot.py`, `read-receipt.json`, `inspect_associations.py`, and
  `association-report.json`: reproducible bounded inspection and findings.

Used **rocksdict 0.3.29** in an isolated local virtual environment, raw-byte mode,
`AccessType.read_only()`, and checksum-verifying iteration. All eight database
files remained byte-identical. The wrapper nevertheless creates
`rocksdict-config.json` in the disposable copy; the first preservation assertion
caught this, and the receipt explicitly records that sidecar. The capture and
card were never opened by the database reader. No repair, recovery write,
compaction, or shipping dependency was introduced.

## Schema gate: this is ProjectV19

Observed root tag **ProjectV19**, with **PatternV2**, **SequenceV3**,
**NodePresetV3**, and **GlobalTrackV1**. The captured OPTIONS file says RocksDB
10.4.2, table format 5, Snappy, XXH3 and BytewiseComparator.

The pinned [Tonverk Merger schema](https://github.com/romainguerif/tonverk-merger/blob/ab56be858897cd053b1e018e8b1b944803dc759e/SCHEMA_SPEC.md)
is useful prior research, but documents ProjectV12 with older object versions.
Its expanded field paths cannot decode this capture directly: pattern-track,
event, tick, sample, mapping and modifier values are now compact blobs, while
sequence metadata remains expanded. Numeric preset values are directly under
`parameters/<id>`, without the old `/data/data` suffix. Preserve opaque values
and reject unsupported interpretations instead of treating missing old paths
as defaults. No third-party implementation code was copied.

## Observed associations and remaining hypotheses

- Exactly one stored pattern, slot **0**, unnamed; active pattern id is 0.
  It contains 16 compact track records. All 128 kit shells exist, but only
  kit 0 has populated presets (219 nodes). This supports a slot-0 association;
  a one-pattern capture cannot establish the rule for other slots.
- Sequences **0–15** exist. Their track records end in the matching 0–15 byte;
  that is a candidate sequence reference, not a decoded/generalized contract.
- SRC node candidates **104, 304, 804** each have parameter 0 as f32 **2.0**,
  consistent with Subtracks in the older reference and the known track-8 kit.
  Missing selectors on other tracks do not prove their machine type.
- On those three nodes, parameter **168** is respectively **1.0, 2.0, 4.0**.
  Mapping ids 1, 2 and 4 exist; id 4 embeds `DRS Spoken Acceptance` and its
  known `.eldrum` path, id 2 embeds `Chirp`. This is strong candidate mapping
  linkage, still requiring an isolated change/capture to verify parameter 168.
- Track-8 repeated parameter groups are spaced **66** ids apart in this
  capture (171, 237, …, 633), not the older research's 54-id voice spacing.
  Do not reuse the old voice offset table on OS 1.5.1.
- There are **51 event records**: 45 in sequence 0, three each in sequences
  1 and 2. Compact tick records were fully consumed as a leading byte `02`,
  unsigned variable-length count and event ids. Every event resolves exactly
  once, across 32 tick records including empty ticks. This is a structural
  cross-check within this capture, not a complete codec specification.
- Sequence 0's explicit-pitch candidate records contain seven drum pitches
  (60, 62, 64, 65, 67, 69, 72), in one shared parent sequence. Sequence 7 has
  no events despite its loaded diagnostic kit. Kit slots and sequenced lanes
  must remain separate concepts; do not manufacture eight persisted child
  sequences per Subtracks parent.
- Sequence 2's three note-shaped records omit the explicit-pitch byte. Their
  event modifiers contain f32 values 67, 71 and 72. Effective child/pitch
  assignment needs modifier/default precedence, not just the event prefix.
  Keep those events unresolved until that precedence is verified.
- Note-shaped and shorter, possible lock-only records coexist. Preserve both
  event- and group-modifier collections, event identity, raw velocity and
  unsupported fields; the default velocity byte is **201**, not MIDI 0–127.

## 256-step model implications

Pattern length is **3,840 ticks**; sequence 1 is **15,360 ticks**, while the
other 15 sequences are 3,840. Using the prior research's 120 ticks per step
gives 32 and 128 steps, but the units still need a controlled V19 capture.
Sequence 1 contains an event at **tick 15,360**, exactly its stored length
(step 129 under that conversion). Preserve it as stored and surface the
out-of-loop position; do not drop, wrap or clamp it. This snapshot does **not**
prove steps 255/256, independent child lengths, or hardware playback of that
boundary event.

Current DRS constraints verified in source:

| Area | Current limitation | Required foundation |
| --- | --- | --- |
| `core/model.rs` | `PLockLane::new` takes only 128 entries; `Track.length_steps` is already u16 | Explicit lane capacity; reject loss rather than silently truncate |
| `core/edit_ops.rs` | `lane_slot`, lock moves and Add Bar use fixed 128-step limits | Pass capacity through editing/clipboard/transform operations |
| `core/device.rs`, `app/ui/tracks.rs` | Tonverk model and length control cap at 128 | 256-capable editing only after model/validation migration |
| `core/midi_import.rs`, `generator/arrange.rs` | Device length selection and fixed p-lock allocation | Device/lane-aware generation and import |
| `engine/scheduler.rs`, app recording/selection | Identity is device + flat track index | Parent-scoped lane identity through cursors, recording, mute/solo and undo |
| `core/session.rs`, `core/project.rs` | One unassociated kit draft; session versions 1/2 | Explicit pattern/parent/instrument references and versioned migration |

Proposed import boundary: an immutable snapshot with original keys/values,
schema tags and provenance; decoded facts plus diagnostics; then a separate
conversion into editable DRS data once supported. Lane addresses should include
device, pattern, physical parent and a child/parent-automation discriminator.
Child lanes may be views over shared source events, retaining source event and
modifier ids. Separate source routing identity from child trigger pitch.

Use u16 counts and indices (256 steps, indices 0–255), retain original integer
ticks alongside any derived fractional DRS position, and preserve lengths,
reset/change timing and overrides independently. Existing hardware codecs keep
their measured 64/128-step layouts. The next session format must make older
apps refuse nested/256-step data rather than silently discard it.

Before an editor: verify steps **128, 129, 255, 256** (indices 127, 128, 254,
255), notes and lock-only events, nested parents, copy/undo/save/reopen,
selection/paging, generation, scheduling and recording. Add controlled V19
captures with a second pattern, one mapping change, an explicit child-pitch
override, a changed length and late-page events. Recheck current hardware state
and preserve current work before that new session. No further hardware action
is authorized by historical track-8 acceptance alone.
