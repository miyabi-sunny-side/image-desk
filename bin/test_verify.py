#!/usr/bin/env python3
"""Tests of bin/verify: which stages a run takes and when they begin, what a stage reads, and
when the files it read count as the same."""
import importlib.machinery
import importlib.util
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

LOADER = importlib.machinery.SourceFileLoader("verify", str(Path(__file__).resolve().parent / "verify"))
verify = importlib.util.module_from_spec(importlib.util.spec_from_loader("verify", LOADER))
LOADER.exec_module(verify)
TESTS_LOADER = importlib.machinery.SourceFileLoader("tests", str(Path(__file__).resolve().parent / "tests"))
TESTS = importlib.util.module_from_spec(importlib.util.spec_from_loader("tests", TESTS_LOADER))
TESTS_LOADER.exec_module(TESTS)

CARGO_TOML = """[package]
name = "image-desk"
version = "{own}"
edition.workspace = true

[workspace]
members = ["crates/shared"]

[workspace.package]
edition = "2024"
rust-version = "{rust}"

[dependencies]
axum = {{ version = "{dep}" }}

[dependencies.extra]
version = "{dep}"
"""

CARGO_LOCK = """[[package]]
name = "axum"
version = "{dep}"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "00"

[[package]]
name = "image-desk"
version = "{own}"
dependencies = [
 "axum",
 "shared",
]

[[package]]
name = "shared"
version = "{shared}"
"""


def toml(own="0.1.0", rust="1.96", dep="0.8.9"):
    return CARGO_TOML.format(own=own, rust=rust, dep=dep)


def lock(own="0.1.0", dep="0.8.9", shared="0.1.0"):
    return CARGO_LOCK.format(own=own, dep=dep, shared=shared)


class Chosen(unittest.TestCase):
    def test_quick_leaves_out_what_needs_the_binary_or_a_browser(self):
        left_out = set(verify.STAGES) - set(verify.chosen(verify.STAGES, quick=True))
        self.assertEqual(left_out, {"chrome", "integration"})

    def test_the_whole_run_takes_every_stage_in_the_order_listed(self):
        self.assertEqual(verify.chosen(verify.STAGES, quick=False), list(verify.STAGES))


class Ready(unittest.TestCase):
    STAGES = {
        "first": (["a"], [], [], True),
        "second": (["b"], ["first"], [], True),
        "last": (["c"], ["first", "second"], [], True),
    }
    ALL = ["first", "second", "last"]

    def test_a_stage_begins_once_what_it_waits_for_has_passed(self):
        self.assertEqual(verify.ready(self.STAGES, self.ALL, set(), set()), ["first"])
        self.assertEqual(verify.ready(self.STAGES, self.ALL, {"first"}, {"first"}), ["second"])
        self.assertEqual(verify.ready(self.STAGES, self.ALL, {"first", "second"}, {"first", "second"}), ["last"])

    def test_a_begun_stage_is_not_begun_again(self):
        self.assertEqual(verify.ready(self.STAGES, self.ALL, set(), {"first"}), [])

    def test_a_stage_that_waits_for_a_failed_one_does_not_begin(self):
        # "second" ended without passing: it has begun, and is not among those that passed
        self.assertEqual(verify.ready(self.STAGES, self.ALL, {"first"}, {"first", "second"}), [])

    def test_a_stage_the_run_does_not_take_is_not_waited_for(self):
        self.assertEqual(verify.ready(self.STAGES, ["second", "last"], set(), set()), ["second"])

    def test_the_rust_tests_wait_for_the_browser_the_page_tests_drive(self):
        names = verify.chosen(verify.STAGES, quick=False)
        compiled = {"deps", "build", "compile"}
        self.assertNotIn("integration", verify.ready(verify.STAGES, names, compiled, compiled))
        fetched = compiled | {"chrome"}
        self.assertIn("integration", verify.ready(verify.STAGES, names, fetched, fetched))


