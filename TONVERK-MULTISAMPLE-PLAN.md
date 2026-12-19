# Tonverk multisamples within Kit Builder

**December 17, 2026 · Buzzard loaded and played on Tonverk.** The operator
confirmed the converted instrument loaded successfully and sounded great.
The native Buzzard R1 export preserved all audio and key assignments.
The Multi Player editor debuted in local test build 0.6.1.21. The operator
tried [auditioning in build 22](TONVERK-STATUS.md#audition-in-build-22)
and reported that it worked well.

See the [melodic library guide](TONVERK-MELODIC-LIBRARY.md) for native catalog browsing, audition and listening choices.

## Using the editor

Open **Kit Builder → TV → Multi Player**. Use **New** for a blank instrument
or **Import…** for a native mapping, portable DRS draft or SFZ. For SFZ,
select the folder containing both the preset and WAV folders. Inspect
the findings before replacing a draft. **Cancel** leaves both instruments
alone. The SFZ pilot restrictions below apply in the editor.

- Click a key to hear the selected sample locally. Drag across keys to
  audition each in turn. A new key stops the previous sample. Changing
  roots selects the first layer and variation. Within a root, the keyboard
  uses your selected layer and variation. Playback rate follows the key
  centre. Equidistant roots are flagged and the first is previewed.
- Search by sample, note or MIDI number. Notes use the piano roll convention
  (MIDI 60 is C5). Dots mark roots. Gold indicates the selected zone's
  estimated coverage.
- Choose a free key and **+ Add zone**. Moving **Root** also shifts the
  sample key centre, preserving fine tuning. Adjust **Key centre** to
  change tuning independently. Use **Zone** to remove an assignment.
- Drop WAVs or use **+ WAV** to add variations to the selected layer.
  Use **Sample** to reorder, replace or remove a variation. Velocity ranges
  are estimates based on nearest centres. Each layer can use its own
  round-robin strategy.
- **Audition** plays the unmodified WAV once at half gain. Playback uses
  afplay on macOS and requires ffplay on other desktop platforms.
  The waveform shows the selected source. Trim and loop fields use frames
  for 48 kHz WAVs. For 44.1 kHz sources, export and reopen the converted
  bundle before adding trim or loop settings. Local previews play one WAV
  at a time and omit trim, loops and automatic round-robin or layer switching.
- **Check samples** reports missing assets and invalid mappings.
  **Export instrument…** takes a snapshot and creates a new folder with
  a .elmulti, WAVs, a .drs-multi.json draft and manifest. Transfer the
  .elmulti and WAVs together. There is no automatic assignment or device
  write. Original assets are never edited.
- Save the DRS session to keep both the drum kit and the Multi Player
  draft. Sessions with a pitched draft require format 4. Use Save As
  to preserve an older session. Audio stays on disk. Reopen the portable
  draft in Kit Builder when moving the instrument to another machine.

### Editor verification

The editor file layer re-exported the original Buzzard SFZ and the native
R1 capture into separate folders. Both mappings matched the corresponding
inputs after parsing. All 88 WAVs were byte-identical to the verified
48 kHz bundle in both exports. The UI was previewed with R1 at 640 and
1100 pixels. Automated tests also cover 330 and 700 pixels, recovery,
history, malformed references and altered source WAVs. Evidence and the
local sample session are under `local/tonverk-editor/`.

Build 22 checks covered all 128 Buzzard R1 key assignments, repeated
clicks and dragging between keys. A recording sink verified MIDI routing
and note release while stopped. See `local/tonverk-audition/` for the
local test logs.

The original Buzzard playback check applies to the single-layer instrument.
Newly edited loops and multilayer mappings still need device tests. SFZ loop
conversion, batch processing and automatic WAV filename mapping are pending.

## Run the offline pilot

From the workspace root, choose the library boundary explicitly. The output
folder must be new and its parent must exist. The example below uses a fresh
destination under the Git-ignored local directory.

```sh
root="/Volumes/FCP+Drive/Audio/Junos From Mars"
sfz="$root/Presets/SFZ/Junos From Mars/01. Keys/Buzzard - Junos From Mars.sfz"
cargo run --example tonverk_multi -- inspect "$root" "$sfz"
cargo run --example tonverk_multi -- export "$root" "$sfz" Buzzard local/Buzzard-test
```

The inspect command takes one or more SFZ files and prints one JSON record
per preset. Check each record for errors or mapping blockers. Only export
resolves the audio. It checks source hashes again, reads each output back
and writes the mapping last. Failed exports attempt to remove only the files
created by the job. An interrupted process can leave an incomplete folder.

The pilot covers unquoted UTF-8 paths, Windows separators, a leading control
block with relative default_path, global/master/group inheritance, explicit
lokey, hikey and pitch_keycenter (numeric or C4 = 60), and optional end equal
to the WAV frame count. Each MIDI key must have exactly one region that is
also the unique nearest root. Includes, macros, note offsets, loops, embedded
smpl metadata, velocity splits, overlaps, ties and unrecognized operations
block conversion. Each WAV is limited to 16 MiB. Mono and stereo PCM16/24 at
48 kHz pass through unchanged. 44.1 kHz input uses 128-tap Blackman-windowed
sinc interpolation to PCM24 at 48 kHz with no automatic gain change. Clipping
blocks export. The drum editor still requires 48 kHz.

### December 16–17 results and native export

- The Junos From Mars scan covered 35 presets. 19 passed mapping analysis,
  12 require loop support and four others require review, including the
  malformed assignment in Various Long FX. Only Buzzard was converted.
- All 88 stereo WAVs matched their full-file end values. MIDI roots 24–111
  and the modeled selection for every key from 0 to 127 matched the SFZ.
  The 3,906,214 input frames became 4,251,659 stereo frames. A second run
  reproduced all 90 files byte for byte, including the manifest.
- Independent TOML, WAV and hash checks passed. Every coincident frame
  (147 input frames per 160 output frames) matched exactly on both channels.
  A separate FFmpeg resample gave at least 73 dB signal-to-difference ratio
  per channel excluding 128 edge frames at each end. The output peak was
  −5.92 dBFS. No hardware playback is implied by these checks.
- Local evidence lives under `local/tonverk-multi-m0/`. The folder
  `Buzzard/` contains the mapping, WAVs and report. `Buzzard-preview.wav`
  is a short local performance rendered from the converted samples.
  `Junos-inventory.md` summarizes the scan. Keep these files private.
- On December 17, three card reads verified the mapping and 88 WAVs in
  `User/Multi-sampled Instruments/Buzzard/`. All 241 project files matched
  the previous baseline. The operator confirmed successful load and playback.
  The report did not separately assess register, adjacent keys, chords,
  stereo or note release. Transfer receipts are in `local/tonverk-multi-m0/udm-20261217/`.
  The source −6 dB volume, amp decay, release, velocity response, bend range
  and pitch LFO rate are listed in the manifest and omitted from the mapping.
- The operator exported Buzzard R1 on Tonverk. Three reads agreed on all
  89 files. All 88 WAVs were byte-identical to the DRS bundle. The filename
  became `Buzzard R1.elmulti` and the internal name stayed `Buzzard`.
  Tonverk changed string quoting and wrote 0.49411768 in place of
  0.49411765 for all 88 single-layer velocity centres. No other bytes in
  the mapping changed. Every zone has one layer, so there is no velocity
  split to move. These observations do not establish multilayer behavior.
- The DRS protocol codec parsed, encoded and reparsed the native file
  without changing any values. The re-encoded text differed only in quoting.
  The comparison and private capture are under
  `local/tonverk-multi-m0/udm-20261217/r1/`. The original card bundle and
  241 project files matched their pre-playback hashes. The volume was
  safely ejected. No second hardware reload was attempted.

## Goal and scope

Turn a folderized sample library or SFZ preset into a playable Tonverk Multi
Player instrument, within Kit Builder. Start with the user's Junos From Mars
library. Import the mapping, review what will change, save an editable draft,
and export a portable `.elmulti` plus its audio.

Select **TV** in Kit Builder to switch between **Tonverk kit**, **Multi Player**
and **Project instruments**. Select **DN2** or **A4** to load track presets.

Initial delivery covers single-instrument SFZ import, existing `.elmulti`
import, mapping review/editing and export. Follow with filename-based WAV import
and library batch conversion. Saved-project import remains an independent
milestone; neither feature requires the other. Live sample upload, automatic
track assignment, EXS24/Kontakt parsing, a full SFZ synthesizer and `.tvpst`
sound-preset generation are outside the initial delivery.

Export still ends with copying files via USB Disk Mode or an SD-card reader,
then loading the instrument on Tonverk. Do not label export as a live push.

## Evidence and starting point

The read-only library inspection found:

- Root: `/Volumes/FCP+Drive/Audio/Junos From Mars`.
- 35 SFZ presets, with the corresponding WAV folders already organized by
  category and patch. Prefer those mappings over reconstructing them from names.
- Buzzard has 88 SFZ regions and 88 stereo, 24-bit, 44.1 kHz WAVs, from
  `024 Buzzard Junos C0.wav` to `111 Buzzard Junos D#7.wav`.
- SFZ numeric root notes identify MIDI pitches unambiguously. Here `060 … C3`
  means MIDI 60: the filename octave convention must not cause an octave shift.
- Buzzard specifies key ranges, root notes and sample ends, plus gain,
  velocity response, envelope, pitch-bend and LFO settings. A mapping-only
  conversion cannot preserve all of those sound settings.
- Across the library, 12 SFZ files contain `loopstart`/`loopend`; 22 contain
  `loop_mode`. One contains the suspicious token `0pitchlfo_freq`. Inventory
  parsing must report such tokens, not silently repair them or claim fidelity.

Keep commercial SFZ/WAV files local. Commit synthetic fixtures and inspection
summaries, not the vendor library.

Current DRS capabilities are narrower than the protocol model:

| Component | Available now | Required extension |
|---|---|---|
| `crates/protocol/src/tonverk_instrument.rs` | Native nested mapping codec, `InstrumentKind::Drum` and `Multi`, unknown-field preservation | Pitched round-trip fixtures and verified selection/loop semantics |
| `crates/core/src/tonverk_kit.rs` | Drum draft, asset references, eight labels | Versioned instrument-kind model and pitched-zone metadata |
| `crates/app/src/ui/tonverk_files.rs` | Drum import/export, hashed bundles, path checks; WAV PCM16/24 mono/stereo at 48 kHz | Kind-aware packaging, SFZ adapter, source-audio inspection and explicit conversion |
| Kit Builder UI/session/history | Eight-pad editing, drafts, undo/recovery, asynchronous export | Keyboard/zone review without regressing drum workflows |

The completed [drum acceptance](TONVERK-KIT-VALIDATION.md) is useful evidence for
shared layers and strategies. It does **not** establish pitched keyboard-zone,
loop or `.elmulti` hardware acceptance.

## GitHub review, pinned on 2026-12-11

This was source and documentation inspection, not execution of these tools.
Repository HEAD is not necessarily a released build. Pin these revisions when
reproducing comparisons; do not follow mutable `main` in acceptance scripts.

### elmconv — useful permissively licensed reference

Repository: [asatamax/tonverk-elmulti-converter](https://github.com/asatamax/tonverk-elmulti-converter).
Inspected commit: `d2f515453a8670a65e8a5efafd639379023f2c50`.

Its Python implementation reads SFZ/EXS24 and writes `.elmulti`, with audio
conversion, loops and multiple sample slots. The SFZ parser merges header
scopes, resolves `default_path` and normalizes Windows separators. These are
useful examples for this library. However, its writer uses `minvel / 127` for
layer velocity and emits Forward strategy. That is not a general conversion
of SFZ ranges into the nearest-centre behavior measured on our hardware.
Its regex-based parsing also needs an independent syntax/diagnostic test suite.
See the pinned [parser](https://github.com/asatamax/tonverk-elmulti-converter/blob/d2f515453a8670a65e8a5efafd639379023f2c50/elmconv.py#L1655)
and [writer](https://github.com/asatamax/tonverk-elmulti-converter/blob/d2f515453a8670a65e8a5efafd639379023f2c50/elmconv.py#L2308).

The [ISC license](https://github.com/asatamax/tonverk-elmulti-converter/blob/d2f515453a8670a65e8a5efafd639379023f2c50/LICENSE)
permits adaptation with notices retained, including the original EXS24-parser
credit. Reuse reviewed algorithms selectively; do not bundle its Python GUI or
make it an opaque conversion dependency.

### ConvertWithMoss — broader comparison tool, including full presets

Repository: [git-moss/ConvertWithMoss](https://github.com/git-moss/ConvertWithMoss).
Inspected commit: `8275cff7b5fa8be0a520eb70dba77a5d5f79933b`.

Current source includes an SFZ detector and Tonverk mapping readers/writers,
plus a separate `.tvpst` preset implementation. This is a stronger lead than
the earlier assumption that only dedicated Tonverk converters matter. Its SFZ
reader handles includes with cycle detection; its mapping creator handles
resampling, loop boundaries and release behavior. The preset creator uses
templates and maps envelope/filter parameters, with documented approximations.
See [SFZ parsing](https://github.com/git-moss/ConvertWithMoss/blob/8275cff7b5fa8be0a520eb70dba77a5d5f79933b/src/main/java/de/mossgrabers/convertwithmoss/format/sfz/SfzDetector.java),
[mapping creation](https://github.com/git-moss/ConvertWithMoss/blob/8275cff7b5fa8be0a520eb70dba77a5d5f79933b/src/main/java/de/mossgrabers/convertwithmoss/format/elektron/TonverkMultiCreator.java),
and [preset creation](https://github.com/git-moss/ConvertWithMoss/blob/8275cff7b5fa8be0a520eb70dba77a5d5f79933b/src/main/java/de/mossgrabers/convertwithmoss/format/elektron/TonverkPresetCreator.java).

Do not treat its output as the oracle: the mapping model documents velocity
as a threshold, defaults strategy to Forward, and the writer substitutes a
factory velocity for zero. Those assumptions require comparison against our
centre-selection evidence. Its reported loop-loading constraints are valuable
test cases, not yet DRS hardware findings.

License is [LGPL v3](https://github.com/git-moss/ConvertWithMoss/blob/8275cff7b5fa8be0a520eb70dba77a5d5f79933b/LICENSE).
Use it first as an external comparison tool. Before incorporating code or
templates, record provenance, notices and applicable distribution obligations;
keep the DRS runtime in Rust. Full presets are a possible later work package,
not a reason to broaden this first mapping importer.

### Browser converter — useful lead, unsuitable as an embedded dependency

Repository: [andreiiterate/Toverk_sfz_converter](https://github.com/andreiiterate/Toverk_sfz_converter).
Inspected commit: `b4efb1040da915b1391d49fd6d048b3e39ff0dfc`.

The single [HTML implementation](https://github.com/andreiiterate/Toverk_sfz_converter/blob/b4efb1040da915b1391d49fd6d048b3e39ff0dfc/tonverk-tool-v7.html)
contains SFZ and `.elmulti` conversion paths. Its line-oriented SFZ parser
treats a line starting with `sample=` as one path value, so a common Junos
region with further opcodes on that line would be misread. Its native parser
also omits fields such as key-centre and strategy. No license file or license
declaration was found in the inspected tree/source. Use it as a workflow
reference; do not copy its code without establishing permission.

**Decision:** build adapters around the existing DRS codec and export pipeline.
Use elmconv and ConvertWithMoss for independently checked comparisons. Neither
removes the need for mapping diagnostics and hardware acceptance.

## Workflow inside Kit Builder

1. Select **Multisample**, then **Import SFZ**, **Import instrument** or, in the
   subsequent slice, **Import WAV folder**. Loading a source creates a candidate
   draft; it never replaces an unsaved draft without the existing save workflow.
2. Scan on a worker thread. Show patch name, sample count, key coverage, layers,
   missing assets and compatibility findings before applying the import.
3. Review a keyboard and zone table: source root/range, resulting Tonverk
   coverage, velocity layers, variations, trim/loop points and sample path.
   Keep source intent visible beside the converted mapping where they differ.
4. Correct roots, paths, layer centres, variation order and supported loop/trim
   settings. Group findings by instrument and explain their audible effect.
   Unsupported sound settings remain in the report and draft provenance.
5. Save through normal session/draft persistence. Export to a new folder with
   `.elmulti`, audio and a conversion report. Show the destination and transfer
   instructions. The piano roll can audition an already-loaded patch over
   MIDI. Importing or selecting a zone does not write to the device.

For batch import, choose a library root, discover its presets, and select the
patches to convert. Preserve categories in output folders. Do not also create
WAV-folder duplicates for patches already described by SFZ. Ambiguous matches
need review. Batch output reports success, warnings and failure per instrument;
one broken patch must not hide the others or modify their source files.

## Import and conversion rules

### SFZ and source paths

Implement a tokenizer and scoped parser with source locations, then normalize
regions into a format-neutral import model. Separate syntax errors, unresolved
assets, unsupported semantics and changed mappings. Cover comments, spaces in
unquoted filenames, multiple opcodes/headers per line, Windows separators,
`default_path`, numeric/named pitches and global/master/group/region inheritance
including scope resets. Support `note_offset`/`octave_offset` explicitly.

The pilot may reject `#include` and macros with clear errors; it must never
silently ignore them. Before claiming general SFZ import, implement bounded
include expansion with cycles, total bytes and depth limits, or retain an
explicitly documented unsupported result for those files.

Resolve relative paths against their SFZ context, including legitimate `..`
paths into the selected library root. Canonicalize and check containment after
symlink resolution. Do not reject the user's normal Presets-to-WAV structure,
and do not silently search the whole machine for missing basenames. Offer
relinking and report ambiguous matches. No network retrieval or executable
directives in imported files.

### Mapping fidelity

Tonverk already loads a subset of SFZ. Its manual says native mappings are the
preferred format; key ranges resolve through nearest roots, velocity and
variation support have constraints, and sound-processing opcodes are ignored.
Direct SFZ loading is therefore a useful comparison baseline, not proof of
complete preset preservation. See [OS 1.5 manual, Appendix E](https://www.elektron.se/media/2026/11/Tonverk-User-Manual_ENG_OS1.5.0_261125.pdf#page=136).

| Source feature | Planned treatment |
|---|---|
| Root notes and contiguous/sparse key ranges | Build native zones; compare source and resulting selection for every MIDI key; report changed coverage, gaps and edge extension |
| Velocity ranges | Solve candidate native centres and compare selection across velocities 1–127; preserve source ranges in the draft/report; do not use `lovel / 127` or midpoint guesses as a general solution |
| Ordered round robin | Validate complete sequence membership and ordering, then map to Forward; incomplete/conditional sequences block faithful export |
| Random selection | Support only representable equal-probability alternatives; preserve intent separately from ordered traversal |
| Simultaneous layering, overlapping/crossfaded ranges, release triggers, keyswitches or CC conditions | Identify explicitly; block faithful export or require a deliberate simplified result with a persisted report |
| Offset/end and loop points | Normalize units and endpoint conventions; support underscore and legacy loop opcode spellings; honor explicit SFZ over embedded metadata |
| Tuning/transposition | Preserve only when representable by the zone key-centre; report incompatible per-sample tuning instead of rounding it away |
| Gain, pan, envelopes, filters, velocity response, LFO and bend settings | Report as outside the initial mapping output; no silent audio baking or claim of complete sound equivalence |

The velocity solver must allow an unrepresentable result. Existing drum
measurements constrain its tests but do not establish all ties or quantization
rules. Confirm representative `.elmulti` boundaries on hardware before calling
layered conversion faithful. Keep note-selection and audio-playback direction
as separate concepts.

### WAV-folder fallback

Use explicit import rules with a preview. For this library, numeric prefixes
can supply MIDI roots after validation against known examples. Elsewhere,
prefixes may be file indices: do not assume they are pitches. Embedded root
metadata and note-name parsing are additional candidates, with conflicts
shown. Confirm octave convention once per import. Recognize velocity/RR suffixes
only with a selected, previewed convention. Missing roots and duplicate roots
without clear layer/variation intent require review.

### Audio and packaging

Inspect source audio separately from export eligibility. The current 48 kHz
validator cannot accept this 44.1 kHz library unchanged. For the first supported
export path, produce stereo-preserving 24-bit/48 kHz copies using a reviewed,
band-limited resampler; pass eligible audio through unchanged. Record conversion
settings and hashes. Preserving 44.1 kHz directly can become an option after a
focused device test, rather than weakening validation without evidence.

Do not normalize samples independently or alter their relative dynamics.
Recalculate trims and loops in frames after resampling, with explicit endpoint
arithmetic and tests for short single-cycle loops, last-frame loops, crossfades
and release behavior. Repairs that move loop points or append frames require a
visible finding and verification. Do not assume a loop algorithm from either
converter is correct simply because it produces a loadable file.

Retain the existing new-destination/no-overwrite contract. Export a captured
draft snapshot to a staging directory, validate all references, then finalize.
Cancellation/failure removes only files created by that job. Detect source
changes during conversion. Package relative paths and deterministic names;
manifest entries include source/output hashes, transformations, compatibility
findings and validation provenance. A successful export never implies hardware
acceptance. Keep machine-specific source paths in the local draft rather than
requiring them to load a portable bundle.

## Architecture and migration

Introduce an instrument draft with an explicit kind and shared assets,
instrument document and import provenance. Keep eight-pad labels in drum-only
metadata and pitched-zone labels in multisample metadata. Avoid indexing
multisamples through `DRUM_PITCHES` or reusing pad positions as MIDI roots.

Migrate existing version-1 kit drafts and existing session `tonverkKit` content
as Drum. Test old sessions, recovery snapshots and undo/redo before switching the
UI. Keep sample audio on disk, not in history. Switching the editor kind must
not discard the other working draft or reinterpret a saved drum document.

Suggested code boundaries:

- Protocol: retain the existing native codec; add a pure SFZ parser/import
  model and mapping analysis module, without filesystem/UI dependencies.
- Core: versioned draft migration, import decisions and stable zone identity.
- App file layer: source resolution, audio inspection/conversion, cancellation
  and portable bundle generation shared by both instrument kinds.
- UI: retain the drum editor; add a multisample keyboard/table panel and shared
  import findings/export controls under the Kit Builder owner in `presets.rs`.
- Session serialization/history: audit every `tonverk_kit` consumer and file
  filter; introduce a new draft version/extension without breaking old files.

Before choosing a resampler or SFZ dependency, inspect existing workspace
dependencies, license and platform support. Do not introduce Java/Python runtime
requirements just to wrap the reviewed converters.

## Delivery sequence and acceptance gates

| Slice | Deliverable | Gate before advancing |
|---|---|---|
| M0: mapping spike | Synthetic `.elmulti` fixtures, SFZ inventory/report and Buzzard conversion outside the UI | All 88 assets resolve; roots 24–111 are correct; sample ends and conversion counts validate; unsupported sound settings are listed |
| M1: shared draft and editor | Kind-aware persistence/import/export, keyboard review, existing native `.elmulti` import | Old drum sessions and bundles round-trip; undo/recovery and unsaved-draft protection pass; no drum behavior regression |
| M2: single SFZ instrument | Import preview, mapping corrections, audio conversion and portable export | Buzzard loads on Multi Player; register, stereo, chromatic coverage and release behavior are checked; native export is captured and compared |
| M3: loops and expressive mappings | Loop metadata, velocity solver and ordered/random alternatives | Synthetic identifiable samples verify boundary notes/velocities, loop sustain/release and variation behavior; one real looped Junos patch passes |
| M4: WAV folders and batch | Previewed filename rules, category-preserving multi-patch conversion, per-patch reports | Same Buzzard mapping from SFZ and configured filenames; scan all 35 presets without silent omissions; representative patches pass hardware acceptance |

M0 may reuse existing working tools as comparisons, but DRS output must stand
on its own tests. Select representative looped/layered cases based on the scan;
do not assume this particular library exercises every supported feature.

Automated coverage should target behavior: SFZ scopes and path syntax; include
rejection/limits; root-octave conflicts; nearest-zone/layer selection; loops after
resampling; missing/ambiguous assets; source mutation; cancellation cleanup;
portable re-import; draft/session migration. Use synthetic PCM with identifiable
regions and stereo channels. Run affected crate tests and workspace checks
required by the change; add UI acceptance for large zone lists and responsive
batch progress. Do not declare hardware playback from a parser test.

Hardware acceptance starts by rechecking device state and the available track.
Use new output folders, copy/verify/eject safely, then load manually. Test low,
middle and high registers plus zone boundaries and chords; compare source and
converted timbre at matched settings/levels. For loops, hold and release notes;
for velocity/variation tests, use spoken or otherwise unambiguous samples.
Capture a native re-export and compare mappings/audio. Record firmware,
settings, observed differences and remaining uncertainties.

Completion means one usable, reviewable Kit Builder workflow with a documented
supported SFZ subset and reproducible hardware evidence. It does not mean every
SFZ sound can be reproduced by a Tonverk mapping file.

## Relationship to the wider roadmap

This proposal extends the historical [Kit Builder plan](KIT-BUILDER-PLAN.md)
and the instrument work in the [Tonverk integration plan](TONVERK-INTEGRATION-PLAN.md).
Saved-project import and export remain independent. See the
[current checkpoint](TONVERK-STATUS.md) for the accepted drum work and
app state to preserve.
