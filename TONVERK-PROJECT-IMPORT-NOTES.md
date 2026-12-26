# Tonverk saved-project inspection — 2026-12-11

These notes follow the hardware captures in chronological order. The original
decoder work preceded the app importer and 256-step editor. Both are now
implemented. See the [December 14 checkpoint](TONVERK-STATUS.md) for measured
coverage and the [P5 export handoff](TONVERK-STATUS.md#p5-handoff--native-saved-project-export).
Multisample authoring remains a separate proposal.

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
At this stage, project import, child assignment, editing and playback were
still ahead. Later captures below establish the supported cases.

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
algorithm changes. At this checkpoint the app still had a 128-step limit.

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

### Pitch 72 panel check — December 17

The operator loaded DRS P5 Pitch 72 successfully and confirmed the notes.
The operator then compared the two held trigs on the TRIG page within
the same loaded project. The event columns below are from the verified
USB readback before loading. The panel columns are hardware observations.

| Step 1 on T8 | Pitch | Event velocity byte | Duration in ticks | Group 0 modifier | Held VEL | Held LEN |
|---|---:|---:|---:|---|---:|---:|
| A02 S1 Subtracks, sequence 23 | 60 | 129 | 1,200 | absent | 64 | 10 |
| A03 Single Player, sequence 39 | 72 | 129 | 1,200 | absent | 100 | 1/4 |

Both sequences store default velocity 201 and duration 480. The original
measurements of 129 and 1,200 were on Subtracks in 07–08. Copying A02
to A03 and changing machine in 11–12 retained the event data. The
verified USB readback differs from 12 only at event 0 pitch byte 6.
It differs from 13 only at the selected parameter page. The 22–25 and
38–41 Single Player captures show held edits changing group records.
A03's panel readings match its sequence defaults. This is consistent
with a group-level display on Single Player. Pitch and machine differ
between the patterns. Neither the displayed values nor the pre-load
records establish which values sound.

**Pitch 72 R1 Save As.** Three matching captures preserved both events
above, their sequence defaults and the absence of group 0. The operator
observed the panel difference on the initial load. The device retained
the raw values across Save As. All 213 event records and every tick
matched the transfer. Of 4,241 original records, 4,240 matched and one
UI field changed from Source to Trig. The 4,242nd record is
`/project/data/sequences/00039/data/group_modifiers/00001`, associated
with A03 T8 step 2 (D5). Its bytes `02000000000000000000000000000000`
match group 0 on A01 T4 in Decode 38. There is no decoded velocity or
duration override. The record is the only difference from Decode 13.
Preserve it. The capture does not explain why it appeared.

**Separate reload.** The operator confirmed A03 T8 step 1 C6 and step 2
D5, both at VEL 100 / LEN 1/4 while held. Only step 1 has explicit
velocity and duration on the event. The step 2 group record did not
produce a different reading. Which values sound remains untested.

**Pitch V63.** The operator set only A03 T8 step 1 VEL to 63, saved as
DRS P5 Pitch V63, then switched to R1 and reloaded V63 after USB capture.
The held readings were C6 / 63 / 1/4 and D5 / 100 / 1/4. Three matching
reads found a single new key relative to R1,
`/project/data/sequences/00039/data/group_modifiers/00000`. Its payload
`0200000000000000000000000000010000fffcfc3e00` has a velocity scalar
and no duration. Every pre-existing record matched, including both events,
the step 2 group and all 134 tick records.

The new velocity has bits `0x3efcfcff` (about 126/255). The earlier
confirmed VEL 63 in 24–27 used `0x3efeff01` (about 127/255). Keep the
exact floats. Interpolation and general playback precedence remain unknown.
For the measured Single Player combination of event byte 129 and the new
group value on an isolated on-grid trig, Studio uses 63 and reports the
underlying event byte in the preview. The source retains both. Studio still
shows the stored note length of 10 steps even though the held LEN was 1/4.

**Pitch L8.** The operator reported LEN 8 (1/2) on A03 T8 step 1. Three
reads of DRS P5 Pitch L8 agreed. Relative to V63, 4,233 of 4,243 records
matched. Sequence 39 group 0 became
`020000000001000000000040000000000000000001000001fffe3e00`.
Duration 2.0 is consistent with two quarter notes. The velocity changed
to the other observed VEL 63 float. Event 0 retained velocity byte 129,
1,200 ticks and MIDI 72. No other sequence record changed.

The nine other changes were in kit 2 preset 1504. Parameters 3, 17, 39,
55, 69, 78, 86 and 96 moved from zero to `87c3613d` (about 7/127).
Parameter 50 moved from zero to `0000603d` (7/128). All nine were zero
in Decode 11–31 and 17 earlier USB snapshots checked. Their cause is
unresolved. Exclude these changes when reproducing a length edit. The
offline writer also keeps the original velocity bytes. Studio recognizes
the two observed VEL 63 representations with LEN 8 over this isolated
event. General group precedence and hardware playback remain open.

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

This section records the original design audit. For the implemented model,
see [sequencing and session migration](TONVERK-STATUS.md#sequencing-model-and-session-migration--december-12).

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

## Controlled follow-up — 2026-12-12

The user confirmed normal mode, stopped, 13/A03 unchanged, track 8 available.
The archived 13 database matched its source receipt and a new extraction matched
all 4,241 records byte for byte. Further full comparisons and capture receipts
are under `local/tonverk-controlled-captures-20261212/`. Each comparison uses
a private copy. Hardware observations below concern OS 1.5.1.

### Single Player grid entry and default NOTE (14–15)

14 adds two records to 13. A single tap on A03 track 8 step 3 produces sequence
39 event 20 (`020200013c000102f001`, explicit pitch 60, no duration or velocity
override, group 2, schedule 240) and tick 240 referencing that event. In 15 the
unheld TRIG NOTE change affects only `default_note` (60→62). The user read C6
on held step 1 and C5 on held step 3, matching the stored explicit pitches 72
and 60. Both saves have 4,243 records and 214 events. The card was ejected
after source and archive hash verification.

The inventory exposes the stored note and the keys of event and group modifier
records separately. The original sequence 2 has no explicit pitches on events
2, 3 and 4, yet all three have modifier records. Sequence 0 has modifier keys
without matching events, plus an apparent lock-only event 77 with a 72.0 float
in its modifier. A modifier's presence or embedded float alone cannot establish
which pitch to play. Retain unknown records even when no event references them.

### Lock trigs, AMP PAN and microtiming (16–19)

The user reported PAN 32R and a +1/384 offset. Full copies matched source
hashes after inspection and the volume was ejected. Each has 215 events.

| Save | Records | Native change on A03 track 8 |
| --- | ---: | --- |
| 16 | 4,245 | Empty yellow trig at step 4 adds event 21 (`02010103e802`) and its reference at 360. Variant 1, group 3, no modifier. |
| 17 | 4,246 | PAN 32R on the yellow trig adds group modifier 3. UI page also changes. |
| 18 | 4,247 | Same PAN on step 3 adds identical group modifier 2. Neither event changes. |
| 19 | 4,248 | +1/384 moves event 20 from tick 240 to 245. The reference moves to 245 and the list at 240 is now empty. Group 2 and both modifiers are unchanged. |

These are two independent dimensions. Event variant determines whether the
step triggers a note in this example. The group record carries the parameter
lock on either kind of trig. Preserve the group when editing a schedule.
The inspector recognizes the exact single-pan header from this experiment and
reports the trailing little-endian float (32R gave bits `0x3f418306`). Other
targets or combinations stay opaque. No general parameter table or conversion
to displayed pan is inferred.

### Half speed and a new default-pitch trig (20–23)

In 20 only A03 track 8's compact track record changed. Byte 2 (zero-based)
went from 1 to 2 when SPEED went from 1× to ½×. Sequence 39 retained 30,720
ticks, the 245-tick offset position and all modifiers. In 21 a new step 5 still
landed at tick 480, with group 4, explicit pitch 62 and no velocity or duration
override. The user saw D5 and VEL 100. The stored sequence default velocity
remained 201. Interpret 1× and ½× separately from source tick positions. Other
ratios and audible scheduling have not been verified.

22 adds group modifier 4 for VEL and 23 changes only that
record for the user-reported maximum LEN 128. Event 22 never changed. The
velocity-shaped float has bits `0x3f008082` and the duration-shaped float is
32.0. Keep these separate from the per-event byte and ticks on the Subtracks
captures. The original request for 22 was VEL 63, but the user
subsequently saw 64.
The local folder name records the request only. The 20–23 record counts were 4,248, 4,250, 4,251 and 4,251. All four
copies were checked against source hashes before safe ejection.

### Velocity correction, shorter duration, pitch and Multi Player (24–27)

24 changes only the group 4 velocity bytes to `01fffe3e` (little-endian
float ≈0.49803928). After 27 the user checked and reported VEL 63 on the
same step. Those bytes are identical through 24–27. The earlier 22–23 value
≈0.50196087 is consistent with the user's corrected observation of 64. These
two group values are distinct from direct per-event velocity bytes.

25 changes only that group's duration float from 32 to 2.5 when going from LEN
128 to 10, consistent with quarter-note units in these two examples. 26 changes
only the step 5 event's explicit note byte from 62 to 67 (D5→G5). Default note
62, the group overrides and original schedule are preserved. 24–26 each have
4,251 records.

27 switches track 8 to Multi Player, preserving every sequence. The selector
changes from 0 to 1, node 804 parameter 86 appears at 3, and a new mapping 3
names the factory instrument 4 Toys. The previous Subtracks parameter 168
remains at 0. Another kit parameter, UI page and 30 new sample references
account for the remaining changes (4,283 records). Each full project retained
216 events. All four copies were hash-verified before safe ejection. Neither
audio nor factory mapping bodies are included in fixtures.

### Multi Player replacement and remaining child lanes (28–31)

- 28 replaces 4 Toys with Anemone. The only changed existing record is kit 2
  node 804 parameter 86 (3→5). A new mapping 5 and 15 sample references appear.
  All 216 events survive in 4,299 records. This isolates the Multi Player
  selector for the instrument independently of the machine switch.
- 29 switches to A02. Track 8 subtrack 7 at step 7 adds sequence 23 event 20
  (pitch 71) and tick 720. The pattern and selected subtrack fields change.
  The new save also omits mapping 3 and exactly the 30 sample records added
  for 4 Toys in 27. No cause is assumed for that omission. Anemone remains.
  There are 4,270 records and 217 events.
- 30 adds subtrack 8 at step 8 as event 21 (pitch 72) and tick 840. Only the
  selected child also changes. The observed subtrack pitches in order across
  the controlled grid entries are **60, 62, 64, 65, 67, 69, 71, 72**.
- 31 changes only event 20's velocity override to raw 127 plus two UI fields.
  The user held step 7 again and confirmed VEL 63. Both 30 and 31 have
  4,272 records and 218 events. All eight pitches coexist
  on the same 256-step parent. There is no new group velocity record.

All four source folders and copies were hash-verified before safe ejection.
The mapping and sample observations concern database records only. No factory
sample audio was needed for these comparisons.

### A02 track 3 Chirp grid readback (31)

The previously ambiguous event records, event modifiers, group modifiers and
default note in sequences 2, 18 and 34 match the original sequence 2 fixture
byte for byte. All three notes omit explicit pitch. In 31, A02 track 3 points
to sequence 18 with default note 60. Three hardware grid positions correspond
to three different middle floats in its event modifiers.

| Event | Tick | Page / trig | Observed subtrack | Modifier pitch candidate |
| --- | ---: | --- | --- | ---: |
| 2 | 960 | 1 / 9 | 5 | 67 |
| 3 | 2,400 | 2 / 5 | 7 | 71 |
| 4 | 2,880 | 2 / 9 | 8 | 72 |

The inspector exposes a separate `modifier_pitch_candidate` only for a
recognized note without an explicit pitch, with the entire observed three-float
layout, finite plausible values and an integral pitch. There is no scan for
floats, no automatic default pitch and no inferred precedence for conflicting
overrides. Lock-only events never acquire pitch. Grid positions establish
visible lane associations, not independent audible playback.

The user also saw a red page 1 trig 3 on subtrack 7 in the working pattern,
confirmed by a photo. After revisiting earlier projects the user reported it
absent there. A fresh comparison of **every saved A02 from 05 through 31**
found the same track 3 record and identical complete sequence 18 key/value
sets in all 27 saves. There are only three ticks, 960, 2,400 and 2,880, and
three events. No tick 240, group 2 or additional event is present. The
working-state discrepancy is unexplained. Do not insert a fourth note or
attribute the light to a particular cause. The user had navigated away, so
no recapture of that working state was attempted. Local comparison report
`A02-track3-all-saves.json` is beside the December 12 captures.

## P2 hardware follow-up — 2026-12-12

Starting point `0511f64`. The original 31 archive reproduced all 4,272
records. After the operator removed the visible A02 T3 subtrack 7 step 3
trig, the on-card 31 and Save As 32 matched one another exactly at the
logical level. Compared with archived 31, both have an **empty** tick
240 (`0200`) in sequence 18 and three changed UI fields. All 218 events
are identical. The cause of the earlier grid light remains unknown.
The independent copy of the later card state is in
`local/tonverk-p2-validation-20261212/card-31-recheck/`.

### A01 track 1 held velocity

The operator read these five values before editing, then set one held
TRIG VEL per Save As to 64. The table reports the actual event bytes.

| Save | Subtrack | Step | Sequence 0 event | Original VEL | Original byte | New byte |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 33 | 3 | 1 | 27 | 86 | 172 | 129 |
| 34 | 3 | 13 | 33 | 87 | 175 | 129 |
| 35 | 5 | 3 | 43 | 87 | 174 | 129 |
| 36 | 5 | 11 | 45 | 88 | 177 | 128 |
| 37 | 8 | 3 | 83 | 72 | 145 | 129 |

Each save changed only byte 6 (zero-based) of its target event, plus
occasional UI selection changes and the switch from A02 to A01 in 33.
At tick 240, event 28 remained intact while 43 and 83 changed separately.
The operator rechecked subtrack 5 steps 11 and 3 in 37. Both displayed
64 despite storing 128 and 129 respectively. Likewise 174 and 175 both
displayed 87. Preserve the original byte alongside the display value.
These observations cover all five unresolved T1 bytes across 51 notes
in archived 31. They do not establish a universal inverse conversion.

### P5 reference pair

Decode 33 and 34 have identical sets of 4,273 logical keys. The sole
changed key is `/project/data/sequences/00000/data/events/0000000033`.
It addresses the A01 T1 S3 step 13 measurement above.

| Hardware save | VEL | Exact value in hex |
|---|---:|---|
| 33 | 87 | `020200014001af010ca00b` |
| 34 | 64 | `02020001400181010ca00b` |

On December 14 all eight files in each archive matched their capture
receipts. Both extracted snapshots matched the hashes in
`34-c3-s13/diff.json`. Comparing their contents reproduced this one byte
change. The [P5 writer trial](tools/TONVERK-PROJECT-EXPORT.md#hardware-results)
subsequently reproduced this difference between two hardware resaves.
Reloading the control and edited resaves showed VEL 87 and 64 respectively.
The measured pair does not establish a general inverse velocity formula.

### P5 held velocity follow-up — December 14

On the same A01 T1 S3 step 13, the operator read each value on the
Tonverk and saved each change under a fresh name. The baseline and the
return to 64 from 63 both matched all 4,273 logical records of Decode 34.
Each other save differed from 34 only at byte 6 of sequence 0 event 33.
All 217 other events matched, including the two at the same tick.

| Save suffix | Displayed VEL | Event byte (decimal) |
|---|---:|---:|
| V Base | 64 | 129 |
| V063 | 63 | 126 |
| V064 | 64 | 129 |
| V065 | 65 | 131 |
| V066 | 66 | 133 |
| V127 | 127 | 255 |
| V001 | 1 | 2 |
| V100 | 100 | 201 |

V100 retained an explicit event byte even though its displayed velocity
matched the default. The importer now recognises 126, 131, 133 and 201
as event velocities when no group velocity competes. All eight local
snapshots passed format 3 save and reopen with the original event bytes
and full logical records intact. The measurements fit rounding
`VEL × 255 / 127` on this trig. Other measured events store alternative
bytes for the same displayed value, so preserve the originals. The
writer accepts 87 to 64 and [87 to 63](tools/TONVERK-PROJECT-EXPORT.md#vel-63-offline-comparison)
on the original Decode 33 trig. Both passed hardware reload by December 16.
The [S5 step 11 trial](tools/TONVERK-PROJECT-EXPORT.md#s5-step-11-offline-comparison)
uses the independent 35 → 36 pair. On December 16 the hardware resave
matched all 4,273 records of 36. S5 steps 3 and 11 kept bytes 129 and
128 respectively. Both showed 64 after a separate hardware reload.

### Single Player group length on A01 T4

Before 38, the operator confirmed an empty Single Player track with no
sample. Step 1 in 38 displayed C5, VEL 100 and LEN 1/4. This added sequence
3 event 0 (pitch 60, no event velocity or duration), tick 0 and a group 0
record without an explicit duration. Each subsequent save changed exactly
one record in the entire project, `sequences/00003/data/group_modifiers/00000`.

| Save | Held LEN | Group duration (f32) | Little-endian bytes |
| --- | ---: | ---: | --- |
| 39 | 10 | 2.5 | `00002040` |
| 40 | 64 | 16.0 | `00008041` |
| 41 | 128 | 32.0 | `00000042` |

The **entire** group payload in 40 matches archived 31's group 128 on
sequences 1, 17 and 33. This supports LEN 64 for the three T2 notes at
step 129. Their position is still outside the loop. Group 64 on the
lock-only events also matches. Keep those events lock-only. Special
lengths, audible duration and other playback rates were outside this test.

### Missing machine selector on A01 T2 and T4

In 37 the operator read Single Player on T2 and T4. Kit 0 nodes 204 and
404 both lacked parameter 0. T4 kept that omission through note entry
and all three length edits. T2's original sequence remained intact.

- 42 required an instrument choice for Multi Player in this workflow.
  Loading Anemone reused existing mapping 5. Node 204 parameter 0 appeared
  as 1.0 and parameter 86 as 5.0. This combined change added 72 fields at
  node 204 and one at 210, plus two UI selection changes. No sample,
  mapping, pattern or sequence record changed.
- 43 returned to Single Player. Only node 204 parameter 0 (1.0 → 0.0)
  and node 210 parameter 9 changed. Parameter 86 still held 5.0 but was
  inactive. Compared with 41, 43 retained all 73 added fields. Returning
  to the original machine did not restore the original preset bytes.

Both absence and explicit zero were observed with Single Player. Only
these two absent selectors have direct readback. Preserve absence as
distinct from zero and avoid assigning unknown machines across other kits.

All twelve saves (32–43, 96 native files) and the separately copied
on-card 31 (12 files) passed source and archive hash checks. Both batches
were safely ejected. Offline re-extraction reproduced each JSON snapshot,
and the original 32 archive checks still pass. Local receipts, full diffs,
inventories and `check_captures.py` are in `local/tonverk-p2-validation-20261212/`.
The private snapshots include sample paths. No DRS session, MIDI, importer
or playback changes were made.

## Native instruments in Kit Builder — build 26

Use **Kit Builder → TV → Project instruments**. Choose an embedded session source,
a copied project folder (the Setup IN Python reader), or extracted records.json.
Pick an instrument, then choose the local backup root containing User or Elektron.
**Check samples** previews any issues before opening or replacing the matching
draft. The other editor stays intact. Undo and session save use the normal
draft workflow. WAVs stay linked to the selected root until exported.
No parent FX, routing, sequencer changes or hardware assignment are involved.

The single-slot layout described in [TeD0R's tvai notes](https://github.com/TeD0R/tvai/blob/main/docs/tonverk-project-format.md#writing-into-a-device-made-os-150-project-2026-12-15)
was the starting point. The reader was independently implemented and extended
using DRS captures. The observed ProjectV19 / signal flow 59 subset follows.

- Prefix 02, zone count, then pitch byte, little-endian f32 key centre and
  layer count per zone. Counts and sample IDs use unsigned LEB128.
- Each layer holds the velocity byte (use the stored byte divided by 255),
  slot count, all slots, then **one strategy byte per layer**. The two
  diagnostic kits agree on Forward 0, PingPong 1, Random 2, RandomNoRepeat 3
  and Reverse 4. The strategy is separate from each slot's trailing zeros.
- Observed slot forms have five zero bytes before the pool ID, or
  `00 00 00 01 01 00` for Anemone's explicit loop mode Off. Both have two
  zeros after the ID. Do not generalize other trim/loop combinations.
- The observed type tags are `01 00` for a drum set and `01 01` for a
  multisample. An optional original mapping path and a name follow. Only
  pool references resolve to WAVs. The original mapping path is informational.
- Unknown tags, missing pool entries, empty slots, truncated data, extra
  bytes and unsupported options reject that mapping. A missing WAV can
  still be replaced in a draft. Only WAVs under User and Elektron are
  considered. Symlinks and traversal are refused.

The ignored `project_instruments::tests::backup_instruments` test uses
`DRS_TONVERK_PYTHON` and private backups. It checked 44 snapshots and five
copied databases. All 96 slot assignments, strategies and key centres in five
source documents matched, allowing one byte of quantization for velocity.
The five bundles reopened locally. The sixth mapping, New, has eight valid
file links and triggered eight export warnings (seven 44.1 kHz files and a
factory WAV whose data size does not divide into complete frames).
Build 26's local examples are in `local/tonverk-project-instruments-26/`.
The test session uses the two A03 snapshots from captures 27 and 28 in A01
and A02 respectively. Keep that session private as it embeds complete project
records and local paths. This backup evidence comes from OS 1.5.1.

## Browsing saved projects over USB — build 27

1. Save the project on Tonverk and enter USB Disk Mode.
2. Open **Kit Builder → TV → Project instruments → From Tonverk**. Use **Refresh
   disks** after reconnecting. Select the project, then click a drum kit or
   Multi Player instrument where its track row meets its pattern column.
   No Setup import or session source is required.
3. Choose **Prepare import**. The reader takes a verified temporary copy of
   the saved project, checks the selected WAVs and compares the project with
   the original preview. A changed project requires a fresh selection.
4. Open or replace the draft to keep its verified WAVs under the local app
   data folder in `tonverk-instruments/`. Cancel discards staged WAVs. Undo
   restores the previous draft. Save the session to reopen it later.

Build 30 labels columns with their original project slots, even when a
pattern was copied elsewhere in the Studio session. Names appear under the
slot when present. Only banks with populated columns appear. Gaps retain
their original numbers. A full bank has eight rows and 16 pattern slots.
The panel fits one to six columns per page. Use Previous, Next or the slot
range menu to move within a bank. Hover over a slot to see its kit number. The
reader pairs saved patterns and kits by slot, established for A01–A03 in
controlled saves and provisional elsewhere. **Other kits** keeps populated
kits accessible when there is no matching pattern.

The grid shows T1–T8 and skips empty kit shells. A dash means the reader
could not identify an instrument assignment. The track may still have a
sound. Single Player is shown only for an explicit selector. **Other
instruments** preserves access to mappings with no confirmed track.

The card is read only throughout. Each import copies at most 512 MiB and
deduplicates sample references within that instrument. Missing files block
only the affected mappings. The folder and records options still support
repairing a draft with a local sample root. The local macOS test bundle uses
`DRS_LOCAL_TONVERK_READER` at packaging time to select this Mac's interpreter.
Keep that setting out of redistributable builds.

The December 19 card test read three projects on the operator's reported
OS 1.5.2, including a current ProjectV19 save with signal flow 59. The test
opened nine mappings with 76 verified WAV copies and checked session
serialization without adding patterns or project sources. Two more mappings
in `Decoding_A00` referenced four and five missing WAVs respectively. The
backup run covered 21 mappings and 154 verified copies across five projects.
These checks cover file import and draft state. Firmware identification and
hardware playback were outside this test.

## 25 December 2026 · Trig conditions and fills

Two separate ProjectV19 hardware saves isolate the reported snare problem.
The first has 662 records and the second has 693. The test fixture retains
97 structural records from the second save, including both complete sequences.
It excludes sample paths, mapping bodies and device settings. This test
establishes the record layout for these saves. The firmware version was
not independently read.

| Trigs | Operator settings | Stored scope |
| --- | --- | --- |
| T1 S1 steps 1–3 | plain, FILL, inverted FILL | no modifier, then event modifiers 53 and 54 |
| T1 S1 steps 4–9 | PRE, NEI and 1ST, each followed by its inverse | event modifiers 55–60 |
| T1 S1 steps 10–14 | 1:2, 2:2, 2:4, 4:4, inverted 2:4 | event modifiers 61–65, last added in second save |
| T2 Single Player steps 1–2 | FILL, 2:4 | group modifiers 0 and 1 for events 34 and 35 |

The compact prefix `02 00 01` precedes a condition variant. Ratios use
variant 0 with numerator, denominator and inversion flag. Variants 1, 3 and
4 correspond to 1ST, NEI and PRE with an inversion flag. Variant 2 carries
a 32-bit Lsb0 field. Values 1 and 257 indicate FILL and inverted FILL.
The snare hits in the failing project use value 1, including the 56 notes
with an additional parameter lock. The source and the operator's readback
agree. These hits should stay visible while their sound follows FILL.

Studio resolves child conditions by event ID and pitched group conditions
by the stored group reference. It preserves original records and skips
ambiguous or malformed condition layouts. The scheduler uses the existing
per-child histories. See [Elektron §10.10.2](https://www.elektron.se/media/2026/11/Tonverk-User-Manual_ENG_OS1.5.0_261125.pdf#page=48)
for PRE, NEI and cycle semantics. The exact choice of neighbour between
Subtracks still needs an audible hardware check. The test covers four passes
of DRS playback after import, undo, redo and save/reopen.
