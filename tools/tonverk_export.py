#!/usr/bin/env python3
"""Offline OS 1.5.1 / ProjectV19 experiment. Only the complete Decode 33 capture.

Each invocation reserves a fresh private directory under local/. No arbitrary
input paths, record patches, replacements, hardware access or asset lookup.
"""
import argparse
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
KEY = "/project/data/sequences/00000/data/events/0000000033"
ORIGINAL = bytes.fromhex("020200014001af010ca00b")
EDITS = {"velocity": (64, 129), "velocity63": (63, 126)}
MODES = ("exact", "roundtrip", *EDITS)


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


def replacement_for(mode, report, baseline):
    if report["source_velocity"] != 87 or baseline.get(KEY) != ORIGINAL:
        raise ValueError("Unsupported source event")
    change = report["change"]
    if mode in ("exact", "roundtrip") and change is None:
        return None
    if mode not in EDITS:
        raise ValueError("Unsupported edit")
    velocity, raw = EDITS[mode]
    if change != {
        "sequence": 0, "event": 33, "tick": 1440, "from": 87, "to": velocity,
        "raw_before": 175, "raw_after": raw,
    }:
        raise ValueError("Unsupported edit or ambiguous target")
    value = bytearray(baseline[KEY])
    value[6] = change["raw_after"]
    return bytes(value)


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


def writer(private, files, replacement):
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
    from rocksdict import BlockBasedOptions, DBCompressionType, Options, Rdict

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
        key = KEY.encode()
        if db.get(key) != ORIGINAL:
            raise ValueError("Stale event 33 or unsupported encoding")
        if replacement is not None:
            db.put(key, replacement)
            db.flush(wait=True)
            if db.get(key) != replacement:
                raise ValueError("Velocity write failed readback")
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
    if mode not in MODES:
        raise ValueError("Unsupported edit")
    check_run(run)
    if any(run.iterdir()):
        raise ValueError("Output must be a fresh run")
    source, files, baseline = evidence(SOURCE, SOURCE_HASHES)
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
            plan = studio(encoded, mode if mode in EDITS else "inspect")
            replacement = replacement_for(mode, plan, baseline)
            write_json(run / "dependencies.json", dependencies(plan, baseline))
            output_files = files
            if mode != "exact":
                output_files = writer(stage, files, replacement)
                copy_verified(stage, project, output_files)
                reader, encoded = read_snapshot(project)
                intended = baseline.copy()
                if replacement is not None:
                    intended[KEY] = replacement
                compare(intended, records(encoded))
                reopened = studio(encoded, "inspect")
                velocity = plan["change"]["to"] if replacement is not None else 87
                if reopened["source_velocity"] != velocity or reopened["change"] is not None:
                    raise ValueError("Reimport did not reproduce intended velocity")
            check_files(project, output_files)
            physical = {
                "added": sorted(output_files.keys() - files.keys()),
                "removed": sorted(files.keys() - output_files.keys()),
                "changed": sorted(k for k in files.keys() & output_files.keys()
                                  if files[k] != output_files[k]),
            }
            return reader, encoded, plan["change"], physical
    finally:
        evidence(SOURCE, SOURCE_HASHES)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=MODES)
    parser.add_argument("run_name", help="New directory suffix under local/tonverk-p5-")
    args = parser.parse_args()
    run = reserve(args.run_name)
    # Keep even disposable reader databases on the same local storage.
    tempfile.tempdir = str(run)
    reader, encoded, change, physical = export(run, args.mode)
    # Only now read the independent oracle. The writer has closed and the
    # exported database has already passed complete readback and reimport.
    if args.mode == "velocity63":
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
        "change": change, "source_records_sha256": SOURCE_HASHES[1],
        "physical_diff": physical, "changed_keys": [KEY] if change else [],
        "source_receipt_sha256": SOURCE_HASHES[0],
        "writer_opened": args.mode != "exact",
        "verified_velocity": change["to"] if change else 87,
        "matched_capture": matched, "matched_receipt_sha256": receipt_hash,
        "reopened": reader,
    })
    print(f"{args.mode}: verified {len(expected)} logical records in {run / 'project'}")
    print("External assets are absent from this folder. See dependencies.json.")
    print("No hardware acceptance. Only the measured Decode 33 trial is supported.")


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        sys.exit(f"Export refused: {error}")
