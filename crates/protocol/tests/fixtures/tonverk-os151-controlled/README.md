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
