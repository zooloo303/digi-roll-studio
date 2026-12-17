#!/usr/bin/env python3
"""Offline OS 1.5.1 / ProjectV19 experiment. Only pinned local saves.

Each invocation reserves a fresh private directory under local/. No arbitrary
input paths, record patches, replacements, hardware access or asset lookup.
"""
import argparse
from dataclasses import dataclass
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

# Also usable under python -IB, without adding the working directory.
if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))
from tonverk_snapshot import inventory, read_snapshot, validate_source

ROOT = Path(__file__).resolve().parents[1]
LOCAL = ROOT / "local"
ARCHIVE = LOCAL / "tonverk-p2-validation-20261212"
SOURCE = ARCHIVE / "33-c3-s1"
REFERENCE = ARCHIVE / "34-c3-s13"
V063 = LOCAL / "tonverk-p5-card-20261214" / "usb-baseline" / "velocity-map-12"
V063_NAME = "DRS P5 V063"
V063_RECEIPT = "01e37b72cbb3b07e8d788b0a7482f3da2bfc238d587a764331ab08255644141f"
# Pin the original receipts (including all file hashes) and extracted records
# independently. Never use the absolute device or destination paths in receipts.
SOURCE_HASHES = (
    "0f3b150fed8479ca7c8197b9f0608b4488473628212180bc27649f08db8252ce",
    "3a43b568c30107bff5daccc765562da41feaa7dbc8e14544d7b9a87fbf889d30",
)
REFERENCE_HASHES = (
    "4c2653c90047b406c8bf75cc55351733eb27d1dc08472301dbb012f1748cdb45",
    "e12411c82c2f76b0c5cc0a89ccf1acb9a28d81c716e14bcd33914adced8ed0c8",
)
ORIGINAL = bytes.fromhex("020200014001af010ca00b")
S5_SOURCE = ARCHIVE / "35-c5-s3"
S5_REFERENCE = ARCHIVE / "36-c5-s11"
S5_SOURCE_HASHES = (
    "4333a5307f87dbaa09e1bb11e7466f9501fbf33cae24151fd422e08c29015c36",
    "b003a5e0c09e3c7a63558c33767b93a21a1ecea245fad73ff4533505e9ac6b5a",
)
S5_REFERENCE_HASHES = (
    "7e217c14eb6f06ffe846f4f6fbfbbe8109bcef7ec9f0d48415b291156a5c78cf",
    "1d992b8b72a90d4c557007eeb7d44848611d2f0b50153bab867aeb9e62f6bcae",
)


ZERO_R1 = V063.parent / "save-zero-09"
ZERO_HASHES = (
    "5e1406f93cd77b9b7c7d4f7e1a4e6d587b17ce466fb19f79ced9f75ff1d1a911",
    "a25906fe7394ddcb479114bc34ca1e16bcd5c06c763eb5fabe420580244d1e4f",
)


@dataclass(frozen=True)
class Target:
    event: int
    tick: int
    original: bytes
    velocity: int
    to: int
    raw: int

    @property
    def key(self):
        return f"/project/data/sequences/00000/data/events/{self.event:010d}"

    @property
    def replacement(self):
        return self.original[:6] + bytes([self.raw]) + self.original[7:]

    @property
    def change(self):
        return {
            "sequence": 0, "event": self.event, "tick": self.tick,
            "from": self.velocity, "to": self.to,
            "raw_before": self.original[6], "raw_after": self.raw,
        }


@dataclass(frozen=True)
class Trial:
    source: Path
    hashes: tuple
    inspect: str
    targets: tuple


S3 = Target(33, 1440, ORIGINAL, 87, 64, 129)
KEY = S3.key
S5_STEP3 = Target(43, 240, bytes.fromhex("020200014301ae0102f001"), 87, 64, 129)
S5 = Target(45, 1200, bytes.fromhex("020200014301b1010ab009"), 88, 64, 128)
BASE = Trial(SOURCE, SOURCE_HASHES, "inspect", (S3,))
TRIALS = {
    "exact": BASE,
    "roundtrip": BASE,
    "velocity": BASE,
    "velocity63": Trial(SOURCE, SOURCE_HASHES, "inspect", (Target(33, 1440, ORIGINAL, 87, 63, 126),)),
    "s5-64": Trial(S5_SOURCE, S5_SOURCE_HASHES, "inspect-s5", (S5,)),
    "multi-64": Trial(ZERO_R1, ZERO_HASHES, "inspect-multi", (S3, S5_STEP3, S5)),
}
MODES = tuple(TRIALS)
COPY_MODES = ("exact", "roundtrip")


