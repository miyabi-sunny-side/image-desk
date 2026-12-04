#!/usr/bin/env python3
"""Tests of bin/tests: which executables of a build are test binaries, the order they are begun
in, and what is told of each and of the whole."""
import importlib.machinery
import importlib.util
import unittest
from pathlib import Path

LOADER = importlib.machinery.SourceFileLoader("tests", str(Path(__file__).resolve().parent / "tests"))
tests = importlib.util.module_from_spec(importlib.util.spec_from_loader("tests", LOADER))
LOADER.exec_module(tests)


def artifact(kind, name, test, manifest="/repo/Cargo.toml", executable="/repo/target/debug/deps/x-1"):
    return {
        "reason": "compiler-artifact",
        "manifest_path": manifest,
        "target": {"kind": [kind], "name": name},
        "profile": {"test": test},
        "executable": executable,
    }


class Binaries(unittest.TestCase):
    def test_the_test_binaries_are_taken_with_the_folder_of_their_package(self):
        messages = [
            artifact("lib", "image_desk", True, executable="/repo/target/debug/deps/image_desk-1"),
            artifact("test", "queue", True, executable="/repo/target/debug/deps/queue-2"),
            artifact(
                "lib", "image_desk_paths", True,
                manifest="/repo/crates/paths/Cargo.toml",
                executable="/repo/target/debug/deps/image_desk_paths-3",
            ),
        ]
        self.assertEqual(
            tests.binaries(messages),
            [
                tests.Binary("lib", "image_desk", Path("/repo"), Path("/repo/target/debug/deps/image_desk-1")),
                tests.Binary("test", "queue", Path("/repo"), Path("/repo/target/debug/deps/queue-2")),
                tests.Binary(
                    "lib", "image_desk_paths", Path("/repo/crates/paths"),
                    Path("/repo/target/debug/deps/image_desk_paths-3"),
                ),
            ],
        )

    def test_the_unit_tests_are_left_to_the_stage_that_runs_them(self):
        messages = [
            artifact("lib", "image_desk", True),
            artifact("bin", "image-desk", True),
            artifact("test", "queue", True, executable="/repo/target/debug/deps/queue-2"),
        ]
        self.assertEqual([binary.name for binary in tests.integration(tests.binaries(messages))], ["queue"])

    def test_what_is_built_to_run_or_has_no_executable_is_left_out(self):
        messages = [
            # the server itself, for the tests that start it, and an example
            artifact("bin", "image-desk", False, executable="/repo/target/debug/image-desk"),
            artifact("example", "draw", False, executable="/repo/target/debug/examples/draw"),
            # a library built for others
            {**artifact("lib", "axum", False), "executable": None},
            {"reason": "build-finished", "success": True},
            {"reason": "compiler-message", "message": {}},
        ]
        self.assertEqual(tests.binaries(messages), [])


class Order(unittest.TestCase):
    def test_the_longest_begin_first_and_the_others_keep_their_order(self):
        made = [
            tests.Binary("lib", "image_desk", Path("/r"), Path("/r/a")),
            tests.Binary("test", "queue", Path("/r"), Path("/r/b")),
            tests.Binary("test", "page", Path("/r"), Path("/r/c")),
            tests.Binary("test", "convert", Path("/r"), Path("/r/d")),
        ]
        self.assertEqual(
            [binary.name for binary in tests.ordered(made)],
            ["page", "image_desk", "queue", "convert"],
        )


class Told(unittest.TestCase):
    def test_a_binary_is_told_as_cargo_tells_it(self):
        lib = tests.Binary("lib", "image_desk_paths", Path("/r/crates/paths"), Path("/r/target/debug/deps/p-1"))
        self.assertEqual(tests.heading(lib, Path("/r")), "Running unittests image_desk_paths (crates/paths)")
        page = tests.Binary("test", "page", Path("/r"), Path("/r/target/debug/deps/page-2"))
        self.assertEqual(tests.heading(page, Path("/r")), "Running tests page")

    def test_the_whole_is_told_with_each_that_failed(self):
        self.assertEqual(tests.summary([("page", 0, 12.5), ("queue", 0, 4.0)]), "tests ok: 2 run")
        self.assertEqual(
            tests.summary([("page", 0, 12.5), ("queue", 101, 4.0), ("doc", 1, 1.0)]),
            "tests FAILED: 3 run, failed: queue, doc",
        )


if __name__ == "__main__":
    unittest.main()
