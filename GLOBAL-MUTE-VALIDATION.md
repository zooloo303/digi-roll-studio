# Working mixer global mutes — 2026-12-11

PR #13 adds measured DN2/Syntakt protocol helpers and captures. It was merged
separately as `e2eef09da8611efc756cd0ba0ac2d232af07b939`; its tree matches the
locally tested master merge (`c01a4ca57efe87fd01fd184f77f1924d466427a4`).

This app integration includes the completed A4 mixer at `53226e7`, whose live
acceptance is recorded in [A4-MIXER-VALIDATION.md](A4-MIXER-VALIDATION.md).
The A4 and #13 additions to the protocol test file are both preserved.

## Behavior

- DN2 and Syntakt cards show a separate green G for global mute; M remains
  pattern mute. A4 shows a single green G, retaining its sequencer-track mute semantics.
- DN2/Syntakt read project settings via `fetch_dump(0x64, index 0)`, including
  before/after mute-mask comparison. Clock-tempo drift is ignored. A4 uses its
  own `0x6c` reader and never receives the gen-2 settings request.
- Unknown/missing settings leave G unavailable and show a warning; existing
  level/pan/pattern reads remain visible. No automatic refresh or hardware-event
  following has been introduced.
- DN2 and Syntakt audio-track global edits use CC94=127/0. UI values stay 1/0;
  DN2 pattern and A4 track mute keep their previously verified CC values of 1/0.
  The CC numbers come from the new PR #13 mapping helpers.
- Global edits require a complete, fresh snapshot and unique dedicated receive
  channel. Stale, unknown, cancelled and reserved/shared-channel operations send
  nothing. Readback checks all displayed tracks and the complete kit/pattern
  payloads; ignored/misrouted writes, unrelated changes and disconnects are
  reported without retry. Project-settings clock bytes are not compared.
- Syntakt level/pan/pattern controls remain read-only. Its FX global state is
  displayed read-only because the supplied global sweep does not verify writing
  that track. Saved receive-channel assignments remain keyed by device and ports.

## Verification

Toolchain: rustc/cargo 1.97.1 on macOS.

- Exact master + PR #13: `cargo test --workspace --locked --offline`, 2,303 passed.
- Combined A4 + #13 + app integration: same command, **2,321 passed**, zero
  failures or ignored tests, with CoreMIDI service access for port enumeration.
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`: passed.
- `git diff --check`: passed.
- Added global-mute regression cases exercise low/high track bits, mute/unmute,
  independent pattern mute, raw kit/pattern preservation, settings-version/length
  failures, read failures, mute drift versus tempo drift, stale state, reserved
  and duplicate channels, invalid booleans, cancellation, ignored/wrong-track
  sends, unrelated changes and disconnects. Headless UI gestures verify G is
  separate, disabled when unavailable, fits a 360-pixel panel and cannot enable
  Syntakt's other controls. Existing A4 tests reject any gen-2 settings request.

A read-only check of the connected DN2 (OS **1.12**, build **0062**) succeeded
using PR #13's command-line reader: A01, all 16 global mutes off, pattern T1
muted. Its project-settings payload is accepted by the guarded reader. No CC,
store, save or physical toggle was sent for this check.

The user subsequently tested the DN2 controls and reported they work as expected,
including the green G / purple-mauve M distinction matching the hardware. The
exact gesture sequence and final mute state were not recorded, so this is user
acceptance rather than an independently logged restore verification. Syntakt
still has no local live acceptance.

At the user's request, A4's across-pattern control now uses the same green G;
it has no pattern-mute M button. The underlying A4 MIDI, readback and manual-note
semantics are unchanged. Existing gesture and narrow-panel checks cover the G
label, green active state and continued TrackMute dispatch.

## Test package

Canonical macOS packaging produced **0.6.1.11**, including executable comparison,
ad-hoc signature verification and verification inside the mounted DMG:

`dist/global-mute-0.6.1.11/Digi-Roll-Studio-0.6.1.11-macOS-AppleSilicon.dmg`

The 0.6.1.11 package has not been installed by this session. Logs and the
read-only DN2 capture are retained locally under `local/global-mute-validation/`.