def trial_for(mode):
    if mode not in TRIALS:
        raise ValueError("Unsupported edit")
    return TRIALS[mode]


def checked_bytes(path, digest):
    if path.is_symlink() or not path.is_file() or path.stat().st_size > 64 * 1024 * 1024:
        raise ValueError(f"Missing or invalid evidence file: {path}")
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"Evidence SHA-256 mismatch: {path}")
    return data


def records(encoded):
    result = {}
    for row in json.loads(encoded):
        key = row["key"]
        if key in result:
            raise ValueError(f"Duplicate logical key: {key}")
        result[key] = bytes.fromhex(row["value_hex"])
    if result.get("/project/tag") != b"ProjectV19" or len(result) != 4273:
        raise ValueError("Expected 4,273 ProjectV19 records")
    return result


def compare(expected, actual):
    added = actual.keys() - expected.keys()
    missing = expected.keys() - actual.keys()
    changed = {k for k in expected.keys() & actual.keys() if expected[k] != actual[k]}
    if added or missing or changed:
        raise ValueError(f"Logical mismatch: {len(added)} added, {len(missing)} missing, "
                         f"{len(changed)} changed. First: {min(added | missing | changed)}")


def local_directory(path):
    if (validate_source(path) != path or path.stat().st_dev != ROOT.stat().st_dev
            or path.is_mount()):
        raise ValueError(f"Expected a local directory without links or mounts: {path}")
    return path


def check_files(project, expected):
    local_directory(project)
    if any(p.is_symlink() or not p.is_file() for p in project.iterdir()):
        raise ValueError("Expected flat regular files only")
    if inventory(project) != expected:
        raise ValueError(f"Project file list, size or SHA-256 mismatch: {project}")


def evidence(folder, hashes):
    local_directory(folder)
    receipt = json.loads(checked_bytes(folder / "capture-receipt.json", hashes[0]))
    project = local_directory(folder / "capture" / receipt["project"])
    check_files(project, receipt["files"])
    extracted = local_directory(folder / "extracted")
    snapshot = checked_bytes(extracted / "records.json", hashes[1])
    return project, receipt["files"], records(snapshot)


def source_evidence(trial):
    if trial.source != ZERO_R1:
        return evidence(trial.source, trial.hashes)
    # The hardware Save As has three captures and one isolated reader receipt.
    folder = local_directory(ZERO_R1 / "snapshot")
    receipt = json.loads(checked_bytes(folder / "receipt.json", trial.hashes[0]))
    if receipt["records_sha256"] != trial.hashes[1] or not receipt["verify_checksums"]:
        raise ValueError("Unverified Writer Zero R1 snapshot")
    baseline = records(checked_bytes(folder / "records.json", trial.hashes[1]))
    for number in (1, 2, 3):
        check_files(ZERO_R1 / f"capture-{number}", receipt["source_files"])
    return ZERO_R1 / "capture-3", receipt["source_files"], baseline


def v063_reference():
    # Test 12 has three USB passes and an isolated reader receipt instead
    # of a Decode capture receipt. Use only after export and reimport.
    folder = local_directory(V063 / "snapshots" / V063_NAME)
    receipt = json.loads(checked_bytes(folder / "receipt.json", V063_RECEIPT))
    expected = records(checked_bytes(folder / "records.json", receipt["records_sha256"]))
    for number in (1, 2, 3):
        capture = V063 / f"capture-{number}" / V063_NAME
        check_files(capture, receipt["source_files"])
    # read_snapshot verifies checksums on a disposable clone.
    _, encoded = read_snapshot(V063 / "capture-1" / V063_NAME)
    compare(expected, records(encoded))
    return expected


def reserve(name):
    if not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}", name):
        raise ValueError("Use a simple new run name, not a path")
    # A sibling of the entire archive, never a user-supplied destination path.
    run = local_directory(LOCAL) / ("tonverk-p5-" + name)
    run.mkdir(mode=0o700, exist_ok=False)
    return local_directory(run)


def copy_verified(source, destination, files):
    local_directory(source)
    local_directory(destination.parent)
    if (destination.is_symlink() or destination.resolve().is_relative_to(source)
            or source.is_relative_to(destination.resolve())):
        raise ValueError("Output must be separate from source")
    destination.mkdir()
    for name in files:
        if Path(name).name != name or (source / name).is_symlink():
            raise ValueError("Expected unlinked flat files")
        with (source / name).open("rb") as src, (destination / name).open("xb") as dst:
            shutil.copyfileobj(src, dst)
    check_files(destination, files)


def write_json(path, value):
    with path.open("x") as stream:
        json.dump(value, stream, indent=2)
        stream.write("\n")


