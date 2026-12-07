"""Run: python -m unittest discover -s scripts/cloud -p 'test_*.py'."""
import hashlib
import tempfile
import unittest
from pathlib import Path
from manifest import build, publish_new


class ManifestTests(unittest.TestCase):
    def test_dedup_and_determinism(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "a.mov").write_bytes(b"sample")
            (root / "b.mov").write_bytes(b"sample")
            first = build(root, ["b.mov", "a.mov"])
            self.assertEqual(first, build(root, ["a.mov", "b.mov"]))
            self.assertEqual(first["logical_bytes"], 12)
            self.assertEqual(first["unique_bytes"], 6)
            self.assertEqual(first["assets"][0]["sha256"], hashlib.sha256(b"sample").hexdigest())

    def test_reject_traversal_and_collision(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "a.mov").write_bytes(b"x")
            for name in ("../a.mov", "/a.mov", "a:stream", "./a.mov", "a//b", "a.mov.", "a\\b"):
                with self.subTest(name=name), self.assertRaises(ValueError):
                    build(root, [name])
            with self.assertRaises(ValueError):
                build(root, ["a.mov", "a.mov"])
            with self.assertRaises(OSError):
                build(root, ["missing.mov"])

    def test_no_overwrite(self):
        with tempfile.TemporaryDirectory() as temp:
            dest = Path(temp) / "out.json"
            dest.write_text("keep")
            with self.assertRaises(FileExistsError):
                publish_new(dest, {"test": True})
            self.assertEqual(dest.read_text(), "keep")


if __name__ == "__main__":
    unittest.main()
