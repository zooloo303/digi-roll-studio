"""Filesystem refusal tests need only Python's standard library, no database."""
from pathlib import Path
import tempfile
import unittest

from tonverk_snapshot import extract, inventory, read_snapshot, validate_paths


class SnapshotRefusals(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.source = self.root / "project"
        self.source.mkdir()
        (self.source / "keep").write_bytes(b"unchanged")

    def test_existing_destination_and_nested_output_are_refused(self):
        for target in [self.source, self.source / "inside", self.root]:
            before = inventory(self.source)
            with self.assertRaises(ValueError):
                validate_paths(self.source, target)
            self.assertEqual(inventory(self.source), before)

    def test_incomplete_database_creates_no_output(self):
        output = self.root / "out"
        before = inventory(self.source)
        with self.assertRaisesRegex(ValueError, "CURRENT"):
            extract(self.source, output)
        self.assertFalse(output.exists())
        self.assertEqual(inventory(self.source), before)

    def test_manifest_cannot_escape_the_captured_folder(self):
        (self.source / "CURRENT").write_text("../MANIFEST-000005\n")
        output = self.root / "out"
        before = inventory(self.source)
        with self.assertRaisesRegex(ValueError, "MANIFEST"):
            extract(self.source, output)
        self.assertFalse(output.exists())
        self.assertEqual(inventory(self.source), before)

    def test_stream_refuses_system_database_and_nested_folders(self):
        system = self.root / ".system"
        system.mkdir()
        with self.assertRaisesRegex(ValueError, "local storage"):
            read_snapshot(system)
        (self.source / "CURRENT").write_text("MANIFEST-1")
        (self.source / "nested").mkdir()
        with self.assertRaisesRegex(ValueError, "nested"):
            read_snapshot(self.source)

    def test_symlinked_database_file_is_refused_before_open(self):
        (self.source / "CURRENT").write_text("MANIFEST-1")
        target = self.root / "external"
        target.write_bytes(b"do not follow")
        try:
            (self.source / "linked").symlink_to(target)
        except OSError as error:
            self.skipTest(f"Symlinks unavailable: {error}")
        with self.assertRaisesRegex(ValueError, "symlink"):
            inventory(self.source)
        self.assertEqual(target.read_bytes(), b"do not follow")


if __name__ == "__main__":
    unittest.main()