def studio(encoded, action):
    # The core example does the actual format-3 import, edit and session
    # comparison. Pass only the isolated reader's output, never a native path.
    result = subprocess.run(
        ["cargo", "run", "--offline", "--locked", "--quiet", "-p", "digi_core",
         "--example", "tonverk_p5", "--", action],
        cwd=ROOT, input=encoded, stdout=subprocess.PIPE, check=True,
    )
    report = json.loads(result.stdout)
    if report["format"] != 3:
        raise ValueError("Expected a format-3 session")
    return report


def check_plan(mode, report, *, reopened=False):
    targets = trial_for(mode).targets
    edits = mode not in COPY_MODES
    velocities = [t.to if reopened and edits else t.velocity for t in targets]
    changes = [t.change for t in targets] if edits and not reopened else []
    if len(targets) == 1:
        actual = ([report["source_velocity"]], [] if report["change"] is None else [report["change"]])
    else:
        actual = (report["source_velocities"], report["changes"])
    if actual != (velocities, changes):
        raise ValueError("Unexpected source velocities or edit plan")


def replacements_for(mode, report, baseline):
    targets = trial_for(mode).targets
    check_plan(mode, report)
    if len({t.key for t in targets}) != len(targets):
        raise ValueError("Duplicate edit target")
    if any(baseline.get(t.key) != t.original for t in targets):
        raise ValueError("Unsupported source event")
    return {} if mode in COPY_MODES else {t.key: t.replacement for t in targets}


def dependencies(report, baseline):
    # Only report stored strings. Mapping bodies remain opaque. These four
    # embedded paths are visible in this particular save, including stale links.
    links = {}
    for number in report["mapping_ids"]:
        data = baseline[f"/project/data/sample_mappings/{number:010}"]
        paths = re.findall(rb"/mnt/sdcard/[ -~]+?\.el(?:drum|multi)", data)
        links[number] = [p.decode("ascii") for p in paths]
    return {
        "status": "External assets absent from project. Card availability untested.",
        "samples": report["external_samples"],
        "mapping_path_candidates": links,
    }


def check_run(run):
    if run.parent != LOCAL or not run.name.startswith("tonverk-p5-"):
        raise ValueError("Expected a local P5 run directory")
    local_directory(run)


def apply_batch(db, targets, replacements, batch_type):
    # Check every preimage before submitting a single RocksDB WriteBatch.
    for t in targets:
        if db.get(t.key.encode()) != t.original:
            raise ValueError(f"Stale event {t.event} or unsupported encoding")
    if not replacements:
        return
    batch = batch_type(raw_mode=True)
    for key, value in replacements.items():
        batch.put(key.encode(), value)
    db.write(batch)
    db.flush(wait=True)
    for key, value in replacements.items():
        if db.get(key.encode()) != value:
            raise ValueError(f"Velocity write failed readback: {key}")


def writer(private, files, replacements, mode="roundtrip"):
    targets = trial_for(mode).targets
    if mode == "exact":
        raise ValueError("Exact copies must bypass the writer")
    expected = {} if mode == "roundtrip" else {t.key: t.replacement for t in targets}
    if replacements != expected or (expected and len(expected) != len(targets)):
        raise ValueError("Replacement set does not match measured events")
    run = private.parent.parent
    check_run(run)
    if not private.parent.name.startswith("stage-") or private.name != "project":
        raise ValueError("Writer requires a disposable staging copy")
    check_files(private, files)
    if any(p.stat().st_nlink != 1 for p in private.iterdir()):
        raise ValueError("Refusing hard links in staging copy")
    logs = run / "writer-logs"
    # read_snapshot already checked the pinned RocksDict version. Use raw keys
    # and values, and match the source SST format and compression explicitly.
    from rocksdict import BlockBasedOptions, DBCompressionType, Options, Rdict, WriteBatch

    options = Options(raw_mode=True)
    options.create_if_missing(False)
    options.set_disable_auto_compactions(True)
    options.set_compression_type(DBCompressionType.snappy())
    table = BlockBasedOptions()
    table.set_format_version(5)
    options.set_block_based_table_factory(table)
    logs.mkdir()
    options.set_level_compaction_dynamic_level_bytes(False)
    # Setting db_log_dir would embed the host path in OPTIONS. Keep the
    # original diagnostic log aside during open so it cannot be rotated.
    saved = private.parent / "original-LOG"
    (private / "LOG").rename(saved)
    db = Rdict(str(private), options=options)
    try:
        apply_batch(db, targets, replacements, WriteBatch)
    finally:
        db.close()
    # No Python configuration or workstation diagnostic logs in the export.
    (private / "LOG").rename(logs / "LOG")
    saved.rename(private / "LOG")
    for options_file in private.glob("OPTIONS-*"):
        if bytes(str(ROOT), "utf-8") in options_file.read_bytes():
            raise ValueError("Writer embedded a host path")
    result = inventory(private)
    result.pop("rocksdict-config.json", None)
    if any(not re.fullmatch(r"CURRENT|LOCK|IDENTITY|LOG|(?:OPTIONS|MANIFEST)-[0-9]+|[0-9]+\.(?:log|sst)", k)
           for k in result):
        raise ValueError("Unexpected writer sidecar")
    return result


