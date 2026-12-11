# A4 Mix panel validation — 2026-12-11

Status: level, pan and track mute validated on hardware. Build **0.6.1.9** is
installed and running. Branch: `codex/a4-working-mixer`.

## Implementation and protocol evidence

PR #14 (`53fcf65`, merged as `fcc686f`) supplies the compact cards, release-only
sliders, fresh-read/stale-state checks, cancellation and readback safeguards.
The existing track number/name, header pan, highlighted M and level layout is
preserved. Centre pan displays `-`; offsets use `L10` / `R10` notation.

- A4 working pattern request is `0x6a`, working kit `0x68`, and working project
  settings `0x6c`. Reads bracket the kit/pattern and six-bit mute mask to reject
  changes during capture. Four embedded sounds use the existing A4 kit parser.
- Supported kits are 2,410 bytes, version 11; sound containers are 350 bytes,
  version 6. Synth level bytes are +20/+22/+24/+26, the coarse byte of each
  two-byte word. Dedicated track-channel CC95 controls level.
- Pan is sound-relative +124, 0–127, centre 64; dedicated track-channel CC10
  controls it. The independent
  [A4 sound layout](https://github.com/kimasendorf/elektron-analog-four-sound-sysex/blob/master/elektron-analog-four-sound-sysex.md)
  gives packed address 150 with an eight-byte header, corresponding to decoded
  +124. Controlled hardware captures independently verify this offset.
- Track mutes are in the 366-byte, version-6 working project settings payload,
  at decoded +13: bits 0–5 for synth 1–4, FX and CV. The location was found via
  [elektron-ctl A4Settings.m](https://github.com/ggozad/elektron-ctl/blob/3b866e47557b821d65978c0fbf20666116112cc0/MachineDrumFramework/A4Settings.m)
  and independently verified with a physical FUNC+T1 toggle and CC94 values
  1 (mute) / 0 (unmute). The UI exposes only the four synth-track controls.
- The [OS 1.56 manual](https://www.elektron.se/media/2026/10/Analog-Four-MKII-User-Manual_ENG_OS1.56_260930.pdf),
  section 9.15, describes track mutes that carry across patterns and affect
  sequencer trigs while manually played notes remain available. The UI labels
  this behavior explicitly; A4 uses a distinct `TrackMute` field rather than
  DN2's pattern-mute field.
- Settings bytes +4/+5 are tempo and varied during external-clock captures.
  Snapshot comparison therefore uses the mute mask, not all settings bytes.
  Kit and pattern comparison remains byte-for-byte. Every mute verification
  checks all six mute bits, including the unexposed FX/CV bits.
- Edits require a fresh matching snapshot and verified readback. Only the
  expected kit byte or mute bit may change. No kit, pattern or project-settings
  store/save operation is used. Unknown layouts leave affected controls disabled.
- Mixer receive channels are separate from sequencer routing, keyed by device
  kind and both ports. Legacy route records remain DN2 records. A4 requires
  confirmed receive settings; Auto, FX, Performance, CV and duplicate track
  channels are blocked. An output shared by another session device is blocked.

## Hardware routing and baseline

Dedicated USB port: `Elektron Analog Four`, input `1243522664`, output
`14636851`. Device identity: Analog Four, OS 1.56, build 0204, family 6.

The user confirmed synth receive channels 12–15, FX 9, Performance 10, Auto 11,
CV OFF, RECEIVE CC/NRPN enabled and USB input included. All test writes used
channel 12 through dedicated A4 USB, never the shared Auto Channel 11.

| Track | Sound | Level | Pan | Mute |
| --- | --- | ---: | --- | --- |
| 1 | MR NASTY SYN | 49 | centre | unmuted |
| 2 | SOUND 2 | 50 | centre | unmuted |
| 3 | SOUND 3 | 52 | centre | unmuted |
| 4 | SOUND 4 | 47 | centre | unmuted |

Pattern A01; kit index 0. Initial level/pan captures are under
`local/hardware-checks/a4-mixer-2026-12-11/`; mute captures are under
`local/hardware-checks/a4-mute-2026-12-11/`.

## Hardware acceptance

- T1 level 49 → 50 changed only kit +20 and was restored. At the user's request,
  the clearer 49 → 127 change was then performed and physically confirmed.
  Restoring 49 returned full kit and pattern bytes to the fresh baseline.
- T1 pan centre → fully left (64 → 0) changed only kit +156 (sound +124).
  The user confirmed it; restoring centre restored the full kit/pattern bytes.
- The user confirmed T1 unmuted for a baseline, then physically muted T1 with
  FUNC+T1. Settings +13 changed 0 → 1; kit, pattern and global settings remained
  identical. The only other changing project-settings byte was clock tempo +5.
- CC94=0 on channel 12 restored the physical mute to unmuted with readback.
  The actual guarded mixer edit path then sent CC94=1 and CC94=0, with masks
  0 → 1 → 0. Only T1's mute bit changed; kit and pattern stayed identical.
- In installed build 0.6.1.9, clicking T1 M produced a verified readback and
  highlighted the button. Clicking again produced verified unmute and removed
  the highlight. A final independent read-only capture confirmed mask 0 and
  exact kit, pattern and global-settings equality with the unmuted baseline.
  Evidence: `installed-app-restored/verification.json` in the mute directory.
- No kit or pattern was saved, reloaded or overwritten. Final T1 level is 49,
  pan is centre and mute is off. Other track values were unchanged.

The physical acceptance covered T1 on OS 1.56 build 0204. Tests cover all four
synth channels; T2–T4 and other firmware/hardware versions were not separately
exercised physically. FX/CV mixer controls remain unsupported.

Seven measured kit/settings payloads were added as protocol fixtures, including
physical and MIDI mute captures and restored state. Raw captures and outbound
CC logs remain under the local hardware-check directories.

## Local checks

- `cargo test -q --workspace`: **2,314 tests passed** with CoreMIDI access.
- `cargo clippy --workspace --all-targets -- -D warnings`: passed.
- `git diff --check`: passed.
- Tests cover supported and unknown layouts, embedded names, all four synth
  channels, level/pan/mute round trips, stale state and hidden changes, kit-slot
  changes, drifting mutes versus clock tempo, cancellation, routing conflicts,
  legacy-route isolation, ignored sends, wrong tracks, unrelated mute bits and
  disconnects. Existing DN2 controls and release-only sliders remain covered.
- The A4 narrow-panel and gesture tests cover labels, mute dispatch and slider
  release behavior. Hardware examples exercise the same guarded edit path.

## Build, installation and backups

Canonical macOS packaging passed, including executable comparison, ad-hoc
signature verification and verification inside the mounted DMG.

Installed and launched `/Applications/Digi-Roll Studio.app`, bundle **0.6.1.9**.
Its executable matches the packaged executable byte-for-byte. The previous
**0.6.1.8** bundle is retained with its executable hash verified at:

`local/a4-mute-release/installed-backup-0.6.1.8/Digi-Roll Studio.app`

The earlier **0.6.1.7** backup remains at:

`local/a4-mixer-release/installed-backup-0.6.1.7/Digi-Roll Studio.app`

Current package, test/Clippy/package logs and install verification are in
`local/a4-mute-release/`. Build 0.6.1.8 was the initial level/pan-only install;
0.6.1.9 adds verified mute reads and controls.

The original mixer route file is retained at
`local/a4-mixer-release/mixer-midi-routes-before.json`. Confirmed A4 channels
were added without changing DN2's existing route or sequencer channels.
The launched app shows four compact named cards, levels 49/50/52/47, centred
pans displayed as `-`, enabled M buttons and the across-pattern mute label.
Both devices use their dedicated USB ports. Transport remains stopped.

Pre-existing PLAN.md, Tonverk plan and generated-image changes are preserved.
The user approved committing and pushing these changes after validation.
Opening a PR remains deferred.
