# Tonverk integration for DRS

Original implementation plan — 2026-12-09, updated 2026-12-17. The research
below began from DRS commit `53fcf65` and Elektron's OS 1.5 documentation.
Current implementation and hardware evidence supersede the original planning
status: see [TONVERK-STATUS.md](TONVERK-STATUS.md).

Completed on `codex/tonverk-kit-builder`: offline layered drum-kit import/export,
all five round-robin choices, draggable velocity bands, session persistence and
Undo/Redo, plus MIDI-only Tonverk connection and verified note playback.
DRS export → Tonverk load/export → DRS import/re-export passed for the diagnostic
kit on OS 1.5.1. The project-import branch subsequently added saved-project
import, 256-step editing, parent-scoped Drum Steps and addressed MIDI playback
and recording. [P3 live validation](TONVERK-STATUS.md#p3-live-validation--december-14)
records the hardware checks and acceptance of Steps 19 and 20.
The [P5 handoff](TONVERK-STATUS.md#p5-handoff--native-saved-project-export)
covers hardware reloads of three single-trig edits and a three-trig batch.
The [offline P5 writer](tools/TONVERK-PROJECT-EXPORT.md#studio-pattern-edits)
now handles note insertion, deletion, movement and expression changes in copied
projects. Build 24 keeps project OUT disabled. Kit Builder owns instrument
transfers. Live pattern access remains unresolved.

The [Multi Player editor](TONVERK-MULTISAMPLE-PLAN.md#using-the-editor)
is available in Kit Builder on `codex/tonverk-multi-player`. Buzzard loaded
and played on Tonverk. Its R1 export preserved all 88 WAVs and key assignments.
The operator reported that [build 22 auditioning](TONVERK-STATUS.md#audition-in-build-22)
worked well.

## Agreed implementation baseline — 2026-12-11

Start Tonverk implementation from `master` at
`eb1e264c2b778797891765c6b4ed44f2e8beed2f`, the merge of
[PR #15](https://github.com/zooloo303/digi-roll-studio/pull/15). This supersedes
the older DRS commit used for the original planning research above.

The baseline includes the A4 working mixer and separate DN2/Syntakt global
mutes: green G for across-pattern mute, purple/mauve M for pattern mute.
A4 has only G. The source tree passed 2,321 workspace tests, full-workspace
Clippy with warnings denied, and canonical macOS packaging as test build
0.6.1.11. This build number is not a new Cargo version or published release.
DN2 behavior was accepted by the user; A4 hardware validation and remaining
Syntakt coverage limits are recorded in `A4-MIXER-VALIDATION.md` and
`GLOBAL-MUTE-VALIDATION.md`.

Keep these existing device behaviors covered while adding Tonverk. This
checkpoint establishes the starting code; it does not validate Tonverk's
protocol, project format, routing or hardware behavior. The research and
implementation gates below still apply.

The target studio replaces Digitakt II with Tonverk alongside the existing devices. DRS should read Tonverk patterns, open pitched tracks in Piano Roll, open Subtracks machines in Drum Steps, and build reusable drum instruments in Kit Builder. Existing Digitakt II sessions and support remain available.

The recommended first release combines **saved-project pattern import, the two editors, verified MIDI playback, and drum-instrument export**. Live pattern fetching is a separate research gate: no documented or independently verified Tonverk live pattern-dump protocol was established during this investigation. File import is a useful first delivery, but does not satisfy live fetching if that is the eventual workflow required. The GitHub review in §11 provides concrete export implementations: basic kit authoring can start independently of pattern-format research.

## 1. Product behavior

| Action | Intended result |
|---|---|
| Add Tonverk | A device with explicit connection, firmware and access capabilities; never classified as a Digitakt II. |
| Import saved Tonverk project | Choose a copied project, browse its patterns, and import a selected pattern with its machine and instrument associations. Show source project, slot and snapshot age. |
| Select a pitched track | Open Piano Roll with the track's notes, timing and supported expression. |
| Select a Subtracks parent | Open Drum Steps with eight named rows belonging to that parent; selecting a row also selects the corresponding Kit Builder slot. |
| Select another drum parent | Show that parent's own kit and sequences without changing the previous parent. |
| Open Kit Builder | Choose a parent, assign samples to its eight slots, edit velocity layers and variations, save a draft, and export a reusable instrument package. |
| Play from DRS | Use verified note routing for the selected playback mode, with no duplicate playback from the hardware sequencer. |
| Save | Clearly distinguish saving a DRS session, exporting a drum instrument, exporting an edited project, and writing live hardware state. |

Read support must preserve unsupported musical data. An imported pattern can contain fields that DRS displays but cannot yet edit or reproduce. Its coverage report must say which behaviors are supported, retained only, or unavailable for playback.

## 2. Tonverk and OS 1.5 requirements

Tonverk has 16 physical tracks: eight audio, four buses, three sends and a mix track. A Subtracks machine adds eight child sequences and a shared-parameter supertrack. Patterns extend to 256 steps. These distinctions must survive import and editing. [Manual: structure, sequencer and Subtracks](https://www.elektron.se/media/2026/11/Tonverk-User-Manual_ENG_OS1.5.0_261125.pdf)

| OS 1.5.0 feature | Implementation consequence |
|---|---|
| Subtracks editor with velocity layers and round robins | Kit Builder needs instrument authoring and sample alternatives, beyond whole-track preset loading. |
| Individual subtrack sends and signal-chain routing | Store routing at child scope; keep parent processing separate. |
| Multi Player instrument editor | Kit Builder supports native import and export, SFZ pilot import, zone and layer editing, and local sample audition. Device tests for edited loops and layers remain open. |
| Stretcher and Waveswarmer | Recognize new machine identities and preserve their settings; pitched note editing should not require a complete synthesizer editor. |
| Channel EQ, Parametric EQ, Transient CTRL and Pulse-Gate | Preserve new FX identities and data; parameter UI can follow measured coverage. |
| MIDI machines on Send FX tracks | Determine editor eligibility from the assigned machine, not just track number. |
| USB MIDI host and AHEAD program changes | Test routing and sync explicitly; neither feature establishes pattern transport. |
| Unison, Wavefinder phase, expanded modulation, per-pattern recall | Include these in preservation fixtures and keep DRS undo independent from hardware recall. |

Feature baseline: [Elektron OS release notes](https://www.elektron.se/release-notes/tonverk-os-release-notes). Machine/FX context: [Elektron's 1.5.0 announcement](https://www.elektronauts.com/t/tonverk-1-5-0-os-upgrade/259435).

**Compatibility detail:** OS 1.5.1 was published on December 9, 2026. It fixes missing subtrack-routing NRPN mappings and a quantization issue. Retain 1.5.0 import/export testing, and require verified 1.5.1-or-later behavior for those live routing controls. Firmware support is capability-specific. [Downloads](https://www.elektron.se/support-downloads/tonverk), [release notes](https://www.elektron.se/release-notes/tonverk-os-release-notes)

Other 1.5 changes, such as wavetable creation, preset renaming and browser improvements, should be preserved where present but do not expand this project into a full Tonverk workstation editor.

## 3. Establish how patterns can be read

### Recommended first path: saved-project snapshots

USB Disk Mode exposes the SD card and stops playback. The initial workflow is: save on Tonverk, enter Disk Mode, copy the project and required assets, safely eject, then import the copy. This cannot retrieve unsaved working state. [Manual §§6.11 and 17.1](https://www.elektron.se/media/2026/11/Tonverk-User-Manual_ENG_OS1.5.0_261125.pdf)

[Tonverk Merger](https://github.com/romainguerif/tonverk-merger) provides a useful starting point: its MIT-licensed implementation handles RocksDB project folders/compacted `.sst` data and follows pattern dependencies. Its stated hardware testing is OS 1.3.3. The [schema research](https://github.com/romainguerif/tonverk-merger/blob/master/SCHEMA_SPEC.md) is incomplete, including velocity, microtiming and active-storage details. It is evidence for feasibility, not a production-ready OS 1.5 specification.

Implementation work:

1. Pin the research revision and record provenance; retain license/attribution if code is adapted.
2. Capture complete, consistent saved project directories, including database metadata. Do not cherry-pick an arbitrary `.sst` file from a multi-file database.
3. Identify container/schema versions before decoding. Open a private copy using a read-only reader; avoid database recovery or compaction against the source card.
4. Inventory pattern slots/names and follow references to sequences, presets, instruments and assets. Preserve implicit defaults and shared-object identity.
5. Build a fixture-backed decoder into the DRS model. Keep original records and unknown fields in a lossless sidecar for future export.
6. Report missing assets, unknown machines, unsupported schema and partially decoded musical behavior. Never quietly replace them with empty tracks.

Choose a RocksDB dependency only after a small macOS/Windows/Linux build spike. A portable read-only decoder or a bounded helper may be preferable to adding a large native dependency, but correctness decides. A locally installed Python environment must not become a shipping requirement by accident.

### Parallel research: live access

Investigate documented identity/capability exchanges and available developer information before adding a live adapter. Do not assume the legacy Elektron API, product ID, dump family, request opcodes, checksums or gen-2 kit format apply. Avoid blind opcode sweeps.

The live-read gate requires repeatable captures of a known saved slot and a changed working pattern, with demonstrated freshness and ownership. Establish whether it can read saved patterns, the edit buffer, or both. MIDI notes, CC/NRPN control, audio streaming and successful identity are separate evidence.

If no live route is established, ship an accurately labelled **Import Tonverk project** action. Keep live fetch unavailable with a clear explanation, and retain it as an open milestone. Kit authoring and file import can continue independently.

## 4. Core architecture changes

### Hierarchy and addressing

Keep physical tracks stable and introduce a reusable lane address:

```rust
// Proposed shape; names may change during implementation.
struct TrackAddress {
    device: DeviceId,
    parent_track: u8,
    lane: LaneKind,
}

enum LaneKind {
    Main,
    Subtrack(u8),
    Supertrack,
}
```

Pattern identity belongs alongside this address in asynchronous jobs and caches. A target captured when a job starts must remain its target after selection or scene changes.

```mermaid
flowchart LR
    P[Tonverk pattern] --> M[Pitched parent track]
    M --> R[Piano Roll]
    P --> D[Subtracks parent]
    D --> C[Eight child sequence lanes]
    C --> S[Drum Steps]
    D --> A[Supertrack automation]
    D --> K[Drum instrument draft]
    K --> B[Kit Builder]
```

Use shared resolver/iterator methods so Piano Roll, Drum Steps, Kit Builder, recording, generator, MIDI import and scheduler all refer to the same musical state. Avoid a second drum-only sequence store. Keep shared parent preset/FX settings, child sample mapping, and note/automation sequences distinct.

Track role, source machine and lane capability should be explicit. The capability model should separately answer:

- Can this source import a saved project or fetch live state?
- Can this lane edit/play notes, lock parameters or hold an instrument?
- Can this destination export an instrument, export a project, or accept a verified live write?
- What length and note/event limits apply to this particular machine/lane?

Unknown machines should remain representable. Do not convert voice count into a guessed notes-per-trig limit; capture chord and overlapping-event behavior first.

### Full 256-step support

Remove app-wide assumptions from the shared model and use explicit device/lane capacities. Audit lengths, indices, p-lock arrays, selections, page counts, clipboard, transforms, generator, MIDI import, recording, scheduler and serialization. Test steps 128, 129, 255 and 256 independently.

In particular, `PLockLane::new` currently truncates input to 128 values. Raising one constant is insufficient: legacy codecs must retain their measured layouts and bounds. Adopt versioned session migration with defaults for old flat tracks and a clear older-app compatibility message.

### Musical fidelity

Give note events, lock-only events and shared automation an explicit representation. Preserve original event positions and unsupported modifiers; never quantize during import merely to fit the current grid. Keep DRS's per-note velocity/length/microtiming model, while recording any hardware event-group constraints needed for export.

Model effective length/speed inheritance and override rules only after captures establish them. The UI should expose independent child timing only where hardware behavior supports it. Preserve reset/change, transpose, retrig, probability/conditions, arp and routing metadata even before their complete editing/playback semantics are implemented.

## 5. Editors and playback

**Piano Roll:** reuse existing gestures, ghost notes, selection and undo through a lane accessor. Default pitched machines to Piano Roll; allow MIDI-machine tracks wherever their role supports them. Display decoded expression and identify behavior DRS cannot yet reproduce. Avoid a universal four-note cap.

**Drum Steps:** replace the current top-level-track row provider with addressed lanes. For a selected Subtracks parent, show eight rows with slot name, sample/instrument status, local mute/solo and timing. Retain 16-step pages with navigation through all 256 steps. Editing velocity, probability, microtiming, retrigs and supported locks acts on the selected child. Show supertrack automation separately so changing a snare cannot accidentally edit parent FX.

The parent chooser, Drum Steps row and Kit Builder slot must stay synchronized. Preserve explicit editor preferences where valid. Copy/paste needs distinct commands for one child sequence, all child sequences, and a complete parent including its shared data; each is one undoable operation with a visible scope.

**MIDI addressing:** subtrack trigger notes are `60, 62, 64, 65, 67, 69, 71, 72`; NRPN MSB `1–8` selects a child. Velocity-layer selection uses the nearest velocity centre. Validate boundary ties on hardware. [Manual §§8.4, 9.1.5 and Appendix D](https://www.elektron.se/media/2026/11/Tonverk-User-Manual_ENG_OS1.5.0_261125.pdf)

Keep lane identity independent from its transmitted trigger pitch. Drum transpose/scale operations must not change which child is addressed. Resolve the dedicated parent receive channel from configured routing; do not use Auto as a reliable multi-track destination or assume track number equals channel. Permit OFF and report conflicts. MIDI-machine output routing and Tonverk receive routing are different settings.

For 1.5.1, subtrack send amounts use NRPN LSB `90–92` and routing uses `93`, with the child-selecting MSB. Implement complete parameter messages with validated value widths and serialized ordering on shared channels; test against siblings for cross-talk. [OS 1.5.1 manual, Appendix D.3](https://www.elektron.se/media/2026/12/Tonverk-User-Manual_ENG_OS1.5.1_261209.pdf)

Two playback modes need an explicit contract:

- **Tonverk plays its pattern:** DRS coordinates transport/pattern selection and does not duplicate its note stream. DRS edits are pending until applied through an available transfer route.
- **DRS plays its sequence:** DRS sends notes to a deliberately prepared destination whose internal sequence will not double-trigger. Verify whether transport messages are needed for tempo-dependent processing; never silently clear a hardware pattern to make this work.

Extend cursors, condition history, active-note tracking and recording arms to lane addresses. Test parent mute/solo precedence, shared-channel note-offs, scene changes and reconnects. DRS live playback is only equivalent to hardware playback for the behaviors actually implemented; lock automation, arp and sample switching need separate fidelity checks.

## 6. Kit Builder: drum-instrument authoring

The current Kit Builder browses whole-device preset libraries and loads whole-track sounds. Add a persistent authoring model with an eight-slot instrument draft. Each slot holds a label, sample references, velocity centres, ordered sample alternatives and a playback-selection mode. Keep editable parent/child settings in a separate preset layer where necessary.

The OS 1.5 authoring workflow is illustrated by [Elektron's Subtracks tutorial](https://www.youtube.com/watch?v=-CjZQq1OIWw). The supported variation choices include forward, reverse, ping-pong, random and random without immediate repetition. [Manual §9.1.5](https://www.elektron.se/media/2026/11/Tonverk-User-Manual_ENG_OS1.5.0_261125.pdf)

Implement the workspace in this order:

1. **Eight-slot draft:** explicit parent breadcrumb, drag/drop samples, replace/reorder/clear, names, undo, missing-file diagnostics and save/reopen.
2. **Layer editor:** velocity-centre controls, derived selection visualization, multiple samples per layer, variation mode and an audition velocity. Preserve unknown limits until measured; reject invalid data without silently clipping it.
3. **Library:** search local and copied SD folders by filename and DRS metadata. Distinguish samples, drum instruments and parent presets. Tonverk assets should not inherit the legacy bank/slot identity or tag table.
4. **Preview:** local sample preview first; label it as a sample audition rather than emulated Tonverk processing. Hardware audition can trigger an already loaded kit. Replacing a live sample requires a separately verified assignment route.
5. **Native export:** parse/write `.eldrum` mappings and package referenced samples. Use `.elmulti`-related research as a starting point, validate against freshly saved 1.5 instruments, and retain unknown fields when importing. [Community format research](https://github.com/asatamax/tonverk-elmulti-converter/blob/main/docs/ELMULTI_FORMAT_SPEC.md)
6. **Routing/preset support:** expose child routing and parent processing only through proven file or live-control paths. An instrument mapping export must not claim to contain the entire pattern or FX configuration.

Use stable asset IDs, hashes, original filenames and relative package paths. Validate audio headers, supported format, channel count, trims/loops when present, missing references and filename collisions. Avoid destructive conversion; export converted copies only when required. Include a manifest describing source firmware, schema, included assets and any unsupported settings.

Drafts must survive Save/Open, crash recovery and moving the project. Store a versioned instrument document or bundle with explicit session references; distinguish a portable bundled asset from an external-file reference. Do not embed large audio blobs in undo snapshots.

Export first to a new local folder. After hardware compatibility is proven, add a user-selected SD/USB destination with collision handling and verified copy. Live assignment/revert remains a later capability: recovery backups must cover the actual mutation scope, and observations must be keyed by device, project, pattern and parent/child identity. Selection changes must never redirect an in-flight load.

## 7. Implementation map

| Existing code | Planned work |
|---|---|
| [core/device.rs](crates/core/src/device.rs), [protocol/device.rs](crates/protocol/src/device.rs), [midi/device.rs](crates/midi/src/device.rs) | Tonverk identity/descriptor and independent access capabilities; explicit adapter dispatch instead of the non-A4 gen-2 fallback. |
| [core/model.rs](crates/core/src/model.rs), [core/history.rs](crates/core/src/history.rs) | Nested lanes, machine roles, event fidelity, capacities and migration; retain copy-on-write undo. |
| [core/edit_ops.rs](crates/core/src/edit_ops.rs), [core/midifile/mod.rs](crates/core/src/midifile/mod.rs), [generator/arrange.rs](crates/generator/src/arrange.rs) | Eliminate shared 128-step assumptions; capability-based drum destinations. |
| [ui/tracks.rs](crates/app/src/ui/tracks.rs), [ui/workspace.rs](crates/app/src/ui/workspace.rs), [ui/edit.rs](crates/app/src/ui/edit.rs) | Shared lane selection/resolution, parent chooser and context-sensitive editor. |
| [ui/pianoroll.rs](crates/app/src/ui/pianoroll.rs), [ui/drums.rs](crates/app/src/ui/drums.rs) | Lane adapters, child rows, all pages and separate shared automation. |
| [engine/scheduler.rs](crates/engine/src/scheduler.rs), [core/record.rs](crates/core/src/record.rs) | Addressed scheduling/recording, routing and machine-specific limits. |
| [ui/presets.rs](crates/app/src/ui/presets.rs), [protocol/preset_index.rs](crates/protocol/src/preset_index.rs), [ui/session.rs](crates/app/src/ui/session.rs) | Instrument drafts/assets, filesystem library, export and persistence; preserve existing preset loading. |
| [ui/midi_import.rs](crates/app/src/ui/midi_import.rs) | Replace the DT2-only drum destination check with a selected Tonverk parent and explicit pitch-to-slot mapping. |
| New proposed `tonverk_project`, `tonverk_instrument`, `tonverk_transfer` modules | Pure container/schema/instrument codecs, lossless source retention and conversion to/from the core model. Keep legacy verified codecs intact. |

The adjacent plugin-device project concerns hosted instruments and is not a prerequisite. Coordinate future shared-model changes without coupling Tonverk support to a plugin host.

## 8. Delivery sequence and exit gates

| Phase | Deliverable | Exit evidence |
|---|---|---|
| P0 — formats and fixtures | OS 1.5 project/instrument corpus, capability matrix, parser/build spike, live-access findings | Known pattern and instrument inventories match the hardware; uncertain fields are recorded. No shipping decoder is inferred from OS 1.3 research alone. |
| P1 — shared foundation | Lane identity, role/capability model, 256-step data and migration | Mixed melodic/drum fixtures survive save/reopen, copy and undo; existing device fixtures retain behavior. |
| P2 — pattern reading | Saved-project browser/importer and coverage report | Known notes, children, late steps, timing and references decode correctly; source and unsupported records remain intact. |
| P3 — editors and MIDI | Piano Roll, parent-scoped Drum Steps, addressed playback/recording | Two drum parents and a melodic track can be edited together; all eight child triggers and timing pass hardware checks. |
| P4 — drum-kit building | Persistent drafts, layers/variations, sample browser and native bundle export | Hardware loads exported kits, plays every slot/layer/mode as intended, and retains them after save/reload. |
| P5 — safe project export | Edit a copied project and export a new project destination | No-change and single-edit exports reload on hardware; unrelated content, assets and OS 1.5 data survive. |
| P6 — live integration | Live fetch, assignment and eventually pattern writes, only where proven | Repeatable freshness, correct destination, backup, minimal change, independent readback and restore. |

P2 preserves the complete logical snapshot. The [P5 hardware trials](tools/TONVERK-PROJECT-EXPORT.md#hardware-results)
verified three single-trig edits and one three-trig batch in OS 1.5.1 ProjectV19 saves.
Each S3 resave differed from the zero-edit control by one byte. The S5
resave matched all 4,273 records of Decode 36, retaining two distinct
encodings of VEL 64 after Save As. The batch changed exactly three velocity
bytes from Writer Zero R1. Its hardware resave matched Decode 36 across
all 4,273 records. After switching back to the control, the operator reloaded
Multi 64 R1 and confirmed VEL 64 on all three trigs. Broader editing, asset
playback and other layouts still require independent verification.
P6 remains independent of file export.

Size calendar estimates after P0. The largest uncertainty is recovering complete, editable pattern semantics and live transport; UI reuse is comparatively predictable. Ship support by capability instead of claiming one blanket “Tonverk supported” status.

## 9. Verification and write acceptance

Build a small hardware-authored corpus, with hashes, OS/build, source origin and a written record of each deliberate change. Use original test audio suitable for redistribution. Keep raw fixtures unchanged and derive expectations independently from the decoder.

| Test group | Required cases |
|---|---|
| Container/schema | Full directory and supported compacted form; implicit/default objects; shared references; missing/corrupt records; unknown versions; missing assets. |
| Sequence | Empty, single note, chords/overlaps, distinct velocities/lengths, positive/negative timing, steps 128/129/255/256, conditions, retrigs and lock-only events. |
| Hierarchy | Each child separately, simultaneous children, two drum parents, melodic/drum mix, parent versus child/supertrack locks, effective timing, non-note tracks and MIDI machines on sends. |
| OS 1.5 preservation | New machines/FX, modulation/unison, routing/sends, recall state and sample/instrument links. Compare 1.5.0 and 1.5.1 where applicable. |
| Kit authoring | Every slot, velocity boundary/tie, variation order/reset, sample/path collisions, stereo assets, missing files, duplicate assets and portable reopen. |
| UI/engine | Shared selection, undo/redo, late-page edits, parent mute/solo, recording, stop/scene changes, disconnection and stale async targets. |
| Regression | DT2/DN2/A4/Syntakt fixtures, old sessions, existing Drum Steps, preset loading and write gates. |

Use existing consolidated test targets under `crates/*/tests/all/`. Run relevant crate tests during implementation, then workspace tests and clippy for each completed code milestone. Native UI acceptance and hardware acceptance remain distinct from passing automated tests.

Any project/live-write feature must retain the repository's [write rules](PLAN.md#7-rules-carried-over-from-digi-roll): re-read the destination, persist a backup, use verified firmware/schema gates, describe the exact destination/change, minimize the change, and verify afterward. Keep session tempo out of hardware writes. A file export targets a new copy first; a later replacement operation must also detect destination changes since import.

RocksDB serialization may legitimately change physical bytes. Establish comparisons at both layers: retain original source files exactly, compare untouched logical records/unknown fields, and verify intended musical changes after hardware load and resave. A database library successfully opening exported files is not sufficient acceptance.

## 10. Original P0 work package — historical

Start with P0 and a deliberately small vertical slice:

1. Record the actual installed Tonverk OS and connection setup.
2. Prepare a disposable saved project containing one pitched track, one Subtracks parent, distinguishable child hits and a late-page event; save a simple drum instrument separately.
3. Copy and inventory the project/instrument without modifying the originals.
4. Prove an offline inspector can list the pattern, machines, children and event positions against the hardware record.
5. Save the findings and fixtures, then implement the shared lane model and a static editor preview.

Success means a real Tonverk pattern is understood well enough to display correctly, with an explicit list of remaining fields and access limitations. That evidence determines the next implementation slice and avoids committing the UI to an unverified protocol or data model.

## 11. GitHub tools: findings and revised implementation priorities

2026-12-11 follow-up: [multisample implementation plan and refreshed SFZ converter review](TONVERK-MULTISAMPLE-PLAN.md)
pins elmconv, ConvertWithMoss and a browser converter. ConvertWithMoss now has
Tonverk mapping and full-preset code; neither converter's velocity assumptions
replace the measured DRS hardware evidence. The Kit Builder extension
remains independent of saved-project import. The review below records the earlier investigation.

Reviewed 2026-12-09. This was static source/documentation inspection, not execution or Tonverk hardware validation. Search covered Tonverk and elmulti repositories plus tools linked by the community. The most useful references are below; repository claims are not treated as proof of hardware compatibility.

| Project | What we can learn | Limits found in this review |
|---|---|---|
| [Tonverk Kit Forge](https://github.com/synnys/Tonverk-Kit-Creator) | Category/folder per slot, random kit generation, portable ZIP packaging and a small `.eldrum` writer. Python and Swift desktop implementations. | Inspected Python writer emits one layer/sample per slot and a fixed layer velocity. Audio conversion forces mono, normalization and linear-interpolation resampling. Useful minimal example, not the complete OS 1.5 authoring model. |
| [Subtraktor](https://github.com/Grandsummoner/subtraktor) | Eight-slot drag/drop workflow, waveform trimming, local persistence, audition and bundled export. | Source model holds one filename per slot. Export emits one layer/sample; inspector uses regex and reads the first matching sample. It cannot serve as a lossless layered-kit importer. |
| [elmconv](https://github.com/asatamax/tonverk-elmulti-converter) | EXS24/SFZ conversion, nested multisample mappings, round-robin samples, loop/trim handling, resampling and WAV `smpl` metadata. Strongest inspected reference for the shared instrument codec. | Writer derives layer velocity from source minimum velocity and emits Forward strategy. Verify conversion against Tonverk's centre-selection behavior; older documented format limitations need OS 1.5 revalidation. |
| [Tonverk Sample Manager](https://github.com/wannaplaymusic/tonverk-sample-manager) | Separate scanner/classifier/exporter/validator components, deduplication, relative paths and missing-file/Unicode diagnostics. | Inspected drum exporter is also one layer/sample per slot. Its wavetable reference scanner searches raw byte substrings; this is not complete dependency decoding for compressed project databases. |
| [tv7](https://github.com/spacejam/tv7) | A compact Rust example of generating `.elmulti`; multiple pitch zones reference regions in a shared WAV using trim offsets. | DX7 rendering is outside the current scope. Its writer is a simple fixed-layer example rather than a general instrument parser. |
| [chirashi](https://github.com/g-lok/chirashi) | Broad slice-format conversion and an `.eldrum` reader/writer; potential future loop-to-eight-slot-kit workflow. | README explicitly leaves Tonverk hardware validation pending. Its forced mono export and simplified pad model should not become DRS requirements. `.elmulti` is outside that drum-format implementation. |

The central reusable structure is already visible in several independent writers: **key zones → velocity layers → sample slots**, with a selection strategy on the layer. DRS should implement a shared instrument document for drum and pitched instruments, with an explicit drum/multisample kind and kind-specific validation. The first UI can still focus on eight-slot drum kits.

### Source-level lessons

- **Basic export is well enough understood to prototype now.** Kit Forge's [`mapping_text`](https://github.com/synnys/Tonverk-Kit-Creator/blob/main/app.py#L130) and Sample Manager's [Tonverk exporter](https://github.com/wannaplaymusic/tonverk-sample-manager/blob/main/src/tonverk_manager/exporters/tonverk.py) demonstrate the small mapping-and-audio package. Start with that interoperable subset, then extend it with measured layered files.
- **Use a real TOML parser and serializer.** Subtraktor's [inspector/export code](https://github.com/Grandsummoner/subtraktor/blob/main/Subtraktor.html#L1778) is useful for understanding the UI, but regex matching loses multiple layers/alternatives. Preserve unknown keys, safely quote paths and compare semantic structure after round trips.
- **Velocity is a compatibility test, not just a slider.** elmconv's [`write_elmulti`](https://github.com/asatamax/tonverk-elmulti-converter/blob/main/elmconv.py#L2325) writes `minvel / 127`. An SFZ lower boundary is not automatically the same as a Tonverk velocity centre. Test source ranges, resulting centre boundaries and equal-distance ties; report conversions that cannot be represented faithfully. Keep audition velocity separate from mapping data.
- **Sample-selection order differs from reversing audio.** A layer's Forward/Reverse/PingPong strategy must not be used as the sample's playback-direction control. Test round-robin traversal with multiple distinguishable samples and keep playback parameters separate.
- **Preserve audio by default.** Kit Forge forces mono and peak normalization; Subtraktor chooses 16-bit stereo; elmconv offers other conversion settings. These are tool policies. DRS should preserve stereo and relative layer dynamics, make conversion explicit, and avoid independent peak normalization that erases soft/hard-layer relationships.
- **Loop conversion needs dedicated tests.** elmconv's [loop handling](https://github.com/asatamax/tonverk-elmulti-converter/blob/main/elmconv.py#L124) documents inclusive endpoint arithmetic and special treatment for single-cycle loops. Verify endpoint units, resampling ratios, trim offsets and release behavior against hardware-generated fixtures before adopting the algorithm.
- **Asset scanning cannot authorize destructive cleanup.** Sample Manager's [reference auditor](https://github.com/wannaplaymusic/tonverk-sample-manager/blob/main/src/tonverk_manager/wavetables/ref_auditor.py#L26) matches partial strings in raw database files. Missing a match does not prove an asset is unused. DRS should use decoded references, and retain files whenever dependency coverage is incomplete.

### Reuse and evidence

Kit Forge and Sample Manager include MIT licenses; elmconv includes ISC terms and credits its original EXS24 parser. Preserve notices when adapting their code. tv7 declares MIT in Cargo.toml. No license file or license declaration was found in the inspected Subtraktor tree/source; use it as a behavior reference rather than copying its implementation without establishing permission. Review chirashi's license before any reuse.

Useful file fingerprints for reproducing this review: Kit Forge `app.py` blob `49144de9e960c88538266b833ad4aeeb25015a7c`; Subtraktor HTML blob `19691aef25806fc3e87f520ff8503f6c299dbde7`; elmconv `elmconv.py` blob `bbd18d19ab3b3656b426a8030a9dfc9c8f1078d2`. Pin full repository commits before adapting code or generating comparison fixtures.

Kit Constructor and Multisample Architect also surfaced as hosted tools, but the attempted public Kit Constructor repository lookup returned 404 and their hosted pages were not accessible through the research tool. Do not count them as inspected reusable source. Their existence is a useful lead for a later UX comparison.

### Changes to the work sequence

1. Add an independent **instrument codec spike** alongside pattern P0: parse representative `.eldrum`/`.elmulti`, preserve nested layers, serialize a simple eight-slot kit and resolve its relative sample paths.
2. Use minimal synthetic/user-owned samples to compare DRS output with inspected tools. Cover two velocity layers and three variations, sparse/empty slots, shared WAV regions, stereo, quoted/Unicode filenames and missing assets. Independently load and resave on Tonverk.
3. Deliver sample assignment, draft persistence and basic export first. Add layer/variation editing using the same model, followed by optional category-based random fill with locked slots and reproducible seeds.
4. Add existing-instrument import early, so kits made with other tools can enter DRS. Treat EXS24/SFZ conversion and loop slicing as later adapters into the shared model, rather than separate kit systems.
5. Keep project decoding and live fetching on their own milestones. The tools inspected here reduce instrument-authoring uncertainty; they do not establish a live pattern-read protocol.
