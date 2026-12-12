# Native controlled Tonverk ProjectV19 captures

Captured 2026-12-11 from user-reported OS 1.5.1. The user saved each checkpoint
on hardware, confirmed USB Disk Mode, and reported pattern A01 with external
Octatrack clock at 170 BPM. The user subsequently read track 8's SPEED setting
and confirmed **1 (1×)**. Other speed settings were not tested.

Each JSON file is an unchanged subset of its extracted native records. Included:
root schema tag; pattern 0 tag and metadata; compact pattern track 7; all sequence
7 records. Excluded: other tracks/sequences, kits, sample mappings, user asset
paths, audio, and UI settings. These are decoder fixtures, not loadable projects.
`provenance.json` hashes the complete extracted record file and curated fixture.
All original project files were copied and SHA-256 verified against a second
source read. The reader opened a disposable copy, never the card or archive.

| Checkpoint | User action | Track 8 events / ticks | Length ticks |
| --- | --- | --- | --- |
| 00 | Fresh saved baseline; no track 8 notes | 0 / 0 | 3,840 |
| 01 | Subtrack 1, step 1 | 1 / 1 | 3,840 |
| 02 | Add subtrack 2, step 2 | 2 / 2 | 3,840 |
| 03 | Extend track 8 to 256; user confirmed Page Autocopy | 16 / 16 | 30,720 |
| 04 | Add subtracks 3/4/5/6 at steps 128/129/255/256 | 20 / 19 | 30,720 |

The final four new notes have (pitch, raw tick) pairs (64, 15240), (65, 15360),
(67, 30480), (69, 30600). First notes have (60, 0), (62, 120). Thus this capture
establishes 120 ticks per step and six explicit child pitches on one parent
sequence, including simultaneous different children at step 129. The pattern's
stored length remains 3,840 while sequence 7 extends independently to 30,720.
The original notes survive unchanged; Page Autocopy adds seven copies of each,
spaced 3,840 ticks apart. No source event/tick bytes were authored by the tests.

Limits: other machine types, subtracks 7/8, effective pitch overrides, velocity
conversion, note duration, speed changes, mapping replacement, and multi-pattern
kit associations are not established here. Synthetic fractional-tick and corrupt
record tests remain separate in the test module. No app 256-step editing or
hardware-equivalent playback is implied by decoder acceptance.

## Pattern copy and instrument change (05–06)

05 copies A01 to A02; 06 changes only A02 track 8's instrument to the mapping
whose native name is `DRS Modes and Boundaries`. These fixtures include both
pattern tags/metadata and track-8 records, sequences 7 and 23 in full, kit 0/1
tags, and node 804's tag plus machine selector 0 and mapping selector 168. Each
contains 185 unchanged records. Mapping/sample bodies and paths remain excluded.

A01 retains kit 0 / sequence 7 / mapping 4. A02 has kit 1 / sequence 23, initially
mapping 4, then mapping 0. Selector 0 remains f32 2.0 in both kits. Each parent
sequence contains twenty events on nineteen ticks, with identical event/tick
bytes after removing the sequence prefix. The only changed retained record from
05 to 06 is kit 1 node 804 parameter 168 (f32 4.0 to 0.0). Complete source records
also add mapping 0 and four sample references; zero is a valid instrument id.

The full 05 source has 2,998 records; 06 has 3,003. See `provenance.json` for
hashes. Tests verify these two observed pattern bindings, not a universal slot
allocation rule. The earlier limits on duration, velocity and pitch overrides
remain. The A01/A02 mapping/copy portion of the capture gate is now established.

## Per-note velocity and duration (07–08)

The user confirmed the unchanged 06 state, set only A02 track 8/subtrack 1/step 1
VEL to 64 and saved 07. Then the user changed only that note's LEN to 10 and
saved 08; the user subsequently confirmed the default as **1/4 note**, matching
480 stored ticks. Both snapshots contain 3,003 records and use the same 185-record fixture
selection as 06. These captures were verified and ejected like the others.

