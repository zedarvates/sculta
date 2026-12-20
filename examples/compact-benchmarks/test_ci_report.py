"""Offline checks for README rendering. All inputs are synthetic."""
import hashlib
import json
import tempfile
import unittest
from pathlib import Path

import ci_report as report


class ReportTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.folder = self.root / "replay-windows"
        self.ref = {}
        for runner in report.RUNNERS:
            directory = self.root / ("replay-" + runner)
            directory.mkdir()
            hashes = {}
            for key, names in {"Astror": ["astror"], "Bridge": [f"bridge-{i}" for i in range(4)]}.items():
                hashes[key] = []
                for item in names:
                    data = item.replace("bridge-3", "bridge-1").encode()
                    (directory / (item + ".glb")).write_bytes(data)
                    hashes[key].append(hashlib.sha256(data).hexdigest())
                self.ref[key] = {"glb_sha256": hashes[key]}
            obj = dict(pairs=6, clearance_m=[0.2528, 0.2526, 0.2522, 0.2526],
                       samples_ms={k: [5, 2, 3, 1, 4, 6] for k in ("astror", "update", "rebuild")},
                       glb_sha256=hashes)
            (directory / "replay.json").write_text(json.dumps(obj))

    def render(self, status="success"):
        return report.render(self.root, self.ref, "run", "abcdef1234", status)

    def test_complete(self):
        table, complete = self.render()
        self.assertTrue(complete)
        self.assertEqual(table.count("5/5"), 3)
        self.assertEqual(table.count("3.50"), 9)
        self.assertFalse(self.render("failure")[1])

    def test_missing_and_corrupt(self):
        (self.folder / "astror.glb").unlink()
        (self.root / "replay-macos/replay.json").write_text("{}")
        table, complete = self.render()
        self.assertFalse(complete)
        self.assertEqual(table.count("No valid report"), 2)
        self.assertIn("Linux | Passed", table)

    def test_tampered(self):
        (self.folder / "bridge-0.glb").write_bytes(b"changed")
        self.assertFalse(self.render()[1])

    def test_platform_difference(self):
        self.ref["Astror"]["glb_sha256"] = ["0" * 64]
        table, complete = self.render()
        self.assertTrue(complete)
        self.assertEqual(table.count("4/5"), 3)

    def test_markers(self):
        before = f"start\n{report.START}\nold\n{report.END}\nend"
        after = report.replace(before, "new")
        self.assertEqual(after, before.replace("old", "new"))
        self.assertEqual(report.replace(after, "new"), after)
        with self.assertRaises(ValueError):
            report.replace(before + before, "new")


if __name__ == "__main__":
    unittest.main()