# v0.7.0 release checks

**Feature freeze in effect.** Limit edits to bug fixes, tests, packaging and documentation. The [release notes](RELEASE-NOTES-0.7.0.md) define the scope. Native Tonverk project writing stays disabled. Live project transfer, automatic assignment and a standalone catalog scanner remain outside this release.

## Review on 23 December 2026

The review covered high-risk changes since v0.6.1, with particular attention to session history and persistence, transport updates, MIDI allocations, mixer safety, native project reads and USB export destinations. The local candidate is `codex/tonverk-multi-player` at `250bbf5` plus the working tree changes. Record the final commit before rehearsing the release.

| Finding | Fix and regression coverage |
| --- | --- |
| Importing into a clean session could leave it eligible to close without saving. Scenes depended on the Song panel being visible. | The app owns the modal and marks a successful apply dirty. An egui click test checks the close guard, pending autosave, one undo entry and the engine's first imported scene and row with Song mode already active. |
| Unplugging a card between scans could leave an instrument export confirmation open for a replacement card. | Cancel on loss of the selected disk. Simulated scans cover direct replacement and an empty scan between cards. |
| A fresh session could reject a song after its first bank. Existing song rows were missing from capacity checks. | Allocate free project slots per device after deduplication. Grow banks only on confirmation. Test occupied slots, overwrite, later starts, multiple devices, row limits, history and round trips. |
| The importer could lose chord overflow, discard a late onset or target a Tonverk bus by name. | Validate split targets, restrict note destinations, clamp the final onset before applying polyphony and retain the later duplicate hit. |

## Local results

| Check | Result |
| --- | --- |
| `cargo test --offline --locked --workspace --quiet` | 2,516 passed. The 17 optional tests ran separately. |
| Optional app library and integration tests | 17 passed. Included saved projects, pitch edits, backup instruments, offline export comparisons, five rendered previews and 66,978 WAV files checked with zero errors. |
| Python Tonverk snapshot and export tests | 19 passed. |
| `cargo clippy --offline --locked --workspace --all-targets -- -D warnings` and `git diff --check v0.6.1` | Passed. |
| DT2 MIDI report originally shown as 154 bars, starting with 16 blank slots | 8, 4 and 2 bars produced 19, 37 and 67 unique patterns. At 1 bar, the preview correctly refused 147 rows. At 8 bars, undo, redo and reopen preserved 2,290 notes with the crashes on separate tracks. Combining them reported two merged hits. |
| Apple Silicon release build and DMG | Bundle version 0.7.0. Verified the ad-hoc signature, reader self-test and executable inside the mounted image. |
| Packaged native reader with Python absent from its search path | All 185,759 records matched across 44 archived saves and five backup projects. The source file hashes stayed unchanged. |

The local test image is in `dist/rc-0.7.0-1/`. Its SHA-256 is `0aaf0277dc57f3e36a5556373fd0f2e3531dcd19d7bd8c71570cdb23ddc04955a`. This identifies only the local build.

## Tonverk hardware acceptance

- [x] Test 1 passed by operator report. Setup showed the expected Tonverk connection, clock setting and note track availability.
- [x] Test 2 passed by operator report. All eight tracks played in order with no issues reported.
- [x] Test 3A passed by operator report. The 256-step loop, page following and final T2 hit before the return to T1 worked as expected in `local/tonverk-rc-0.7.0/03-Loop-256.json`.
- [x] Test 3B passed by operator report. Recording into the second half of the T3 loop, playback, undo and redo worked as expected.
- [x] Test 4A–4C passed by operator report. All eight Subtracks played on T8. Row mute and solo, live step editing, velocity changes and undo worked as expected.
- [x] Test 5 passed by operator report. USB detection, preview and import worked. In RC4 the A02 snare played on 5, 13, 21 and 29 with FILL off, on every step with FILL on, and returned to the four hits when switched off. Separate velocity and neighbour behaviour checks remain outside this result.
- [x] Test 6A. RC4 reported Export verified for `local/tonverk-rc-0.7.0/06-T8-Kit-Transfer.json` sent to `DRS-RC4-Kit06`. Independent USB disk readback matched the session mapping and all 48 source WAVs byte for byte. Each of the eight zones has two velocity layers (32 and 112) with three Forward samples per layer. The 49 additional `._` files were macOS AppleDouble metadata. Local evidence is in `local/tonverk-rc-0.7.0/test6/readback-verification.json`.
- [x] Test 6B passed by operator report. All eight low/high pairs played as expected on T8 with the exported kit. The offline scheduler verified 16 notes on MIDI channel 8 at velocities 32 and 112 with clock output off.
- [x] Test 7A. RC4 reported Export verified for `local/tonverk-rc-0.7.0/07-T7-Multi-Transfer.json` sent to `DRS-RC4-Multi07`. Independent USB disk readback matched the offline export byte for byte. The mapping matched the session at all 88 roots (MIDI 24–111), and all 88 stereo 24-bit 48 kHz WAVs matched their sources. The 89 additional `._` files were macOS AppleDouble metadata. Local evidence is in `local/tonverk-rc-0.7.0/test7/readback-verification.json`.
- [x] Test 7B passed by operator report. All 13 notes played as expected on T7 with the exported Multi Player instrument.
- [x] Test 8 passed. After both transfers, all 17 files in `User/Projects/Z-DnB-TV-1` matched the Test 5 backup by SHA-256 on two read-only disk passes and in the local copy. The packaged RC4 reader ran on the local copy. Its 4,700-record snapshot matched all three Test 5 references byte for byte, with no added, missing or changed records. Local evidence is in `local/tonverk-rc-0.7.0/test8/file-verification.json` and `record-verification.json`.

