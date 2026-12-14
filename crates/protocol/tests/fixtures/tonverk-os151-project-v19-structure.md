# Native ProjectV19 structural fixture

Extracted from the user's saved `DRS Import Snapshot` on 2026-12-11, following
their stopped/not-recording and USB Disk Mode confirmations. Firmware is the
user-reported OS 1.5.1; no version was queried over MIDI.

The adjacent JSON contains 455 unchanged key/value pairs selected from the
1,723-record capture: root version, pattern 0, all 16 sequences including their
events/ticks/modifiers, active pattern id, kit 0 tag, and three track-8 SRC
records. User sample paths, mapping documents, WAVs and other preset settings
are deliberately absent. This is a partial structural fixture, not a complete
project or database that can be loaded on hardware.

Capture SST SHA-256:
`7a80f0f8e636f590f96bd97cf709bb40614259152684fe18ce37d7ba7b105f00`.
Complete original hashes and local-only assets are recorded under
`local/tonverk-project-import-20261211/` (excluded from Git).

Independent observations: one stored pattern, 16 sequences, 51 events, 32 tick
records, sequence 1 length 15,360 with an event at tick 15,360, and default
velocity byte 201. Compact record interpretations remain hypotheses bounded
by the captured shapes; tests do not establish hardware playback semantics.

The 256-step and malformed-record tests are synthetic and explicitly labelled
as such in `tests/all/tonverk_project.rs`.
