# Tonverk MIDI connection — 2026-12-11

Current checkpoint and handoff: [TONVERK-STATUS.md](TONVERK-STATUS.md).

The user confirmed Tonverk was idle on **OS 1.5.1**. Their system-information
photo also showed **UI FW 34**. This is user-supplied firmware evidence, not an
OS version returned over MIDI; UI firmware must not be used as an OS build ID.
No device serial number is needed for these fixtures or the application model.

## Observed on the connected hardware

- macOS exposed matching `Elektron Tonverk` input and output ports. The DRS
  port layer successfully opened both.
- Legacy Elektron API `0x01` identity request: no reply after the existing
  three-attempt handshake. No pattern/kit dump requests were sent.
- One standard universal MIDI identity inquiry (`F0 7E 7F 06 01 F7`): no
  response frame within two seconds. Neither result proves that Tonverk has
  no other device-information protocol.
- The new connection helper constructed and saved a standalone DRS session
  with the actual input/output bindings, 16 physical tracks, eight note-output
  tracks, clock disabled and pattern transfer disabled. Identity/build/version
  fields remain unset.
- Sent a short note: channel 1, MIDI pitch 60, velocity 64, with note-off 150 ms
  later. Repeated the same test at the user's request after they put on
  headphones. The MIDI backend accepted note-on and note-off, and the user
  **confirmed hearing the repeated note**. This verifies audible output through
  the DRS connection helper on channel 1; the remaining channels are not yet
  hardware-validated.
  No clock, transport, CC/NRPN, sample assignment or pattern writes were sent.
- Launched the packaged test app and observed `TV · Tonverk` in Setup, both
  input/output selectors set to `Elektron Tonverk`, and **Takes our clock**
  off. Its status read “Connected Tonverk MIDI ports — identity and OS were
  not read”; unsupported patch-name and pattern fetch actions were unavailable.
- Opened `local/tonverk-hardware-20261211/01-sequencer-track1.json` in the
  packaged app, with only Tonverk bound and Auto-connect off. Confirmed clock
  off, clicked PLAY, observed the running position, then clicked STOP and
  observed stopped transport with zero sounding notes. The test pattern has
  four channel-1 notes at 90 BPM. The user subsequently confirmed hearing
  notes from this app-sequencer test. The exact note count/timing and Tonverk's
  own transport remaining stopped were not separately confirmed.
  The preceding desk was saved to
  `/tmp/DRS-before-Tonverk-playback-20261211.json` before opening the test.

## Application behavior

**Auto-connect** recognises Tonverk by its OS port name and opens the matching
pair without attempting the unsupported legacy identity handshake. The UI
explicitly calls it a MIDI-only connection. The same model appears in
**Setup → Add a box** for manual routing. Existing port assignments cannot be
stolen by an asynchronous Tonverk connection result.

The first eight tracks route notes to channels 1–8 by default; the channel
picker remains editable and must match Tonverk's actual receive settings.
**Clock is off for a newly added Tonverk.** This preserves the existing studio
clock arrangement and avoids starting Tonverk's internal sequencer when DRS
plays notes. A user's explicit clock choice survives a later bind/reconnect.

Tracks 9–12 are labelled buses, 13–15 sends, and 16 mix. Their physical indices
remain present, but note sequencing, thru and recording are unavailable on
those tracks in this milestone. MIDI-file import and generator destination
pickers also restrict notes to the eight supported audio tracks.

The current DRS editor limit remains **128 steps**. Tonverk's own 256-step
sequencer and nested subtracks need the separate shared-model work in the
integration plan. This connection does not import a hardware pattern, learn
the assigned machine/channel, or turn Drum Steps into a subtrack editor. A
loaded Subtracks kit can be triggered on its parent channel with pitches
`60, 62, 64, 65, 67, 69, 71, 72`.

Pattern fetch/write, working-mixer reads, device preset loading and parameter
audition remain unavailable for Tonverk. No guessed product ID, dump family,
gen-2 codec or firmware allowlist entry was added.

## Connection checks

`cargo run -p digi_roll_studio --example tonverk_connect` opens the pair and
prints the connection state, without sending MIDI. The example deliberately
requires exactly one Tonverk pair.

- `--session NEW_PATH` saves an isolated DRS connection session (refuses an
  existing file).
- `--identity` sends one standard identity inquiry and prints any raw replies.
- `--note CHANNEL PITCH` sends one short velocity-64 note plus note-off. Use
  only with the device stopped and not recording; this is an audible check,
  not a pattern-store operation.

The recorded connection session from this run is
`/tmp/drs-tonverk-connection-20261211.json`; it has no musical edits.

Automated coverage includes port-only binding without invented identity,
session reopening, duplicate/claimed-port refusal, clock defaults, scheduler
note/transport boundaries, and exclusion of buses/sends/mix from thru and
recording. The user subsequently confirmed all eight subtrack triggers and
both velocity layers on channel 8, plus Forward round-robin cycling on the
first subtrack; see `TONVERK-KIT-VALIDATION.md`. Hardware input, the remaining
receive channels and clock/transport behavior still require their own observed
acceptance.

Initial connection validation: **2,341 workspace tests passed**, Clippy across all
targets passed with warnings denied, and the macOS Apple Silicon app/DMG
build and ad-hoc signature verification passed. That connection pass used `dist/tonverk-test/Digi-Roll Studio.app`
(bundle version `0.6.1.12`). See the status document for the newer UI build;
the installed application was not replaced.

Setup reference: [Tonverk MIDI configuration, OS 1.5 manual transcription](https://www.knobwerk.com/en/tonverk/manual/120_17.2_172-midi-config.md).
Enable **RECEIVE NOTES** and the connected USB input under PORT CONFIG; use
each track's dedicated channel rather than AUTO for fixed-track routing.