Test 7 offline rehearsal passed. The local export and reimport preserved all 88 Buzzard WAVs at their assigned roots. The scheduler emitted MIDI 60–72 on channel 7 at velocity 80 with output clock disabled.

## Test 5 investigation, 24 December

The second Mac test build is superseded. Its manual Subtrack shift has been removed. Moving complete rows could leave S1 empty and assign the wrong pitches to a working kit.

- The operator confirmed that the single-pattern template imported correctly and the three-pattern project failed repeatedly. The latter's saved project and recovery session have identical source records (4,700). Repeating imports in both orders and reopening the session preserved the row, pitch, position and event identity of all 210 Subtrack notes in the three-pattern project. This checks consistency only.
- In both projects A01 T1 references sequence 0. The template uses mapping 1. The failing project uses mapping 0. Its embedded kick and snare match the standalone kit at MIDI 60 and 62. At T1, the two plain MIDI 62 events are accompanied by 14 more with the same unverified modifier. DRS plays them as ordinary notes. The template has no T1 event modifiers. The preview now identifies the affected rows. The 25 December captures below identify this modifier.
- The reader also recognises two previously skipped track layouts and all eight trigger pitches in the supported pitch modifier. Newly recognised flagged tracks start muted pending confirmation of their settings. This recovers 18 events outside T1 and accounts for all 217 events across the three patterns. 100 velocities remain placeholders.
- The first controlled copy removed only MIDI 60 at tick 0 from sequence 16. The note, its tick list and two UI selections account for the four changed records. Through the importer, only A02 T1 S1 step 1 changed. The original 4,700 records were unchanged. Both saves have master pattern ID 1 (A02), while the screenshot shows A01. T1 has the same first page in both patterns before the edit. This difference alone cannot explain the reported rows.
- When the destination already has patterns, reserve exact slot matches before placing displaced sources. The preview and result show the saved pattern's destination and current scene slot. The scene remains unchanged. Validate the saved selection against the master track, never infer it from the first pattern.

## Third Mac test build

The local build in `dist/rc-0.7.0-3/` has no manual row shift. The workspace suite passed 2,520 tests. All four optional app integration tests passed separately. The focused Tonverk run passed 172 tests. Clippy passed on protocol, core and app with all targets and warnings denied. Offline scheduling from recovery matched the 178 T1 notes across all three patterns by output, channel, pitch and grid step. The ad-hoc signature, mounted DMG and reader self-check passed. The bundled reader reproduced the template, original and kick-edit snapshots byte for byte. The DMG SHA-256 is `fd5c137c222e17a6befec3aea503b54545e252e19e333677bcbc224acc952d44`.

## Fourth Mac test build, 25 December

Workspace tests passed with 2,525 successes and 17 ignored. All four optional app integration tests passed separately, including the 44 archived saves. Workspace Clippy passed with warnings denied.