def export(run, mode):
    trial = trial_for(mode)
    check_run(run)
    if any(run.iterdir()):
        raise ValueError("Output must be a fresh run")
    source, files, baseline = source_evidence(trial)
    try:
        project = run / "project"
        with tempfile.TemporaryDirectory(dir=run, prefix="stage-") as scratch:
            stage = project if mode == "exact" else Path(scratch) / "project"
            copy_verified(source, stage, files)
            reader, encoded = read_snapshot(stage)
            compare(baseline, records(encoded))
            if reader["source_files"] != files:
                raise ValueError("Copied files changed before verification")
            write_json(run / "baseline.json", reader)
            plan = studio(encoded, trial.inspect if mode in COPY_MODES else mode)
            replacements = replacements_for(mode, plan, baseline)
            write_json(run / "dependencies.json", dependencies(plan, baseline))
            output_files = files
            if mode != "exact":
                output_files = writer(stage, files, replacements, mode)
                copy_verified(stage, project, output_files)
                reader, encoded = read_snapshot(project)
                compare(baseline | replacements, records(encoded))
                reopened = studio(encoded, trial.inspect)
                check_plan(mode, reopened, reopened=True)
            check_files(project, output_files)
            physical = {
                "added": sorted(output_files.keys() - files.keys()),
                "removed": sorted(files.keys() - output_files.keys()),
                "changed": sorted(k for k in files.keys() & output_files.keys()
                                  if files[k] != output_files[k]),
            }
            changes = [t.change for t in trial.targets] if replacements else []
            return reader, encoded, changes, physical
    finally:
        source_evidence(trial)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=MODES)
    parser.add_argument("run_name", help="New directory suffix under local/tonverk-p5-")
    args = parser.parse_args()
    run = reserve(args.run_name)
    # Keep even disposable reader databases on the same local storage.
    tempfile.tempdir = str(run)
    reader, encoded, changes, physical = export(run, args.mode)
    # Only now read the independent oracle. The writer has closed and the
    # exported database has already passed complete readback and reimport.
    trial = trial_for(args.mode)
    if args.mode in ("s5-64", "multi-64"):
        expected = evidence(S5_REFERENCE, S5_REFERENCE_HASHES)[2]
        matched, receipt_hash = 36, S5_REFERENCE_HASHES[0]
    elif args.mode == "velocity63":
        expected = v063_reference()
        matched, receipt_hash = V063_NAME, V063_RECEIPT
    elif args.mode == "velocity":
        expected = evidence(REFERENCE, REFERENCE_HASHES)[2]
        matched, receipt_hash = 34, REFERENCE_HASHES[0]
    else:
        expected = evidence(SOURCE, SOURCE_HASHES)[2]
        matched, receipt_hash = 33, SOURCE_HASHES[0]
    compare(expected, records(encoded))
    check_files(run / "project", reader["source_files"])
    with (run / "records.json").open("xb") as stream:
        stream.write(encoded)
    write_json(run / "verified.json", {
        "mode": args.mode, "source_rechecked": True, "hardware_tested": False,
        "changes": changes, "source_records_sha256": trial.hashes[1],
        "physical_diff": physical, "changed_keys": [t.key for t in trial.targets] if changes else [],
        "source_receipt_sha256": trial.hashes[0],
        "writer_opened": args.mode != "exact",
        "verified_velocities": [t.to if changes else t.velocity for t in trial.targets],
        # Retain the original single-event receipt fields for those trials.
        **({"change": changes[0] if changes else None,
            "verified_velocity": changes[0]["to"] if changes else trial.targets[0].velocity}
           if len(trial.targets) == 1 else {}),
        "matched_capture": matched, "matched_receipt_sha256": receipt_hash,
        "reopened": reader,
    })
    print(f"{args.mode}: verified {len(expected)} logical records in {run / 'project'}")
    print("External assets are absent from this folder. See dependencies.json.")
    print("No hardware acceptance. Only the pinned offline trials are supported.")


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        sys.exit(f"Export refused: {error}")
