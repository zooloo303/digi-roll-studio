"""Synthetic offline export safeguards. No private data or database required."""
import hashlib
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import tonverk_export as export
import tonverk_stage as stage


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

    def test_held_trig_staging_accepts_only_the_measured_transition_in_isolation(self):
        key = "/project/data/sequences/00039/data/group_modifiers/00000"
        velocity = list(bytes.fromhex("0200000000000000000000000000010000fffcfc3e00"))
        length = list(bytes.fromhex("0200000000010000000000400000000000000000010000fffcfc3e00"))
        event = "/project/data/sequences/00039/data/events/0000000000"
        with tempfile.TemporaryDirectory(prefix="drs-p5-") as folder:
            scratch = Path(folder).resolve()
            (scratch / "project").mkdir()
            with patch.object(Path, "cwd", return_value=scratch), patch.object(stage, "write_private") as write:
                def run(k, before, after, mixed=False):
                    changes = {k: dict(key=k, before=before, after=after)}
                    if mixed:
                        changes[event] = dict(key=event, before=None, after=[2, 2])
                    (scratch / "plan.json").write_text(json.dumps(changes))
                    stage.studio_batch()
                for args in [
                    (key, velocity, None), (key, [2], velocity),
                    (key, None, velocity + [0]), (key, None, velocity, True),
                    (key, None, length), (key, velocity, length, True),
                    (key, velocity, length[:-5] + [1, 255, 254, 62, 0]),
                    (key[:-5] + "00256", None, velocity),
                    (key.replace("group_", "event_"), None, velocity),
                ]:
                    with self.assertRaises(ValueError):
                        run(*args)
                write.assert_not_called()
                run(key, None, velocity)
                write.assert_called_once()
                self.assertEqual(write.call_args.args[3], {key: bytes(velocity)})
                run(key, velocity, length)
                self.assertEqual(write.call_args.args[3], {key: bytes(length)})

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
                export.writer(target, self.files, {})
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
        self.assertEqual(export.replacements_for("velocity", plan, records)[export.KEY].hex(),
                         "02020001400181010ca00b")
        for mode in ("exact", "roundtrip", "velocity63", "other"):
            with self.assertRaises(ValueError):
                export.replacements_for(mode, plan, records)
        for key in change:
            other = dict(plan, change={**change, key: change[key] + 1})
            with self.assertRaises(ValueError):
                export.replacements_for("velocity", other, records)
        for original in (export.ORIGINAL[:-1], export.ORIGINAL + b"x", b""):
            with self.assertRaises(ValueError):
                export.replacements_for("velocity", plan, {export.KEY: original})

    def test_velocity63_requires_its_own_measured_encoding(self):
        baseline = {export.KEY: export.ORIGINAL}
        change = {"sequence": 0, "event": 33, "tick": 1440, "raw_before": 175,
                  "from": 87, "to": 63, "raw_after": 126}
        plan = {"source_velocity": 87, "change": change}
        result = export.replacements_for("velocity63", plan, baseline)[export.KEY]
        self.assertEqual(result.hex(), "0202000140017e010ca00b")
        self.assertEqual(baseline[export.KEY], export.ORIGINAL)
        with self.assertRaises(ValueError):
            export.replacements_for("velocity", plan, baseline)
        for key in change:
            other = dict(plan, change={**change, key: change[key] + 1})
            with self.assertRaises(ValueError):
                export.replacements_for("velocity63", other, baseline)

    def test_s5_targets_only_event_45_and_rejects_the_s3_encoding(self):
        key = "/project/data/sequences/00000/data/events/0000000045"
        old = bytes.fromhex("020200014301b1010ab009")
        baseline = {key: old, export.KEY: export.ORIGINAL}
        change = {"sequence": 0, "event": 45, "tick": 1200, "raw_before": 177,
                  "from": 88, "to": 64, "raw_after": 128}
        plan = {"source_velocity": 88, "change": change}
        result = export.replacements_for("s5-64", plan, baseline)[key]
        self.assertEqual(result.hex(), "02020001430180010ab009")
        self.assertEqual(baseline[key], old)
        for field in change:
            other = dict(plan, change={**change, field: change[field] + 1})
            with self.assertRaises(ValueError):
                export.replacements_for("s5-64", other, baseline)
        for wrong in ({export.KEY: old}, {key: export.ORIGINAL}, {key: result}):
            with self.assertRaises(ValueError):
                export.replacements_for("s5-64", plan, wrong)
        with self.assertRaisesRegex(ValueError, "Replacement"):
            export.writer(self.source, self.files, {key: bytes.fromhex("02020001430181010ab009")}, "s5-64")
        with self.assertRaisesRegex(ValueError, "Replacement"):
            export.writer(self.source, self.files, {key: result}, "velocity")

    def test_multi_requires_all_three_distinct_measured_edits(self):
        targets = export.trial_for("multi-64").targets
        baseline = {t.key: t.original for t in targets}
        changes = [t.change for t in targets]
        report = {"source_velocities": [87, 87, 88], "changes": changes}
        result = export.replacements_for("multi-64", report, baseline)
        prefix = "/project/data/sequences/00000/data/events/00000000"
        self.assertEqual({k: v.hex() for k, v in result.items()}, {
            prefix + "33": "02020001400181010ca00b",
            prefix + "43": "020200014301810102f001",
            prefix + "45": "02020001430180010ab009",
        })
        for wrong in (changes[:-1], changes + changes[:1], changes[::-1],
                      changes[:2] + [changes[0]], changes[:2] + [dict(changes[2], raw_after=129)]):
            with self.assertRaises(ValueError):
                export.replacements_for("multi-64", dict(report, changes=wrong), baseline)
        for key in result:
            with self.assertRaises(ValueError):
                export.replacements_for("multi-64", report, {**baseline, key: result[key]})
            with self.assertRaisesRegex(ValueError, "Replacement"):
                export.writer(self.source, self.files, {key: result[key]}, "multi-64")
        for wrong in ([64, 64, 88], [64, 64], [64, 64, 64, 64]):
            with self.assertRaises(ValueError):
                export.check_plan("multi-64", {"changes": [], "source_velocities": wrong}, reopened=True)

    def test_batch_checks_last_preimage_before_any_write_and_reads_all_back(self):
        from unittest.mock import Mock
        targets = export.trial_for("multi-64").targets
        replacements = {t.key: t.replacement for t in targets}
        before = {t.key.encode(): t.original for t in targets}
        db, batch = Mock(), Mock()
        stale = {**before, targets[-1].key.encode(): b"stale"}
        db.get.side_effect = stale.get
        with self.assertRaisesRegex(ValueError, "Stale event 45"):
            export.apply_batch(db, targets, replacements, batch)
        batch.assert_not_called()
        db.write.assert_not_called()
        db.get.side_effect = before.get
        with self.assertRaisesRegex(ValueError, "failed readback"):
            export.apply_batch(db, targets, replacements, batch)
        batch.assert_called_once_with(raw_mode=True)
        self.assertEqual(batch.return_value.put.call_count, 3)
        db.write.assert_called_once_with(batch.return_value)
        db.flush.assert_called_once_with(wait=True)

    def test_insert_and_delete_require_correct_preimages_and_readback(self):
        from types import SimpleNamespace
        from unittest.mock import Mock
        db, batch = Mock(), Mock()
        targets = [SimpleNamespace(key="old", original=b"note", event=1),
                   SimpleNamespace(key="new", original=None, event=2)]
        edits = {"old": None, "new": b"new note"}
        db.get.side_effect = [b"note", b"already here"]
        with self.assertRaisesRegex(ValueError, "Stale event 2"):
            export.apply_batch(db, targets, edits, batch)
        db.write.assert_not_called()
        db.get.side_effect = [b"note", None, None, b"new note"]
        export.apply_batch(db, targets, edits, batch)
        batch.return_value.delete.assert_called_once_with(b"old")
        batch.return_value.put.assert_called_once_with(b"new", b"new note")
        db.write.assert_called_once_with(batch.return_value)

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
