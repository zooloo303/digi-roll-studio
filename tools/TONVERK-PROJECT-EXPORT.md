# Tonverk P5 offline project export

This experiment accepts one complete, local OS 1.5.1 ProjectV19 save, **Decode 33**.
It runs independently of the installed app and running sessions. It offers no
card destination, overwrite, MIDI, transport or general session export.

## December 14 results

The four fresh runs under `local/tonverk-p5-20261214-final-<mode>/` passed.
Each `project/` holds just the exported native files. Use these final runs
for review. Earlier probes include a diagnostic run with a host log path.

| Mode | Files | Reopened logical records | Reimported A01 T1 S3 step 13 |
|---|---:|---|---:|
| `exact` | 8 | All 4,273 match 33. Every file name, size and SHA-256 matches the capture. | VEL 87 |
| `roundtrip` | 9 | All 4,273 match 33 after read-write open and close with zero puts. | VEL 87 |
| `velocity` | 10 | All 4,273 match the independently saved 34 after one put. | VEL 64 |
| `velocity63` | 10 | All 4,273 match DRS P5 V063 after one put. Offline verification only. | VEL 63 |

The writer runs rotated the WAL and MANIFEST, changed CURRENT and added
an OPTIONS file. Each edit also added a small SST. The original SST was
unchanged. The writer reports RocksDB 9.8.4 and the native save reports
10.4.2. Both use Snappy and table format 5.

Only byte 6 (zero-based) of
`/project/data/sequences/00000/data/events/0000000033` changed from
`af` to `81` for VEL 64 or `7e` for VEL 63. Events 25 and 50 share
tick 1440 and survived unchanged.
The [reference pair](../TONVERK-PROJECT-IMPORT-NOTES.md#p5-reference-pair)
does not establish an inverse velocity formula. Different encodings can
display the same velocity. Other edits, layouts, schemas and projects are
outside this trial.

All 41 stored sample paths and five mapping bodies survived. Four mapping
bodies contain visible instrument paths. A stored path may be inactive.
External samples and instruments are absent from the exported folders.
The tool never resolves or opens asset paths. A separate check found
all 41 WAV paths and four candidate instrument paths in the verified
card backup. Their file hashes matched the backup manifest. Mapping
selection, routing behavior and audible results remain unchecked.

## VEL 63 offline comparison

The writer used Decode 33 and the previously measured byte 126 for
this trig. After the export closed and DRS reimported it, the verifier
checked all three local captures of DRS P5 V063 against the pinned
reader receipt. A second comparison reopened disposable copies of
Decode 33, the export and the third V063 capture. The export and V063
had identical logical snapshots. The export contained ten native files
and the compacted hardware reference contained eleven. All 217 other
events and 4,055 non-event records matched the source. The VEL 63
export was transferred to a fresh folder named **DRS P5 Velocity 63**.
The card readback matched all ten exported files and all 4,273 logical
records. The operator paused before the first hardware load.

## Hardware results

On December 14, 2026 the operator tested the first three exports on Tonverk
OS 1.5.1. Each transfer used a fresh project folder. Each Save As used
another new name. After ejection and return to normal mode, the operator
explicitly loaded the two writer resaves in succession.

| Trial | Initial load on A01 | Hardware Save As and recapture | Separate reload |
|---|---|---|---|
| Exact copy C | No warnings | All 4,273 records identical to Decode 33 | Unchecked |
| Zero-edit writer | T1 S3 step 13 showed VEL 87 | Only the selected T1 subtrack changed | VEL 87 |
| Single velocity edit | Same trig showed VEL 64 | Only the selected T1 subtrack differed from Decode 34 | VEL 64 |

In both writer trials the operator inspected S3, S2 and S5 in that order.
S2 and S5 both displayed the default 100. The only change relative to
each transferred snapshot was `/project/data/ui_settings/data/subtracks/00000`
from `02` to `04`, consistent with finishing on S5. Comparing the two
hardware resaves directly eliminates this shared UI change. Only byte 6
of event 33 differs. All 217 other events and all unrelated records match.

The first exact-copy Save As had inconsistent USB reads. A locked SD
reader produced a checksum-valid capture with all events intact. The
discrepancy did not recur in the final trials with Spotlight indexing
disabled on the Tonverk volume. Its cause remains unresolved. Keep the
two original captures separate. Compare every file and reopen a
disposable local copy with checksums enabled before accepting a result.

This evidence covers a single source project, one OS version and one
measured edit. The CLI receipts describe offline runs only. Separate
hardware evidence is in the private `local/tonverk-p5-card-20261214/SESSION.md`.

## Reproduce privately

Use the [pinned reader environment](TONVERK-PROJECT-READER.md#extract-from-a-copied-project)
and a checkout with Cargo dependencies cached. The December runs used the
existing interpreter below. Each suffix must be new. The only accepted
destinations are new siblings of the archive under the checkout's ignored
`local/` directory.

```sh
PYTHON=local/tonverk-project-import-20261211/reader-venv/bin/python
"$PYTHON" -IB tools/tonverk_export.py exact trial-copy
"$PYTHON" -IB tools/tonverk_export.py roundtrip trial-zero
"$PYTHON" -IB tools/tonverk_export.py velocity trial-edit
"$PYTHON" -IB tools/tonverk_export.py velocity63 trial-edit-63
```

1. [The bridge](tonverk_export.py) pins the receipt and snapshot hashes in
   `local/tonverk-p2-validation-20261212/33-c3-s1/`. It hashes every native
   file before and after export and verifies the complete copy. The reader
   opens only a disposable copy. No database library opens either archive.
2. [The DRS helper](../crates/core/examples/tonverk_p5.rs) imports the
   reader output into a fresh session, applies the selected edit, saves and
   reopens format 3 in memory. [The planner](../crates/core/src/tonverk_export.rs)
   checks lane, step, pitch, event, group, tick, modifiers and raw velocity.
   Restoring one velocity must reproduce the entire original session. Unknown
   records stay embedded. No other session fields are written to RocksDB.
3. Writer modes use a private staging copy. The writer checks the full
   original event immediately before the optional put, flushes the edit and
   closes. Only native files are copied out. The isolated reader reopens a
   disposable copy of the result. Every key and value is compared and DRS
   reimports the output. Only then does the verifier read the reference
   receipt and snapshot from `34-c3-s13/` for 64 or the private Test 12
   `velocity-map-12/` captures for 63.
4. Require a successful exit and `verified.json`. Failed runs can leave
   partial output. Never reuse a run directory. The receipt includes file
   hashes, physical differences, changed keys and the verified velocity.
   `baseline.json`, `records.json`, `dependencies.json` and writer logs are
   private evidence outside the project. Keep the entire run out of Git.

Synthetic checks require no hardware or private data.

```sh
cargo test --offline -p digi_core --test all tonverk_export
python3 -B -m unittest discover -s tools -p 'test_tonverk*.py'
```

## Hardware gate

First recheck the active project with the operator. Preserve unsaved work
and agree on a new disposable destination before any transfer. Recheck
the export against its receipt and confirm the destination is unused.
Start with the exact copy. The zero-edit writer run isolates container
compatibility before the velocity edit. For each approved trial, inspect
the target and its neighbors, other patterns, kits, routing and assets.
Save under another fresh name, recapture and compare all logical records,
including opaque values. Explain any device-generated differences before
expanding scope. Follow the [write acceptance criteria](../TONVERK-INTEGRATION-PLAN.md#9-verification-and-write-acceptance).