The two DRS-COND hardware saves verified per-event Subtrack conditions, Single Player group conditions and inverted 2:4. The [capture notes](TONVERK-PROJECT-IMPORT-NOTES.md#25-december-2026--trig-conditions-and-fills) describe the records and remaining limitations. The bundled reader reproduced the template, both controlled captures and both DnB projects byte for byte. The Apple Silicon app and mounted DMG passed signature checks. The image in `dist/rc-0.7.0-4/` has SHA-256 `e97dfedae0573aca3f605948f9e97cd09c24a16e0715a6e58256c2ad0b61ef8a`.

- Across both DnB saves, the offline scheduler reproduced the expected T1 rows over nine loops per pattern, including the S6 1:8 trig. Each save has 70 FILL notes and three ratio notes. The template has neither. The earlier velocity placeholders remain.
- For the hardware retest use `local/tonverk-rc-0.7.0/05-Z-DnB-TV-1-FILL.json` and the matching hardware kit with Tonverk transport stopped. This isolated session uses the existing Tonverk ports, 170 BPM, T1 solo, no outgoing clock. It starts on A02. Select T1 S2 and compare two passes. With FILL off expect 5, 13, 21 and 29. With FILL on expect every step. Switch FILL off to restore the four hits. The grid retains all 32 notes.
- A fresh import or a new import from the embedded source is needed to populate the condition fields in older sessions. Existing session edits are preserved.

## Session compatibility and recovery, 25 December

The Apple Silicon tests used separate copies of the packaged apps with a test bundle ID, a new ad-hoc signature and an isolated home directory. The original sessions and release bundles retained their contents. The hardware tests above predate the RC5 session fixes.

- RC4 opened, saved copies and reopened a two-device session generated by the tagged v0.6.1 core, the Test 5 import and the Test 7 Multi Player draft. The Digitone II rebound by name to its current ports. The unavailable Digitakt II lost its bindings with a visible warning and retained its patterns. All other legacy data matched. The v0.6.1 reader reopened the format 1 copy and refused the two Tonverk sessions.
- The isolated app wrote the Test 7 mute edit after Undo and Redo. Terminating that process left the saved file unchanged. Relaunching restored the edit as unsaved work on the correct file. RC5 recovered the same snapshot, preserved the mute through Keep working, and wrote an exact byte match on Save and close. The recovery directory was then empty.
- RC4 Open could silently replace unsaved work, and the macOS Quit menu bypassed the close guard. RC5 showed the appropriate choices for both Open and Command-Q. Regression tests also cover cancelled and failed saves, cancelled and failed opens, and closing with an unanswered recovery offer. Dock Quit and operating system shutdown were not exercised.
- The RC5 session panel passed automated copy, reopen, routing, undo, redo, recovery, cancel and discard checks on formats 1–4. The format 2 test used the Test 6 kit on a flat track session. All 60 focused tests passed. The full workspace passed 2,528 tests with 17 ignored when run with CoreMIDI access. Workspace Clippy passed with warnings denied. Evidence is under `local/tonverk-rc-0.7.0/compat/`.
- Local Apple Silicon RC5 is in `dist/rc-0.7.0-5/`. The packaging script verified the app signature, the reader and the signature inside the DMG. SHA-256 is `ec8393485014e0bd03099ce4360780d9ed20d522c928371931f56c44354f6125`.

## Existing devices

Physical testing for this release is limited to Digitone II and Analog Four. The operator no longer has a Digitakt II and has no Syntakt. Record both as unverified on hardware for v0.7.0.

- [x] Test 9A. The RC5 mixer reader took two identical snapshots over the dedicated Digitone II USB ports. OS 1.12, A01, 16 tracks, no warnings. T1 BASIC NOISE SWP had level 60, centre pan, pattern mute on and global mute off.
- [x] Test 9B. Operator confirmed the Digitone II Mix display, all 16 tracks and the A01 T1 baseline.
- [x] Test 9C. Operator confirmed the DN2 T1 level test and restoration to 60. Two independent USB reads agreed after the test. All 16 DN2 tracks matched the A01 baseline, including T1 centre pan (64), pattern mute on and global mute off. All four A4 tracks also matched. See `pre-9c.log` and `post-9c.log`.
- [x] Test 9D. Operator confirmed the DN2 pan, pattern mute and global mute checks. Two fresh USB reads agreed. `post-9d.log` matched `pre-9c.log` and `post-9c.log` byte for byte across all 16 DN2 and four A4 tracks. A01 T1 was back at level 60, centre pan, pattern mute on and global mute off.
- [x] Test 9E. Operator confirmed the stale DN2 edit was refused and T1 was restored to level 60 after refreshing. Two fresh USB reads agreed. `post-9e.log` matched `pre-9c.log` and `post-9d.log` byte for byte across all 16 DN2 and four A4 tracks.
- [x] Test 10A. Two Analog Four USB reads also matched. OS 1.56, A01, four audio tracks. T1 MR NASTY SYN had level 49, centre pan and track mute off. The initial helper flagged the standard FX/CV limitation for review. No other warnings appeared.
- [x] Test 10B. Operator confirmed the Analog Four A01 Mix display and receive settings (T1–T4 channels 12–15, Auto 11, FX 9, Performance 10, CV off, CC/NRPN receive and USB input).
- [x] Test 10C passed on RC6. Operator confirmed both A4 T1 level and pan adjustments verified without warnings. Two independent USB reads agreed. `post-10c.log` matched `pre-10c.log` across all four A4 and 16 DN2 tracks. A01 T1 ended at level 49 and centre pan, with only T2 muted on the A4.
- [x] Test 10D passed on RC6. Operator confirmed T1 sequencer mute and unmute while T2 remained muted. Two fresh USB reads agreed. `post-10d.log` matched both 10C logs byte for byte. A4 A01 T1 was unmuted at level 49 and centre pan. Only T2 was muted.
- [x] Test 10E passed on RC6. The operator confirmed the A4 refused the stale edit, then verified restoration to 49. Two fresh reads of each device agreed. `post-10e.log` matched both `post-10d.log` and `pre-9c.log` byte for byte, covering all four A4 and 16 DN2 mixer tracks. Only A4 T2 was muted.

These initial reads made no edits. Take a fresh baseline before each hardware edit. Evidence is in `local/tonverk-rc-0.7.0/mixer/`.

- Syntakt automated coverage includes simulated global mute writes and readback, stale-state refusal, and read-only control checks.
- Digitakt II automated coverage includes the scheduler test `dt2_song_crosses_from_a16_to_b01_and_loops_after_reopen`. It checks note timing and pattern selection across A16 → B01 → A16 after saving and reopening a two-row song.

## Test 10C investigation

RC5 reported inconsistent replies during automatic verification. Two independent reads showed T1 level 49 and pan R16 (80). All other displayed values matched the baseline. The operator approved one return to centre. The captured run sent one CC10 value 64 on channel 12. Automatic verification succeeded on that run. Three more reads matched the expected state. Kit byte 156 alone changed, all pattern bytes matched and all six mute bits stayed fixed. The initial disagreement was not captured, so its exact cause is unknown.

RC6 allows one extra read after an A4 edit if the replies disagree or the complete snapshot still equals the pre-edit state. No extra control message is sent. Manual reads and preflight checks remain strict. A persistent mismatch still fails verification. Evidence is under `local/tonverk-rc-0.7.0/mixer/` in `10c-investigation.log`, `10c-pan-timing.log` and `10c-pan-once/`.

Offline replay of the captured change passed with zero, one and two simulated delayed kit replies. Each used one simulated CC and matched the complete expected result. All 28 mixer tests passed. The workspace passed 2,533 tests with 17 ignored. Workspace Clippy passed with warnings denied. The local Apple Silicon build in `dist/rc-0.7.0-6/` passed the app signature, Tonverk reader and mounted image checks. DMG SHA-256 is `c3f4957d3d50e4bb986b477e020f424a2fe445012db7c94eeeb8d45e2cdeabea`.

## RC6 review on 26 December 2026

Reviewed the candidate at `250bbf5` including working tree changes against `origin/master` at `0785d03`. The existing offline workspace suite passed again with 2,533 passed and 17 ignored. Clippy passed with warnings denied. Four additional checks failed across three MIDI cases. The relevant MIDI behaviours also exist on master. The Windows finding comes from code inspection.

The original support file, displayed as 154 bars in RC6, passed again on a fresh virtual DT2. At eight bars per pattern with the drum pitches separated, the importer expanded 16 slots to 32, used 19 patterns and retained all 2,290 notes after undo, redo and reopen. Four and two bars used 37 and 67 patterns respectively. One bar correctly reported 147 rows against the 99-row limit. Local evidence is in `local/tonverk-rc-0.7.0/review/` under `long_song.log`, `repro.log`, `workspace.log` and `clippy.log`.

| Priority | Finding | Required regression check |
| --- | --- | --- |
| High | [MIDI slot selection](crates/core/src/midi_import.rs#L649) treats a configured pattern without notes, locks or source data as blank. With overwrite off, the importer replaced A01 named Intro, channel 12 and swing 63 with channel 1 and swing 50. The preview listed zero replacements. | Compare against the model's untouched slot defaults for both allocation and reporting. Verify A01 survives and A02 is used. Enabling overwrite must list A01. |
| High | [Imported rows](crates/core/src/midi_import.rs#L341) inherit the [longest scene cycle](crates/engine/src/scheduler.rs#L168), including devices outside the mapping. At 120 BPM after reopen, the first hit of row two arrived at 32 seconds instead of 2 with an unmapped 256-step Tonverk. A 3/4 bar against default 16-step tracks lasted 2 seconds instead of 1.5. Matched 4/4 lengths passed. | Derive imported row duration from the segment when the scene cycle differs. Verify the next note-on time after reopening, with and without repeats. Preserve manually authored rows. |
| Medium | [Merged part overflow](crates/core/src/midi_import.rs#L861) uses the last part's policy. A five-note chord split to T2 and a later melody mapped to T1 placed five of six notes. Reversing the parts placed all six. | Use one consistent split policy per destination or reject conflicting choices in preview. Check both orders and the split track's contents. |
| Medium | [Windows Tonverk disk identification](crates/app/src/ui/tonverk_disk/mod.rs#L78) compares only the drive root. If a different valid disk takes the same letter between checks, the existing confirmation can authorize a new folder on the replacement disk. The existing test uses different paths. | Bind confirmation and export to volume identity. Simulate two identities on the same drive letter and verify cancellation before folder creation. Check on Windows when available. |

## RC7 verification on 26 December 2026

All four RC6 review findings are addressed in the local candidate. The five original review checks now pass. The focused suite passed 62 checks with three opt-in tests skipped. The full offline workspace passed 2,537 tests with zero failures and 17 ignored. Clippy passed across the workspace and all targets with warnings denied.

- The MIDI importer shares the Tonverk importer's check for untouched slots. The tested A01 kept its name, channel 12 and swing 63. Import chose A02. Separate name, channel, swing, mute and length edits also appeared in the overwrite preview.
- After save and reopen, the next row started at 2 seconds in 4/4 with an unmapped 256-step Tonverk, and at 1.5 seconds in 3/4 at 120 BPM. Permanent tests also check repeated bars, half and double speeds, and an existing row with a manual length.
- Both merged part orders kept all six notes and put the excess note on T2. Incompatible split choices stop at preview. The original support MIDI again produced 19 patterns at eight bars, with 2,290 notes after undo, redo and reopen. The one-bar option still reported 147 rows against the limit of 99.
- A simulated volume replacement at one path revoked the open confirmation. Both instrument types refused a stale volume before creating the destination. The Windows volume lookup alone passed a cross-target check against the pinned Windows bindings. Physical Windows disk swaps remain untested.
- Session formats 1–4 passed local open, save copy, reopen, undo, redo and crash recovery checks. The A4 replay passed with zero, one and two delayed kit replies and exactly one simulated CC per run. No new hardware edits were made.
- Both RC6 and RC7 rejected the known damaged USB capture of DRS P5 Copy R1. The separate opt-in disk test passed all five projects in the verified SD-reader backup. The packaged RC7 reader matched all 4,700 records of the Test 8 Z-DnB-TV-1 snapshot byte for byte.
- The ad-hoc signed Apple Silicon package passed the reader self-check, signature verification and mounted DMG executable comparison. The local image is `dist/rc-0.7.0-7/Digi-Roll-Studio-0.7.0-macOS-AppleSilicon.dmg`. SHA-256 is `a3b7d2303802509af2d2a129db7e9602029989bdad70ef8a6a61787ab958a58f`.

Local logs are under `local/tonverk-rc-0.7.0/rc7/`. The final suite log is `workspace-final.log`. The original hardware acceptance results above belong to earlier candidates.

## RC7 smoke test

- [x] 11A passed by operator report. RC7 started normally and connected the Digitone II, Analog Four and Tonverk.
- [x] 11B passed. The operator confirmed open, edit, save and reopen. The saved format 3 copy retained 170 BPM and A02 with T1 solo off. The DN2 and A4 were added on A01 across all three scenes. All other fields matched the original, including the embedded Tonverk records, routing and 28 FILL plus four plain S2 hits.
- [x] 11C passed by operator report. On A02 T1, S2 returned to the four plain hits after FILL played all 32 steps. Full drum playback also passed.
- [x] 11D import and save passed. The saved session matched the expected data apart from the selected first imported scene and generated note IDs. A15 KEEP retained swing 63. A16 and B01 held five notes on T1 and one on T2 each. Both song rows were 16 steps despite the 256-step TV pattern. The operator skipped the overwrite toggle. A separate headless UI click test showed the A15 KEEP warning on enable and cleared it on disable. Evidence is in `rc7/11d-verify.log` and `rc7/smoke/11D-verification.log`.
- [x] 11E passed. Both RC7 mixer views worked by operator report. Two independent USB reads per device agreed. The 20-track report in `rc7/smoke/post-11e.log` matched `mixer/post-10e.log` byte for byte. At A01, DN2 T1 was at level 60 and A4 T1 at 49, both centred. Only the expected A4 FX/CV limitation was reported.
- [x] 11F-A passed. The operator confirmed Command-Q showed the close guard and Keep working retained Solo. The recovery snapshot differed from the saved 11D session only in DN2 A16 T1 Solo, now on. Its origin matched the session path. The saved file matched the pre-test backup byte for byte. Both recovery files were copied separately to `rc7/11F-recovery-backup/`.
- [x] 11F-B passed. The operator confirmed recovery after Force Quit and relaunch, with DN2 A16 T1 still soloed. Before saving, the session file matched the 11F baseline byte for byte. Both recovery files matched the pre-quit backups, including the original file path, Solo edit and two song rows.
- [x] 11F-C. The operator confirmed a clean relaunch without a recovery offer, DN2 A16 T1 still soloed and both song rows intact. The recovery directory was empty. The saved file matched the snapshot except for `currentScene`, which changed from 1 (11D-Test 1) to 0 (Scene 1). The RC7 test files remain unchanged for comparison.

## RC8 follow-up to 11D and 11F

- [x] The MIDI file header and the single-track bar chooser now use a shared grid that excludes a start exactly at the final tick. A partial final bar counts. A later meter change preserves all intervening bars. The single-bar option reads **1 bar**. The 11D file ends at tick 768 with bar starts at 0 and 384. The rendered dialog showed two bars, two patterns, two rows and 12 notes with the same A15 protection.
- [x] The original DT2 support file ends at tick 293,760 at 480 ticks per quarter. It has 153 bars in 4/4. The earlier count included an empty 154th bar. At eight bars per pattern, 19 patterns and all 2,290 notes survived undo, redo and reopen.
- [x] The 11F snapshot reproduced the active scene reset in an isolated engine. With the fix, opening or recovering a stopped session in pattern mode restores the file's active scene. Ordinary edits, running playback and Song mode continue to follow the transport. The test used a copy of the 11F snapshot and a simulated MIDI output.

The isolated 11F replay clicked **Save and close**. The resulting file matched the recovery backup byte for byte and the recovery folder cleared. The full suite passed 2,542 tests, with zero failures and 17 ignored. Workspace Clippy passed with warnings denied. The Apple Silicon build in `dist/rc-0.7.0-8/` passed signature, reader and mounted-image checks. The packaged reader matched all 4,700 records in the Test 8 copy. DMG SHA-256 is `bbc08644d3bfe771abe221c2d33d7161a28e79fc88006964f96f8a6c61661ff6`.

- [x] 12A passed on RC8. The operator confirmed that opening the recovered session copy while stopped in pattern mode restored **11D-Test 1** with DN2 A16 T1 soloed and both song rows intact.
- [x] 12B passed on RC8. The operator confirmed that the **11D-Test.mid** import preview showed 120 BPM, 4/4, two bars and the **1 bar** option.

Evidence is in `local/tonverk-rc-0.7.0/rc8/`. The `smoke/` folder contains the disposable session copy and two-bar MIDI fixture used for these checks.

## RC8 packaging rehearsal

[GitHub Actions run 52002127525](https://github.com/zooloo303/digi-roll-studio/actions/runs/52002127525) built [2e08295](https://github.com/zooloo303/digi-roll-studio/commit/2e0829543fd5694f6d16e842342dd1ab6eec8673) on 26 December 2026. All four jobs passed the built-in reader check and uploaded one package each. The manual branch run skipped the draft release.

| Download | Workspace tests | Package verification |
| --- | --- | --- |
| macOS Apple Silicon | 2,542 passed | Mounted the CI DMG read-only. Verified arm64, version 0.7.0 and ad-hoc signature. The reader matched the Test 8 snapshot byte for byte across all 4,700 records. |
| Windows x64 | 2,540 passed | The runner checked the reader before packaging. Verified the downloaded Inno Setup executable and 0.7.0 version resource. |
| Portable Linux x86_64 | 2,542 passed | Verified the ELF binary, glibc ceiling of 2.35, shell script syntax, desktop entry, icon, licence and credits. |
| Arch Linux x86_64 | Separate package build | Verified the ELF binary, 0.7.0-1 metadata, ALSA dependency, desktop entry, icon, licence and credits. |

Each workspace run had zero failures and 17 ignored tests. Two symlink tests compile only on Unix. All four ZIPs matched the SHA-256 digests from GitHub. The extracted packages and `SHA256SUMS` are in `dist/rehearsal-0.7.0-52002127525/`. Local evidence is in `local/tonverk-rc-0.7.0/rc8/rehearsal/`. These checksums apply to the rehearsal downloads only.

The Windows installer and Linux packages still need interactive launch checks. The rehearsed Linux downloads omitted Syntakt and Tonverk from their descriptions. GitHub warned that checkout and upload-artifact v4 target Node.js 20 and ran them under Node.js 24.

## Release housekeeping

The Linux desktop entry and Arch package description now list all five devices. GLib parsed the desktop entry, its comment matched the Bash package description, and both packaging destinations were checked in temporary staging folders. The Arch version stamp resolved to 0.7.0. The README and release notes match the workspace version. Local links, headings and Markdown table structure passed validation. No application code changed after the RC8 rehearsal.

## Final packaging checks

The [first packaging run](https://github.com/zooloo303/digi-roll-studio/actions/runs/52012303469) stopped in the macOS transport test. The test sampled MIDI output 20 ms after requesting an asynchronous Stop. With a simulated 45 ms note-off delay, that sample reported a sounding note while the transport was still running. The note was released when Stop completed without another command.

The revised test waits for a playing frame and a completed Stop on each of 12 passes. A separate synchronous test covers the queued note-off directly. Both passed, including the repeated stop test with the delayed sink. Local workspace tests passed 2,543 with zero failures and 17 ignored. Clippy passed with warnings denied. Only tests and documentation changed.

## Before publication

- [x] Apple Silicon session compatibility and recovery passed on an isolated profile. See the RC4 and RC5 checks above.
- [x] Tonverk hardware acceptance on Apple Silicon macOS passed across Tests 1–8 above. Both exported instruments played as expected and the original saved project was unchanged.
- [x] DN2 and A4 mixer checks passed, including stale-state protection and restoration. The release notes record DT2 and Syntakt hardware coverage limits.
- [x] Review the RC6 candidate against master, including the local fixes. Findings are listed above.
- [x] Resolve the four RC6 findings and rerun the regression checks.
- [x] Include the new `crates/protocol/tests/fixtures/tonverk-v19-trig-conditions.json` fixture referenced by three test suites in the release commit.
- [x] Run the [untagged four-platform rehearsal](packaging/README.md#cutting-a-release) on RC8. All four packages passed on `2e08295`. Repeat the affected checks if the release inputs change.
- [x] Update the device descriptions in `packaging/linux/digi-roll-studio.desktop` and `packaging/linux/PKGBUILD` before the final build.
- [x] Finalise the [release notes](RELEASE-NOTES-0.7.0.md) and [README](README.md) version entry.
- [ ] Launch each package and check the built-in reader with a copied project. Test USB Disk Mode on Windows and Linux where available and record any untested hardware combinations. Check preview behaviour with and without the external player.
- [ ] Verify the tag matches the workspace version. Review all four final downloads, including the desktop entry in both Linux packages and `.PKGINFO` in the Arch package.
- [ ] Replace the workflow-generated draft text with the [v0.7.0 release notes](RELEASE-NOTES-0.7.0.md) before publishing.

The automated checks used saved captures, temporary directories and simulated outputs. They do not establish how the new build sounds on a physical device.
