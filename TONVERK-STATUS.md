# Tonverk checkpoint — 2026-12-11

Branch: `codex/tonverk-kit-builder`, based on `eb1e264` (PR #15).
This is an implementation checkpoint, not a published release or a merge to master.

## Completed

- Tonverk Kit Builder imports `.eldrum` and portable DRS kit drafts; exports a
  new folder with the mapping, unchanged WAVs, draft and hash manifest.
- Eight subtracks, velocity layers, ordered sample variations and all five
  round-robin choices: Forward, Ping-pong, Reverse, Random, Random no repeat.
  Unknown mapping fields and imported strategies are preserved.
- Draggable stepped velocity bands, precise numeric centres, visible adjacent
  Add/Remove buttons, sample actions, concise status and contextual help.
- **Velocity tester** is visual only. The AMP **Velocity to Volume → Off** tip
  explains how to select layers without velocity also scaling volume. This is
  a manual Tonverk setting; DRS does not write it.
- Session save/reopen, crash recovery, Undo/Redo, missing-file repair, portable
  paths, WAV/region validation and asynchronous export of a captured draft.
- MIDI-only Tonverk connection by OS port names. Eight audio-track note outputs;
  bus/send/mix tracks are guarded. Clock defaults off. No invented identity,
  OS readback, dump family, pattern transfer or mixer support.

## Hardware evidence and limits

The user reported OS **1.5.1**, UI FW **34**, and authorized track **8** for the
session's diagnostic kit. This is historical authorization; recheck the current
track contents/device state before another hardware session.

Confirmed: channel-1 note/helper and DRS sequencer playback; all eight subtrack
pitches on channel 8; low/high layers; Forward cycling through three variations;
DRS export loaded on Tonverk; Tonverk-exported kit imported/re-exported by DRS.
All 48 WAVs stayed byte-identical. Tonverk's returned native centres were retained
exactly; they differ slightly from the original authored values.

Follow-up: the user reconfirmed Tonverk idle in normal mode and designated track
8. The DRS re-export loaded successfully; the user confirmed all eight low/high
pairs through checkpoint 0.6.1.16's sequencer after correcting the diagnostic
generator's zero-based channel field. The initial silent attempt went to channel
9 and is excluded from acceptance.

The focused kit acceptance follow-up is complete, with these measured limits:

- All five modes were heard: Forward ascending, Ping-pong 1–2–3–2 without
  repeated endpoints, Reverse descending, Random with repeats, Random no repeat
  without consecutive repeats in its 24-note passage.
- Spoken layer labels resolved conflicting tone-only reports. Authored centres
  32/127 and 112/127 selected low at 71, high at 72. Their native-exported centres
  gave the same result. Authored 32/127 and 96/127 selected low at 63, high at 64.
  Thus the tested authored mathematical midpoints selected the upper layer.
  This does not establish a universal internal tie rule after native quantization.
- Forward continued across a pause, reselecting the same kit, and switching to
  the other diagnostic kit and back. Spoken sequences established the last two:
  1–2–3–1, then 2–3–1–2, then 3–1–2–3. Do not assume a kit load resets its position.
- A native export retained all five strategy tokens and all four WAVs unchanged.
  Its mapping is a regression fixture; exact returned velocity values survive
  codec round trips.

These are finite observations on the session's OS 1.5.1 hardware, not exhaustive
randomness or reset guarantees. Other MIDI channels/input, clock/transport,
power-cycle resets and a general exact internal tie law remain separate coverage.

Not implemented: saved Tonverk project/pattern import, live pattern fetch/write,
256-step editing, parent-scoped Subtracks lanes and kit association, audio preview,
audio conversion, or live kit assignment. Current DRS sequencing is limited to
128 steps and triggers a loaded Subtracks kit via its parent MIDI channel.

## Builds and local state

Latest packaged checkpoint: **0.6.1.16**, including the tester rename and AMP tip:
`dist/tonverk-checkpoint/Digi-Roll Studio.app` and its sibling DMG.
The `/Applications` installation was not replaced and no release was published.
Checkpoint 0.6.1.16 is now open on the preserved `05-ui-working.json`, with the
24.5 first-layer centre visible, playback stopped and zero sounding notes.
The saved working file's SHA-256 is unchanged from the start of the follow-up.

Local-only acceptance material: `local/tonverk-hardware-20261211/`.

Follow-up preparation is under `followup/`: a five-mode/boundary diagnostic kit,
isolated note passages, copy receipt and acceptance results. Both the existing
re-export and new kit were copied into new SD folders (58 files, every hash
verified), then the volume was safely ejected. The saved Tonverk working copy is
unchanged. The observed app session was separately preserved as
`06-resume-current-app.json`. Spoken diagnostics and their verified SD copy
receipt are under `spoken/`; source speech is under `speech-source/`.

- `04-hardware-roundtrip.json`: saved hardware round-trip baseline.
- `05-ui-working.json`: copy preserving the user's subsequent UI edit before
  the 0.6.1.15 restart; restored at the end of this follow-up without rewriting it.
  Preserve any later unsaved edits before another build/session switch.
- `hardware-export/`: captured Tonverk mapping plus WAVs and capture receipt.
- `DRS-Reexport-Hardware/`: DRS re-export whose hardware reload now passed.
- `followup/native-modes-export/`: native five-mode mapping plus four unchanged
  WAVs, with a separate capture receipt.
- `followup/acceptance-results.json`: detailed observed results and limits.
- `followup/23-app-at-finish.json`: separately saved visible app state before
  final restoration. A test-session recovery prompt briefly appeared on app
  reopening; its files and prompt were absent by the time a copy was attempted.
  Its cause/content is unverified; no recovery snapshot was archived.
- Last observed hardware state: normal mode, stopped, spoken diagnostic kit on
  track 8. The user disabled Velocity to Volume during the boundary checks;
  its state after subsequent instrument loads was not separately read back.
- Original diagnostic bundles, MIDI test sessions and hash comparison receipts
  are also in that folder. Generated audio, sessions, ports and receipts are
  excluded from Git; the synthetic and hardware-authored mapping fixtures are
  included under `crates/protocol/tests/fixtures/`.

## Validation

Review preparation, 2026-12-11:

- `cargo test --workspace --offline -q`: **2,346 passed, 0 failed** with
  macOS CoreMIDI access. The sandbox-only attempt failed the existing port
  enumeration test; no notes or transport were sent by either test run.
- `cargo clippy --workspace --all-targets --offline -- -D warnings`: passed.
- `rustfmt --edition 2021 --config skip_children=true --check` on all 12
  added Rust files: passed; `git diff --check`: passed. A broader check also
  reports pre-existing formatting differences in shared modules; those were
  left intact.
- The running app was not restarted, opened on another session, or rebuilt
  in place. All initially pending files were backed up with hashes under
  `local/tonverk-review-20261211/initial-worktree/` before review preparation.
- The multisample proposal and its plan cross-references remain separate
  local follow-up work, outside the kit-builder/acceptance PR.

Follow-up validation: all **7 Tonverk protocol tests passed**, including the new
native five-mode fixture. Clippy passed for protocol/app all targets with warnings
denied; the diagnostic helpers built and completed their note passages. Formatting
and `git diff --check` passed. Production app code was not changed in this follow-up;
the new examples, fixture/test and evidence updates remain local changes for review.

Previous packaged-checkpoint validation:

- `cargo test --workspace --offline`: **2,345 passed, 0 failed**. The existing
  CoreMIDI enumeration test requires access to macOS MIDI services outside the
  sandbox; the final full run had that access. No notes or transport were sent.
- `cargo clippy --workspace --all-targets --offline -- -D warnings`: passed.
- `rustfmt --check` on the new Tonverk modules, examples and tests: passed.
- macOS Apple Silicon package 0.6.1.16 and app/DMG signature verification: passed.
- Native interaction evidence is recorded in the kit validation document;
  the final wording changes were packaged without replacing the active app.

Hardware tests are manual and separate from these results. The full-suite check
also exposed an existing order-dependent generator test; that test now pins its
PartIds using the existing helper, without changing production generation.

## Recommended next session

1. Preserve any unsaved edits in the active app before any session/build switch.
   The review pass leaves the active app untouched.
2. Review this branch in a draft PR and run the four-platform branch build
   rehearsal before merge/release. The review URL and remote results belong
   in the PR; no release or merge is part of this checkpoint.
3. Then start the saved-project import milestone: inspect a copied Tonverk
   project read-only, identify pattern/machine/subtrack associations, and plan
   the 256-step and parent-scoped lane model before implementing editors. Live
   pattern access remains a separate research gate.

Suggested opening prompt:

> Continue Tonverk from TONVERK-STATUS.md on codex/tonverk-kit-builder. Preserve
> the current app edits and prepare the branch for review using the recorded
> focused hardware acceptance. Do not infer a general tie/reset law from the
> measured cases. Recheck track/device state before any further hardware work.

Details: [kit evidence](TONVERK-KIT-VALIDATION.md),
[MIDI connection evidence](TONVERK-CONNECTION-VALIDATION.md),
[broader roadmap](TONVERK-INTEGRATION-PLAN.md).