class Command(unittest.TestCase):
    def test_compile_builds_the_tests_when_a_stage_that_runs_them_is_due(self):
        for due in ("clippy", "unit-rust", "integration"):
            with self.subTest(due=due):
                self.assertEqual(verify.command("compile", lambda name: name == due), verify.STAGES["compile"][0])

    def test_compile_checks_only_the_lock_file_when_none_of_them_is_due(self):
        self.assertEqual(verify.command("compile", lambda name: False), verify.LIGHT["compile"])

    def test_another_stage_runs_its_command_whatever_is_due(self):
        self.assertEqual(verify.command("integration", lambda name: False), verify.STAGES["integration"][0])

    def test_every_rust_stage_takes_the_whole_workspace(self):
        for name in ("fmt", "compile", "clippy", "unit-rust"):
            with self.subTest(name=name):
                command = verify.STAGES[name][0]
                self.assertTrue({"--workspace", "--all"} & set(command), command)
        # the integration tests run the binaries the build of the tests made, with the doc
        # tests: of the whole workspace, and of the selection of that build
        self.assertEqual(verify.STAGES["integration"][0][-1], "bin/tests")
        self.assertEqual(TESTS.BUILD[:-1], verify.STAGES["compile"][0])
        self.assertIn("--workspace", TESTS.DOC)

    def test_the_page_is_built_by_what_keeps_the_files_that_did_not_change(self):
        self.assertEqual(verify.STAGES["build"][0][-1], "bin/page-build")


class Why(unittest.TestCase):
    def test_a_failed_stage_names_the_tests_that_failed_each_once(self):
        log = "\n".join([
            "test tags::a ... ok",
            "test queue_waits ... FAILED",
            "test the menu hangs from its button ... FAILED: not so after 60s",
            "---- Running tests queue failed ----",
            "test queue_waits ... FAILED",
            "tests FAILED: 10 run, failed: queue, page",
        ])
        self.assertEqual(verify.why(log), "failed: queue_waits; the menu hangs from its button")

    def test_a_failed_test_tells_where_it_panicked_and_what_it_saw_each_once(self):
        failed = "\n".join([
            "---- fetch_stays stdout ----",
            "",
            "thread 'fetch_stays' (1302144) panicked at tests/tags.rs:583:5:",
            "assertion `left != right` failed",
            "  left: Number(17)",
            " right: Number(17)",
            "note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace",
            "",
        ])
        log = "\n".join([
            "test fetch_stays ... FAILED",
            "test the menu hangs ... FAILED: 375x640: the picture goes below the viewer",
            failed,
            "---- Running tests tags failed ----",
            failed,
        ])
        self.assertEqual(
            verify.panics(log),
            [
                ("the menu hangs", ["375x640: the picture goes below the viewer"]),
                (
                    "fetch_stays",
                    [
                        "panicked at tests/tags.rs:583:5:",
                        "assertion `left != right` failed",
                        "  left: Number(17)",
                        " right: Number(17)",
                    ],
                ),
            ],
        )
        self.assertEqual(verify.panics("test a ... ok\n"), [])

    def test_another_tells_its_last_line(self):
        self.assertEqual(verify.why("Checking image-desk\nerror: could not compile `image-desk`\n\n"), "error: could not compile `image-desk`")
        self.assertEqual(verify.why(""), "")


class Digest(unittest.TestCase):
    FILES = [("a.ts", "1111"), ("b.ts", "2222")]

    def test_the_order_of_the_files_does_not_change_it(self):
        self.assertEqual(verify.digest(["npm", "test"], self.FILES), verify.digest(["npm", "test"], self.FILES[::-1]))

    def test_the_content_of_a_file_changes_it(self):
        changed = [("a.ts", "1111"), ("b.ts", "3333")]
        self.assertNotEqual(verify.digest(["npm", "test"], self.FILES), verify.digest(["npm", "test"], changed))

    def test_the_name_of_a_file_changes_it(self):
        moved = [("a.ts", "1111"), ("c.ts", "2222")]
        self.assertNotEqual(verify.digest(["npm", "test"], self.FILES), verify.digest(["npm", "test"], moved))

    def test_the_command_changes_it(self):
        self.assertNotEqual(verify.digest(["npm", "test"], self.FILES), verify.digest(["npm", "run", "check"], self.FILES))
        self.assertNotEqual(verify.digest(["a", "bc"], self.FILES), verify.digest(["ab", "c"], self.FILES))


