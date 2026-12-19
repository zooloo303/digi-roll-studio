"""Shared ProjectV19 RocksDB operations for disposable working copies only."""
import importlib.metadata
import json
from pathlib import Path
import re
import tempfile
from types import SimpleNamespace


def apply_batch(db, targets, replacements, batch_type):
    # Check every preimage before submitting a single RocksDB WriteBatch.
    for t in targets:
        if db.get(t.key.encode()) != t.original:
            raise ValueError(f"Stale event {t.event} or unsupported encoding")
    if not replacements:
        return
    batch = batch_type(raw_mode=True)
    for key, value in replacements.items():
        if value is None:
            batch.delete(key.encode())
        else:
            batch.put(key.encode(), value)
    db.write(batch)
    db.flush(wait=True)
    for key, value in replacements.items():
        if db.get(key.encode()) != value:
            raise ValueError(f"Event write failed readback: {key}")


def write_private(private, logs, targets, replacements):
    if importlib.metadata.version("rocksdict") != "0.3.29":
        raise ValueError("Expected rocksdict 0.3.29")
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


def held_trig_change(key, before, after):
    # R1 -> V63, then LEN 8 with the original VEL 63 float intact.
    if not re.fullmatch(r"/project/data/sequences/[0-9]{5}/data/group_modifiers/[0-9]{5}", key):
        return False
    velocity = bytes.fromhex("0200000000000000000000000000010000fffcfc3e00")
    length = bytes.fromhex("0200000000010000000000400000000000000000010000fffcfc3e00")
    return int(key[-5:]) < 256 and (before, after) in ((None, velocity), (velocity, length))


def studio_batch():
    # The app creates a fresh private temp directory, never a user-selected
    # working directory. No paths, code or database options come from JSON.
    scratch = Path.cwd().resolve()
    if scratch.parent != Path(tempfile.gettempdir()).resolve() or not scratch.name.startswith("drs-p5-"):
        raise ValueError("Expected private app scratch directory")
    private = scratch / "project"
    if private.is_symlink() or not private.is_dir():
        raise ValueError("Missing staged project")
    for p in private.iterdir():
        if (p.is_symlink() or not p.is_file() or p.stat().st_nlink != 1
                or not re.fullmatch(r"CURRENT|LOCK|IDENTITY|LOG|(?:OPTIONS|MANIFEST)-[0-9]+|[0-9]+\.(?:log|sst)", p.name)):
            raise ValueError(f"Unexpected staged file {p.name}")
    changes = json.loads((scratch / "plan.json").read_bytes())
    if not changes:
        raise ValueError("Empty plan")
    targets, replacements = [], {}
    for key, change in changes.items():
        match = re.fullmatch(r"/project/data/sequences/[0-9]{5}/data/(events|ticks)/[0-9]{10}", key)
        if key != change["key"]:
            raise ValueError("Invalid sequence key")
        before, after = (None if change[field] is None else bytes(change[field])
                         for field in ("before", "after"))
        if match:
            event = match[1] == "events"
            prefix = b"\x02\x02" if event else b"\x02"
            limit = 32 if event else 4 * 1024 * 1024
            if before == after or any(not v.startswith(prefix) or len(v) > limit
                                      for v in (before, after) if v is not None):
                raise ValueError("Invalid sequence edit")
        elif len(changes) != 1 or not held_trig_change(key, before, after):
            raise ValueError("Invalid sequence key or unsupported group edit")
        targets.append(SimpleNamespace(key=key, original=before, event=int(key.split("/")[-1])))
        replacements[key] = after
    write_private(private, scratch / "logs", targets, replacements)
    (private / "rocksdict-config.json").unlink(missing_ok=True)
    for path in private.glob("OPTIONS-*"):
        if str(scratch).encode() in path.read_bytes():
            raise ValueError("Writer embedded a staging path")