07 changes that note from absent velocity to raw 129. 08 inserts a duration
override in the same event: `020200013c0181010000` becomes
`020201b009013c0181010000`. The optional unsigned varint `b0 09` represents 1,200
ticks, agreeing with LEN 10 at the confirmed 1× speed. The stored sequence default
duration remains 480 ticks; the default velocity remains raw 201. Fixtures omit
the two UI selection changes in 07. In 08 the full snapshot has only that one
event change. All other fixture records and notes remain byte-identical.

Tests retain raw velocity rather than extrapolating a conversion from one point,
keep explicit duration separate from defaults, and reject malformed duration
options/varints without losing raw records. Infinite/special duration values and
pitch/modifier precedence remain unverified. `provenance.json` records hashes.

## Independent velocities at step 129 (09–10)

The user confirmed unchanged 08/A02 in normal mode, stopped/not recording, then
set track 8/subtrack 4/step 129 VEL to 127 (09), followed by subtrack 1 on the same
step to VEL 1 (10). Each full snapshot has 3,004 records. The fixture selection
extends 08's with all sequence 23 records, retaining the newly added empty tick;
each fixture has 186 unchanged native records with hashes in `provenance.json`.

09 changes only event 17's velocity to raw 255 and adds tick 480 = `0200` (empty
event list). 10 changes only event 8's velocity to raw 2. Both notes keep their
shared tick 15,360/group 128, and that tick retains references `[8, 17]`. Step 1's
raw 129 velocity and 1,200-tick duration remain unchanged. Sequence 23 has twenty
events and twenty tick records, including the empty tick. No cause is assigned
to that incidental empty record and no phantom note is synthesized from it.

Tests verify independent child overrides and exact preservation of all other
retained bytes. Observed UI/raw velocities 1→2, 64→129, 127→255 disprove a simple
double-plus-one rule; no general velocity converter is derived from these points.

## A03 copy and Single Player (11–12)

The user copied A02 to A03 in 11, then selected Single Player on A03 track 8 in
12. Both full extractions contain 4,241 records. Each fixture has 284 unchanged
records: root; pattern 0/1/2 tags, metadata and track-8 records; complete sequences
7/23/39; kit 0/1/2 tags and node 804 selector fields; kit 2 nodes 808/810/814 tags
and the three parameters that changed during the machine switch. Paths/audio
remain excluded. Provenance hashes cover source and fixture data.

A03's twenty events match A02; its nineteen populated ticks match too. The empty
tick at 480 was omitted by the native pattern copy. 12 changes only five retained
records: kit 2 node 804 parameter 0 (f32 2→0), node 808 parameter 2, node 810
parameter 9, node 814 parameter 2, and the compact pattern 2 track-8 flag at byte
61 (1→0). Only source selector 0 is identified as Single Player by this controlled
change. The other field meanings remain unresolved. All sequences remain exact.

Parameter 168 stays raw zero after the switch but is no longer interpreted as a
Subtracks mapping. Tests retain this stale field, recognize only explicit known
machine selectors, and leave missing/unobserved/non-finite selectors unresolved.

## Direct C5→C6 pitch edit (13)

The user held A03 track 8 step 1 and changed TRIG NOTE from C5 to C6, saving 13.
The complete capture has 4,241 records and 213 events. The fixture uses the same
284-key selection as 12, preserving exact values and recording hashes in the
provenance manifest. Only sequence 39/event 0 changes among retained records:
`020201b009013c0181010000` → `020201b00901480181010000` (explicit pitch 60→72).
Duration 1,200, raw velocity 129, group 0 and schedule 0 remain unchanged, as do
the stored default note 60, other notes and every modifier record. The complete
snapshot also changes the UI parameter page from Source to Trig (omitted here).
This is direct pitch-field evidence; it does not establish modifier precedence.