class Unversioned(unittest.TestCase):
    def test_the_version_of_the_package_itself_is_left_out_of_cargo_toml(self):
        self.assertEqual(
            verify.unversioned("Cargo.toml", toml(own="0.1.0")),
            verify.unversioned("Cargo.toml", toml(own="0.1.1")),
        )

    def test_other_versions_in_cargo_toml_are_kept(self):
        for other in ({"dep": "0.9.0"}, {"rust": "1.97"}):
            with self.subTest(other=other):
                self.assertNotEqual(
                    verify.unversioned("Cargo.toml", toml()), verify.unversioned("Cargo.toml", toml(**other))
                )

    def test_the_versions_of_the_crates_of_the_workspace_are_left_out_of_cargo_lock(self):
        self.assertEqual(
            verify.unversioned("Cargo.lock", lock(own="0.1.0", shared="0.1.0")),
            verify.unversioned("Cargo.lock", lock(own="0.1.1", shared="0.2.0")),
        )

    def test_the_versions_of_dependencies_in_cargo_lock_are_kept(self):
        self.assertNotEqual(verify.unversioned("Cargo.lock", lock()), verify.unversioned("Cargo.lock", lock(dep="0.9.0")))

    def test_another_file_is_kept_whole(self):
        self.assertEqual(verify.unversioned("client/package.json", toml()), toml())


class Read(unittest.TestCase):
    """What each stage reads, in a repository laid out like this one."""

    FILES = {
        ".gitignore": "/target/\n/client/node_modules/\n/client/dist/\n",
        "README.md": "",
        "DESIGN.md": "",
        "LICENSE": "",
        ".github/workflows/release.yml": "",
        "Cargo.toml": toml(),
        "Cargo.lock": lock(),
        "build.rs": "",
        "clippy.toml": "",
        "rust-toolchain.toml": "",
        "bin/verify": "",
        "bin/browser": "",
        "bin/test_browser.py": "",
        "bin/tests": "",
        "bin/page-build": "",
        "src/db.rs": "",
        "tests/start.rs": "",
        "tests/support/server.rs": "",
        "crates/shared/Cargo.toml": "",
        "crates/shared/src/lib.rs": "",
        "nodes/a-node/__init__.py": "",
        "nodes/a-node/test_a.py": "",
        "client/package.json": "",
        "client/package-lock.json": "",
        "client/tsconfig.json": "",
        "client/vitest.config.ts": "",
        "client/src/lib/desk.svelte.ts": "",
        "client/src/App.test.ts": "",
        "client/dist/index.html": "",
        "target/verify/build.ok": "",
    }

    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)
        for path, text in self.FILES.items():
            (self.root / path).parent.mkdir(parents=True, exist_ok=True)
            (self.root / path).write_text(text)

    def readers(self, path):
        return {
            name
            for name, (_, _, specs, _) in verify.STAGES.items()
            if specs is not None and path in dict(verify.read(specs, root=self.root))
        }

    def test_each_file_is_read_by_the_stages_that_depend_on_it(self):
        # the unit tests of the server too, as it holds the page
        client = {"format", "check", "unit-client", "build", "unit-rust", "integration"}
        rust = {"fmt", "clippy", "unit-rust", "integration"}
        expected = {
            "README.md": set(),
            "LICENSE": set(),
            ".github/workflows/release.yml": set(),
            "DESIGN.md": {"design"},
            "bin/verify": {"self"},
            # the version of the browser the page tests (integration) drive
            "bin/browser": {"self", "chrome", "integration"},
            "bin/test_browser.py": {"self"},
            # what runs the Rust tests, and what builds the page
            "bin/tests": {"self", "integration"},
            "bin/page-build": {"self", "build"},
            "client/src/lib/desk.svelte.ts": client,
            "client/src/App.test.ts": client,
            "client/tsconfig.json": client,
            # the settings of the page's tools: the formatter and the type check read them too
            "client/vitest.config.ts": client,
            "client/package-lock.json": client | {"deps", "design"},
            "src/db.rs": rust,
            "tests/start.rs": rust,
            "tests/support/server.rs": rust,
            # the crates beside the server, in the same workspace
            "crates/shared/Cargo.toml": rust,
            "crates/shared/src/lib.rs": rust,
            # a ComfyUI node of the desk, which a crate builds in, and its tests
            "nodes/a-node/__init__.py": rust | {"nodes"},
            "nodes/a-node/test_a.py": rust | {"nodes"},
            "build.rs": rust,
            "Cargo.lock": rust,
            "Cargo.toml": rust,
            "client/dist/index.html": set(),
            "target/verify/build.ok": set(),
        }
        for path, stages in expected.items():
            with self.subTest(path=path):
                self.assertEqual(self.readers(path), stages)

    def test_a_tracked_file_that_was_removed_is_read_as_gone(self):
        subprocess.run(["git", "add", "src/db.rs"], cwd=self.root, check=True)
        (self.root / "src/db.rs").unlink()
        self.assertEqual(dict(verify.read(["src"], root=self.root))["src/db.rs"], "gone")

    def test_a_change_of_the_own_version_is_not_read(self):
        before = verify.read(["Cargo.toml", "Cargo.lock"], self.root)
        (self.root / "Cargo.toml").write_text(toml(own="0.1.1"))
        (self.root / "Cargo.lock").write_text(lock(own="0.1.1"))
        self.assertEqual(verify.read(["Cargo.toml", "Cargo.lock"], self.root), before)
        (self.root / "Cargo.lock").write_text(lock(own="0.1.1", dep="0.9.0"))
        self.assertNotEqual(verify.read(["Cargo.toml", "Cargo.lock"], self.root), before)


