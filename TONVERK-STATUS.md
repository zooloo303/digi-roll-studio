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

Still unverified: hardware reload of the DRS re-export, exact velocity boundaries
and ties, round-robin reset behavior, and audible Ping-pong/Reverse/Random/Random
no repeat behavior. Software round trips cover all five modes; that is not an
audible hardware acceptance result. Other MIDI channels/input and explicit
clock/transport modes need separate coverage.

Not implemented: saved Tonverk project/pattern import, live pattern fetch/write,
256-step editing, parent-scoped Subtracks lanes and kit association, audio preview,
audio conversion, or live kit assignment. Current DRS sequencing is limited to
128 steps and triggers a loaded Subtracks kit via its parent MIDI channel.

## Builds and local state

Latest packaged checkpoint: **0.6.1.16**, including the tester rename and AMP tip:
`dist/tonverk-checkpoint/Digi-Roll Studio.app` and its sibling DMG.
The `/Applications` installation was not replaced and no release was published.
The user was last working in build 0.6.1.15 (`dist/tonverk-drag/`); this checkpoint
build has not been launched over their active edits.

Local-only acceptance material: `local/tonverk-hardware-20261211/`.

- `04-hardware-roundtrip.json`: saved hardware round-trip baseline.
- `05-ui-working.json`: copy preserving the user's subsequent UI edit before
  the 0.6.1.15 restart. Further changes may still exist in the open app; preserve
  them before switching builds or sessions. Do not assume the file is current.
- `hardware-export/`: captured Tonverk mapping plus WAVs and capture receipt.
- `DRS-Reexport-Hardware/`: DRS re-export awaiting hardware reload acceptance.
- Original diagnostic bundles, MIDI test sessions and hash comparison receipts
  are also in that folder. Generated audio, sessions, ports and receipts are
  excluded from Git; the synthetic and hardware-authored mapping fixtures are
  included under `crates/protocol/tests/fixtures/`.

## Validation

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

1. Preserve any unsaved edits in the active app, then use checkpoint build
   0.6.1.16. Read this file and the two validation documents below first.
2. Finish this milestone's focused hardware acceptance: reload the DRS re-export,
   then check all five round-robin modes, velocity boundaries/ties and reset
   behavior with distinguishable diagnostic samples. Agree on current target
   track and device state before loading or playing. Record heard behavior and
   capture native exports; do not infer hardware behavior from software tests.
3. Review this branch in a draft PR and run CI before merge/release. A PR has not
   been created as part of this checkpoint.
4. Then start the saved-project import milestone: inspect a copied Tonverk
   project read-only, identify pattern/machine/subtrack associations, and plan
   the 256-step and parent-scoped lane model before implementing editors. Live
   pattern access remains a separate research gate.

Suggested opening prompt:

> Continue Tonverk from TONVERK-STATUS.md on codex/tonverk-kit-builder. Preserve
> the current app edits, finish the outstanding kit hardware acceptance, then
> prepare the branch for review. Do not assume that track 8 is still disposable
> or that Tonverk is still idle/in USB disk mode.

Details: [kit evidence](TONVERK-KIT-VALIDATION.md),
[MIDI connection evidence](TONVERK-CONNECTION-VALIDATION.md),
[broader roadmap](TONVERK-INTEGRATION-PLAN.md).
