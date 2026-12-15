"""Synthetic offline export safeguards. No private data or database required."""
import hashlib
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import tonverk_export as export


class ExportTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.source = self.root / "archive"
        self.source.mkdir()
        (self.source / "CURRENT").write_bytes(b"source")
        self.files = export.inventory(self.source)
        locations = patch.multiple(export, ROOT=self.root, LOCAL=self.root)
        locations.start()
        self.addCleanup(locations.stop)

    def test_new_local_directory_only(self):
        for name in ("", ".", "..", "../archive", "/Volumes/test", "dir/name", "a\\b"):
            with self.assertRaises(ValueError):
                export.reserve(name)
        run = export.reserve("one")
        with self.assertRaises(FileExistsError):
            export.reserve("one")
        (run / "unrelated").write_bytes(b"keep")
        with self.assertRaisesRegex(ValueError, "fresh"):
            export.export(run, "exact")
        self.assertEqual((run / "unrelated").read_bytes(), b"keep")
        with self.assertRaises(ValueError):
            export.export(self.source, "roundtrip")

    def test_links_nested_paths_and_overwrites_refused(self):
        alias = self.root / "tonverk-p5-alias"
        alias.symlink_to(self.source, target_is_directory=True)
        with self.assertRaises(FileExistsError):
            export.reserve("alias")
        for target in (self.source, self.source / "nested", alias / "nested", self.root):
            with self.assertRaises(ValueError):
                export.copy_verified(self.source, target, self.files)
        target = self.root / "copy"
        export.copy_verified(self.source, target, self.files)
        with self.assertRaises(FileExistsError):
            export.copy_verified(self.source, target, self.files)
        self.assertEqual(export.inventory(self.source), self.files)

    def test_writer_rejects_archives_outputs_and_hard_links_before_import(self):
        run = export.reserve("x")
        stage = run / "stage-test" / "project"
        stage.mkdir(parents=True)
        os.link(self.source / "CURRENT", stage / "CURRENT")
        for target in (self.source, run / "project", stage):
            with self.assertRaises(ValueError):
                export.writer(target, self.files, None)
        self.assertEqual(export.inventory(self.source), self.files)

    def test_file_list_size_hash_and_receipt_integrity(self):
        file = self.source / "CURRENT"
        digest = hashlib.sha256(b"source").hexdigest()
        self.assertEqual(export.checked_bytes(file, digest), b"source")
        for data in (b"tamper", b"short"):
            file.write_bytes(data)
            with self.assertRaises(ValueError):
                export.check_files(self.source, self.files)
            with self.assertRaises(ValueError):
                export.checked_bytes(file, digest)
        file.write_bytes(b"source")
        with self.assertRaises(ValueError):
            export.check_files(self.source, {})
        with self.assertRaises(ValueError):
            export.check_files(self.source, dict(self.files, missing={}))
        (self.source / "nested").mkdir()
        with self.assertRaises(ValueError):
            export.check_files(self.source, self.files)

    def test_rechecks_source_even_on_failed_read(self):
        run = export.reserve("failed")
        with patch.object(export, "evidence", return_value=(self.source, self.files, {})) as verify:
            with patch.object(export, "read_snapshot", side_effect=ValueError("bad copy")):
                with self.assertRaisesRegex(ValueError, "bad copy"):
                    export.export(run, "velocity")
        self.assertEqual(verify.call_count, 2)
        self.assertTrue(all(c.args[0] == export.SOURCE for c in verify.call_args_list))
        self.assertFalse((run / "verified.json").exists())

    def test_duplicate_keys_and_any_unrelated_record_drift_refused(self):
        row = {"key": "/opaque", "value_hex": "00"}
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            export.records(json.dumps([row, row]))
        before = {"a": b"a", "opaque": b""}
        for other in ({"a": b"a"}, dict(before, opaque=b"x"), dict(before, extra=b"")):
            with self.assertRaises(ValueError):
                export.compare(before, other)

    def test_only_measured_byte_and_plan_accepted(self):
        records = {export.KEY: export.ORIGINAL}
        change = dict(sequence=0, event=33, tick=1440, raw_before=175, raw_after=129,
                      **{"from": 87, "to": 64})
        plan = {"source_velocity": 87, "change": change}
        self.assertEqual(export.replacement_for("velocity", plan, records).hex(),
                         "02020001400181010ca00b")
        for mode in ("exact", "roundtrip", "velocity63", "other"):
            with self.assertRaises(ValueError):
                export.replacement_for(mode, plan, records)
        for key in change:
            other = dict(plan, change={**change, key: change[key] + 1})
            with self.assertRaises(ValueError):
                export.replacement_for("velocity", other, records)
        for original in (export.ORIGINAL[:-1], export.ORIGINAL + b"x", b""):
            with self.assertRaises(ValueError):
                export.replacement_for("velocity", plan, {export.KEY: original})

    def test_velocity63_requires_its_own_measured_encoding(self):
        baseline = {export.KEY: export.ORIGINAL}
        change = {"sequence": 0, "event": 33, "tick": 1440, "raw_before": 175,
                  "from": 87, "to": 63, "raw_after": 126}
        plan = {"source_velocity": 87, "change": change}
        result = export.replacement_for("velocity63", plan, baseline)
        self.assertEqual(result.hex(), "0202000140017e010ca00b")
        self.assertEqual(baseline[export.KEY], export.ORIGINAL)
        with self.assertRaises(ValueError):
            export.replacement_for("velocity", plan, baseline)
        for key in change:
            other = dict(plan, change={**change, key: change[key] + 1})
            with self.assertRaises(ValueError):
                export.replacement_for("velocity63", other, baseline)

    def test_v063_reference_checks_all_three_captures_before_reading(self):
        folder = self.root / "snapshots" / export.V063_NAME
        folder.mkdir(parents=True)
        rows = [{"key": "/project/tag", "value_hex": b"ProjectV19".hex()}]
        rows.extend({"key": str(i), "value_hex": "01"} for i in range(4272))
        snapshot = json.dumps(rows).encode()
        (folder / "records.json").write_bytes(snapshot)
        receipt = json.dumps({"source_files": self.files,
                              "records_sha256": hashlib.sha256(snapshot).hexdigest()}).encode()
        (folder / "receipt.json").write_bytes(receipt)
        for i in (1, 2, 3):
            copy = self.root / f"capture-{i}" / export.V063_NAME
            copy.mkdir(parents=True)
            (copy / "CURRENT").write_bytes(b"source")
        with patch.multiple(export, V063=self.root,
                            V063_RECEIPT=hashlib.sha256(receipt).hexdigest()):
            with patch.object(export, "read_snapshot", return_value=({}, snapshot)) as read:
                self.assertEqual(export.v063_reference(), export.records(snapshot))
                read.assert_called_once_with(self.root / "capture-1" / export.V063_NAME)
                (copy / "CURRENT").write_bytes(b"drift")
                with self.assertRaisesRegex(ValueError, "mismatch"):
                    export.v063_reference()
                self.assertEqual(read.call_count, 1)


if __name__ == "__main__":
    unittest.main()