class Remembered(unittest.TestCase):
    """Where a pass is remembered: two checkouts (worktrees) of one repository."""

    def setUp(self):
        top = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.first, self.second = top / "first", top / "second"
        files = {"Cargo.toml": toml(), "src/db.rs": "fn db() {}\n", "client/src/App.svelte": "", "client/package-lock.json": ""}
        for path, text in files.items():
            (self.first / path).parent.mkdir(parents=True, exist_ok=True)
            (self.first / path).write_text(text)
        git = ["git", "-c", "user.name=t", "-c", "user.email=t@t"]
        subprocess.run(["git", "init", "-q"], cwd=self.first, check=True)
        subprocess.run(["git", "add", "."], cwd=self.first, check=True)
        subprocess.run(git + ["commit", "-q", "-m", "files"], cwd=self.first, check=True)
        subprocess.run(["git", "worktree", "add", "-q", "--detach", str(self.second)], cwd=self.first, check=True)

    def now(self, name, root):
        return verify.digest(verify.STAGES[name][0], verify.read(verify.STAGES[name][2], root))

    def test_a_pass_in_one_checkout_counts_in_another_on_the_same_files(self):
        verify.remember("fmt", self.now("fmt", self.first), self.first)
        self.assertTrue(verify.remembered("fmt", self.now("fmt", self.second), self.second))

    def test_it_does_not_count_where_a_file_differs_by_one_byte(self):
        verify.remember("fmt", self.now("fmt", self.first), self.first)
        (self.second / "src/db.rs").write_text("fn db() {}\n\n")
        self.assertFalse(verify.remembered("fmt", self.now("fmt", self.second), self.second))

    def test_a_stage_that_makes_something_in_the_checkout_counts_only_where_it_passed(self):
        for name, made in verify.MAKES.items():
            with self.subTest(name=name):
                for root in (self.first, self.second):
                    (root / made).parent.mkdir(parents=True, exist_ok=True)
                    (root / made).write_text("")
                verify.remember(name, self.now(name, self.first), self.first)
                self.assertTrue(verify.remembered(name, self.now(name, self.first), self.first))
                self.assertFalse(verify.remembered(name, self.now(name, self.second), self.second))
                # and only while what it made is there
                (self.first / made).unlink()
                self.assertFalse(verify.remembered(name, self.now(name, self.first), self.first))

    def test_a_pass_forgotten_in_one_checkout_no_longer_counts_in_the_other(self):
        verify.remember("fmt", self.now("fmt", self.first), self.first)
        verify.forget("fmt", self.now("fmt", self.second), self.second)
        self.assertFalse(verify.remembered("fmt", self.now("fmt", self.first), self.first))

    def test_the_oldest_passes_beyond_those_kept_are_let_go(self):
        passes = [f"{n:064x}" for n in range(verify.KEEP + 1)]
        for n, now in enumerate(passes):
            verify.remember("fmt", now, self.first)
            os.utime(verify.shared(self.first) / "fmt" / now, (n, n))
        self.assertFalse(verify.remembered("fmt", passes[0], self.second))
        self.assertTrue(all(verify.remembered("fmt", now, self.second) for now in passes[1:]))


if __name__ == "__main__":
    unittest.main()
