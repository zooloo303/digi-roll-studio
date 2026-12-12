#!/usr/bin/env python3
"""Optional offline bridge: extract records from a COPIED Tonverk RocksDB project.

Folder import requires rocksdict==0.3.29 in an isolated venv.
The database reader opens only a disposable private copy in explicit read-only
mode. The source is hashed before/after; output must be a new, separate folder.
No MIDI, card discovery, recovery, compaction, or asset-file access.
"""
import argparse
import hashlib
import importlib.metadata
import json
from pathlib import Path
import shutil
import sys
import tempfile

MAX_RECORDS = 250_000
MAX_JSON_BYTES = 64 * 1024 * 1024
MAX_VALUE_BYTES = 4 * 1024 * 1024


def inventory(root):
    result = {}
    for path in sorted(root.rglob("*")):
        if path.is_symlink():
            raise ValueError(f"Refusing project symlink: {path}")
        if path.is_dir():
            continue
        if not path.is_file():
            raise ValueError(f"Not a regular project file: {path}")
        digest = hashlib.sha256()
        with path.open("rb") as stream:
            for block in iter(lambda: stream.read(65536), b""):
                digest.update(block)
        result[path.relative_to(root).as_posix()] = {
            "bytes": path.stat().st_size,
            "sha256": digest.hexdigest(),
        }
    return result


def validate_source(source):
    if source.is_symlink() or not source.is_dir():
        raise ValueError("Source must be a copied project directory, not a link")
    source = source.resolve()
    if ".system" in source.parts or any(
        source.is_relative_to(Path(p)) for p in ("/Volumes", "/media", "/mnt", "/run/media")
    ):
        raise ValueError("Copy the complete saved project to local storage first")
    return source


def validate_paths(source, destination):
    source = validate_source(source)
    destination = destination.resolve()
    if destination.exists():
        raise ValueError("Output already exists; choose a new directory")
    if destination.is_relative_to(source) or source.is_relative_to(destination):
        raise ValueError("Output must be separate from the source project")
    return source, destination


def read_snapshot(source):
    source = validate_source(source)
    # Keep a mistaken folder choice cheap, and only copy flat saved databases.
    if (source / "CURRENT").is_symlink() or not (source / "CURRENT").is_file():
        raise ValueError("Not a complete RocksDB project: missing CURRENT")
    total = 0
    for count, path in enumerate(source.iterdir(), 1):
        if path.is_symlink() or not path.is_file():
            raise ValueError("Refusing nested directory, symlink or special file")
        total += path.stat().st_size
        if count > 4096 or total > 512 * 1024 * 1024:
            raise ValueError("Copied database exceeds 4096 files or 512 MiB")
    if Path(tempfile.gettempdir()).resolve().is_relative_to(source):
        raise ValueError("Scratch storage must be outside the project")
    before = inventory(source)
    current = source / "CURRENT"
    if "CURRENT" not in before or current.stat().st_size > 256:
        raise ValueError("Not a complete RocksDB project: missing/invalid CURRENT")
    manifest = current.read_text().strip()
    if not manifest.startswith("MANIFEST-") or "/" in manifest or "\\" in manifest or manifest not in before:
        raise ValueError("CURRENT does not name a captured MANIFEST")
    if not any(p.endswith(".sst") for p in before):
        raise ValueError("No SST in copied project")

    # Deferred import makes --help/path validation usable without this research dependency.
    from rocksdict import AccessType, Options, Rdict, ReadOptions

    version = importlib.metadata.version("rocksdict")
    if version != "0.3.29":
        raise ValueError(f"Expected research reader rocksdict 0.3.29, found {version}")
    with tempfile.TemporaryDirectory(prefix="drs-tonverk-read-") as scratch:
        private = Path(scratch) / "project"
        shutil.copytree(source, private, symlinks=True)
        if inventory(private) != before:
            raise ValueError("Source changed while copying")
        options = Options(raw_mode=True)
        options.create_if_missing(False)
        read_options = ReadOptions()
        read_options.set_verify_checksums(True)
        read_options.set_total_order_seek(True)
        db = Rdict(str(private), options=options, access_type=AccessType.read_only())
        records = []
        total = 0
        try:
            iterator = db.iter(read_options)
            iterator.seek_to_first()
            while iterator.valid():
                key, value = iterator.key(), iterator.value()
                if len(key) > 4096 or len(value) > MAX_VALUE_BYTES or len(records) >= MAX_RECORDS:
                    raise ValueError("Snapshot exceeds research reader limits")
                total += len(key) + len(value) * 2
                if total > MAX_JSON_BYTES:
                    raise ValueError("Snapshot exceeds 64 MiB")
                records.append({"key": key.decode("utf-8"), "value_hex": value.hex()})
                iterator.next()
            iterator.status()
        finally:
            # Drop the iterator before closing its database, including on failure.
            iterator = None
            db.close()
        after_private = inventory(private)
        if any(after_private.get(key) != value for key, value in before.items()):
            raise ValueError("Reader changed an original database file")
        sidecars = sorted(after_private.keys() - before.keys())
        if set(sidecars) - {"rocksdict-config.json"}:
            raise ValueError(f"Unexpected reader-created files: {sidecars}")
    if inventory(source) != before:
        raise ValueError("Source changed during inspection")
    encoded = (json.dumps(records, indent=2) + "\n").encode("utf-8")
    if len(encoded) > MAX_JSON_BYTES:
        raise ValueError("Encoded snapshot exceeds 64 MiB")
    receipt = {
        "source_copy": str(source),
        "reader": f"rocksdict {version}",
        "read_only": True,
        "verify_checksums": True,
        "source_unchanged": True,
        "private_database_files_unchanged": True,
        "private_reader_sidecars": sidecars,
        "record_count": len(records),
        "records_sha256": hashlib.sha256(encoded).hexdigest(),
        "source_files": before,
    }
    return receipt, encoded


def extract(source, destination):
    source, destination = validate_paths(source, destination)
    receipt, encoded = read_snapshot(source)
    # Source validation and read finish before creating any requested output.
    destination.mkdir()
    # An output error leaves its partial folder visible, never touches the source.
    with (destination / "records.json").open("xb") as stream:
        stream.write(encoded)
    with (destination / "receipt.json").open("x") as stream:
        json.dump(receipt, stream, indent=2)
        stream.write("\n")
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("copied_project", type=Path)
    output = parser.add_mutually_exclusive_group(required=True)
    output.add_argument("new_output_directory", type=Path, nargs="?")
    output.add_argument("--stdout", action="store_true",
                        help="Send validated records to DRS without creating an output folder")
    args = parser.parse_args()
    try:
        if args.stdout:
            _, records = read_snapshot(args.copied_project)
            sys.stdout.buffer.write(records)
            return
        receipt = extract(args.copied_project, args.new_output_directory)
    except (ImportError, ValueError, OSError, UnicodeError) as error:
        parser.exit(1, f"Snapshot refused: {error}\n")
    print(f"Extracted {receipt['record_count']} records; source hashes unchanged.")
    print(f"Private reader sidecars: {receipt['private_reader_sidecars']}")


if __name__ == "__main__":
    main()
