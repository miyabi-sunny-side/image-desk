#!/usr/bin/env python3
"""Tests of bin/page-build: which files of the page are written and which removed, so that a
file whose bytes did not change is left as it is."""
import importlib.machinery
import importlib.util
import tempfile
import unittest
from pathlib import Path

LOADER = importlib.machinery.SourceFileLoader("page_build", str(Path(__file__).resolve().parent / "page-build"))
page_build = importlib.util.module_from_spec(importlib.util.spec_from_loader("page_build", LOADER))
LOADER.exec_module(page_build)


class Changes(unittest.TestCase):
    def test_a_file_new_or_changed_is_written_and_one_gone_is_removed(self):
        built = {"index.html": "aa", "assets/index-1.js": "bb", "assets/new.css": "cc"}
        there = {"index.html": "aa", "assets/index-1.js": "b0", "assets/old.css": "dd"}
        self.assertEqual(
            page_build.changes(built, there),
            (["assets/index-1.js", "assets/new.css"], ["assets/old.css"]),
        )

    def test_the_same_files_change_nothing(self):
        same = {"index.html": "aa", "assets/index-1.js": "bb"}
        self.assertEqual(page_build.changes(same, dict(same)), ([], []))


class Sync(unittest.TestCase):
    def test_what_is_there_comes_to_be_what_was_built_and_the_same_files_are_not_touched(self):
        with tempfile.TemporaryDirectory() as temp:
            built, there = Path(temp) / "built", Path(temp) / "there"
            for root, files in (
                (built, {"index.html": "page", "assets/a.js": "new"}),
                (there, {"index.html": "page", "assets/a.js": "old", "assets/gone.css": "x", "empty/b": "y"}),
            ):
                for path, text in files.items():
                    (root / path).parent.mkdir(parents=True, exist_ok=True)
                    (root / path).write_text(text)
            kept = (there / "index.html").stat().st_mtime_ns
            page_build.sync(built, there)
            self.assertEqual(
                sorted(str(path.relative_to(there)) for path in there.rglob("*")),
                ["assets", "assets/a.js", "index.html"],
            )
            self.assertEqual((there / "assets/a.js").read_text(), "new")
            self.assertEqual((there / "index.html").stat().st_mtime_ns, kept)


if __name__ == "__main__":
    unittest.main()
