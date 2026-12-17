import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

PROJECT = Path(__file__).resolve().parent.parent
BASH = shutil.which("bash")
if BASH is None:
    raise RuntimeError("Bash is required to run the hook tests")


class FileLengthHookTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="shiori-hook-test-")
        self.addCleanup(self.temp.cleanup)
        self.repo = Path(self.temp.name)
        self.git("init", "-q")
        hooks = self.repo / ".githooks"
        hooks.mkdir()
        for name in ("pre-commit", "check-file-length.sh"):
            source = PROJECT / ".githooks" / name
            self.assertTrue(source.is_file(), f"Hook file missing: {source}")
            shutil.copyfile(source, hooks / name)
        (hooks / "pre-commit").chmod(0o755)
        self.empty_hooks = self.repo / "empty-hooks"
        self.empty_hooks.mkdir()

    def git(self, *args, check=True):
        return subprocess.run(
            ["git", "-C", str(self.repo), *args],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            check=check,
        )

    def write(self, name, lines, final_newline=True):
        path = self.repo / name
        path.parent.mkdir(parents=True, exist_ok=True)
        text = "line\n" * lines
        if lines and not final_newline:
            text = text[:-1]
        path.write_bytes(text.encode("utf-8"))

    def stage(self, *names):
        self.git("add", "--", *names)

    def baseline(self, name, lines):
        self.write(name, lines)
        self.stage(name)
        self.git(
            "-c", f"core.hooksPath={self.empty_hooks}",
            "-c", "user.name=Hook Test",
            "-c", "user.email=hook-test@example.invalid",
            "-c", "commit.gpgsign=false",
            "commit", "-qm", "baseline",
        )

    def run_hook(self):
        return subprocess.run(
            [BASH, str(self.repo / ".githooks" / "pre-commit")],
            cwd=self.repo,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            check=False,
        )

    def test_boundaries_and_unterminated_line(self):
        for lines, expected, warning in (
            (500, 0, False),
            (501, 0, True),
            (800, 0, True),
            (801, 1, True),
        ):
            with self.subTest(lines=lines):
                name = f"src/file-{lines}.rs"
                self.write(name, lines, final_newline=False)
                self.stage(name)
                result = self.run_hook()
                self.assertEqual(result.returncode, expected, result.stderr)
                self.assertEqual(b"file-" in result.stderr, warning)
                self.git("rm", "--cached", "-q", "--", name)

    def test_existing_oversized_file_may_not_grow(self):
        name = "src/legacy.rs"
        self.baseline(name, 801)
        for lines, expected in ((800, 0), (801, 0), (802, 1)):
            with self.subTest(lines=lines):
                self.write(name, lines)
                path = self.repo / name
                path.write_bytes(path.read_bytes().replace(b"line\n", b"changed\n", 1))
                self.stage(name)
                result = self.run_hook()
                self.assertEqual(result.returncode, expected, result.stderr)
                self.assertIn(b"legacy.rs", result.stderr)
                if lines > 800:
                    self.assertIn(b"801", result.stderr)

    def test_staged_content_and_paths_with_spaces(self):
        name = "src/space name.rs"
        self.write(name, 501)
        self.stage(name)
        self.write(name, 900)
        self.write("src/unstaged.rs", 900)
        self.write("tests/ignored.rs", 900)
        self.stage("tests/ignored.rs")
        result = self.run_hook()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(b"501", result.stderr)
        self.assertNotIn(b"900", result.stderr)
        self.assertNotIn(b"ignored.rs", result.stderr)

    @unittest.skipIf(os.name == "nt", "Windows filenames cannot contain newlines")
    def test_path_with_newline(self):
        name = "src/with\nnewline.rs"
        self.write(name, 501)
        self.stage(name)
        result = self.run_hook()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(b"501", result.stderr)

    def test_rename_uses_original_baseline(self):
        self.baseline("src/old.rs", 801)
        os.rename(self.repo / "src/old.rs", self.repo / "src/new name.rs")
        self.git("add", "-A", "--", "src")
        result = self.run_hook()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(b"801", result.stderr)
        self.write("src/new name.rs", 802)
        self.stage("src/new name.rs")
        result = self.run_hook()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"802", result.stderr)

    def test_copy_uses_original_baseline(self):
        self.baseline("src/old.rs", 801)
        shutil.copyfile(self.repo / "src/old.rs", self.repo / "src/copy.rs")
        self.stage("src/copy.rs")
        result = self.run_hook()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(b"801", result.stderr)

    def test_commit_is_blocked_by_hook(self):
        self.write("src/new.rs", 801)
        self.stage("src/new.rs")
        result = self.git(
            "-c", f"core.hooksPath={self.repo / '.githooks'}",
            "-c", "user.name=Hook Test",
            "-c", "user.email=hook-test@example.invalid",
            "-c", "commit.gpgsign=false",
            "commit", "-qm", "oversized",
            check=False,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"800", result.stderr)

    def test_hook_checkout_uses_lf_with_autocrlf(self):
        shutil.copyfile(PROJECT / ".gitattributes", self.repo / ".gitattributes")
        self.stage(".gitattributes", ".githooks")
        self.git(
            "-c", f"core.hooksPath={self.empty_hooks}",
            "-c", "user.name=Hook Test",
            "-c", "user.email=hook-test@example.invalid",
            "-c", "commit.gpgsign=false",
            "commit", "-qm", "hook",
        )
        clone = self.repo / "clone"
        self.git(
            "-c", "core.autocrlf=true",
            "clone", "-q", "--no-hardlinks", str(self.repo), str(clone),
        )
        for name in ("pre-commit", "check-file-length.sh"):
            self.assertNotIn(b"\r\n", (clone / ".githooks" / name).read_bytes())

    def test_git_failure_is_reported(self):
        with tempfile.TemporaryDirectory(prefix="shiori-hook-outside-") as other:
            env = os.environ.copy()
            env["GIT_CEILING_DIRECTORIES"] = str(Path(other).parent)
            result = subprocess.run(
                [BASH, str(self.repo / ".githooks" / "pre-commit")],
                cwd=other,
                env=env,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                check=False,
            )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"error", result.stderr.lower())


if __name__ == "__main__":
    unittest.main()
