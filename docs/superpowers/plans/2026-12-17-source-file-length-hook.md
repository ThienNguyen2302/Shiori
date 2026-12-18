# Source File Length Hook Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Warn about large staged Rust source files and prevent oversized files from growing.

**Architecture:** A Git pre-commit hook delegates to a Bash checker that reads staged blobs and committed baselines. Existing oversized files may be committed without growth; no application code or module paths change.

**Tech Stack:** Git, Bash, awk; Python standard library for isolated hook tests only.

## Global Constraints

- Inspect staged added, copied, modified, and renamed `.rs` files under `src/` only, including inline tests.
- Warn above 500 lines; block above 800 except when the committed baseline already exceeds 800 and the staged file does not grow.
- Compare detected renames and copies with their original committed path; treat undetected renames as additions.
- Count a final unterminated line and handle NUL-delimited paths, including spaces and newlines.
- Surface Git and blob-read errors; document `git commit --no-verify` as the emergency bypass.
- Do not add Node, Python, or other runtime dependencies to the hook; do not activate it in the user's Git configuration.
- Preserve application logic, layout, scan, elevation, indexing, filtering, and module paths.
- Do not run Cargo on this machine; list the specified Cargo checks for another machine.

---

### Task 1: Add and verify the staged source-file hook

**Files:**
- Create `.githooks/pre-commit`: executable Git hook delegating to the checker.
- Create `.githooks/check-file-length.sh`: staged-blob and baseline checker.
- Create `.gitattributes`: retain LF hook scripts on Windows checkouts.
- Create `tests/test_file_length_hook.py`: isolated Git-repository regression tests.
- Modify `Agent.md`: source-file length guidance.
- Modify `README.md`: hook activation and policy.

**Interfaces:**
- Hook: no arguments; exit zero when all staged source files pass, nonzero for violations or errors.
- Checker: invoked by the hook from the repository root; reads the Git index and `HEAD`.
- Tests: `python -m unittest discover -s tests -p test_file_length_hook.py`.

- [x] **Step 1: Write the regression tests**

  Create `tests/test_file_length_hook.py`:

  ```python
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
              shutil.copyfile(PROJECT / ".githooks" / name, hooks / name)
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
  ```

- [x] **Step 2: Confirm the tests fail before implementation**

  Run `python -m unittest discover -s tests -p test_file_length_hook.py`.
  Expected: failure because the hook files do not exist. Tests create temporary
  repositories and never stage files in the project repository.

- [x] **Step 3: Implement the hook**

  Create `.gitattributes` containing `.githooks/* text eol=lf` so Git for
  Windows does not check out the hook with a CRLF shebang.

  Create `.githooks/pre-commit` with LF line endings:

  ```bash
  #!/usr/bin/env bash
  set -euo pipefail
  hook_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
  exec bash "$hook_dir/check-file-length.sh"
  ```

  Create `.githooks/check-file-length.sh` with LF line endings:

  ```bash
  #!/usr/bin/env bash
  set -uo pipefail

  listing="$(mktemp)" || { echo "error: cannot create Git listing" >&2; exit 1; }
  trap 'rm -f -- "$listing"' EXIT
  if ! git diff --cached --name-status -z --diff-filter=ACMR \
      --find-renames=50% --find-copies=50% --find-copies-harder \
      --no-ext-diff -- >"$listing"; then
      echo "error: cannot inspect staged files" >&2
      exit 1
  fi

  failed=0
  while IFS= read -r -d '' status; do
      if ! IFS= read -r -d '' first; then
          echo "error: incomplete staged-file listing" >&2
          exit 1
      fi
      case "$status" in
          R*|C*)
              old="$first"
              if ! IFS= read -r -d '' path; then
                  echo "error: incomplete rename or copy listing" >&2
                  exit 1
              fi
              ;;
          A|M) path="$first"; old="$first" ;;
          *) echo "error: unexpected staged-file status: $status" >&2; exit 1 ;;
      esac

      case "$path" in
          src/*.rs) ;;
          *) continue ;;
      esac

      if ! count="$(git cat-file blob ":$path" | awk 'END { print NR }')"; then
          printf 'error: cannot read staged file %q\n' "$path" >&2
          failed=1
          continue
      fi
      if (( count <= 500 )); then
          continue
      fi
      if (( count <= 800 )); then
          printf 'warning: %q has %s lines (over 500)\n' "$path" "$count" >&2
          continue
      fi

      baseline=0
      if [[ "$status" != A ]]; then
          if ! baseline="$(git cat-file blob "HEAD:$old" | awk 'END { print NR }')"; then
              printf 'error: cannot read committed baseline for %q\n' "$old" >&2
              failed=1
              continue
          fi
      fi
      if (( baseline > 800 && count <= baseline )); then
          printf 'warning: %q has %s lines (existing baseline %s)\n' \
              "$path" "$count" "$baseline" >&2
      else
          printf 'error: %q has %s lines (baseline %s; limit 800)\n' \
              "$path" "$count" "$baseline" >&2
          failed=1
      fi
  done <"$listing"

  if (( failed )); then
      echo 'Split oversized files, or bypass in an emergency with git commit --no-verify.' >&2
      exit 1
  fi
  ```

  Preserve the executable bit for `.githooks/pre-commit` in Git. On Windows,
  after staging the new hook, use `git update-index --chmod=+x -- .githooks/pre-commit`;
  on Unix/macOS also run `chmod +x .githooks/pre-commit` before staging.

- [x] **Step 4: Run the hook regression tests**

  Run `python -m unittest discover -s tests -p test_file_length_hook.py`.
  Expected: all tests pass, with the newline-filename case skipped on Windows.
  Put Git Bash's `bin` directory on `PATH` when running from PowerShell, or run
  the command from Git Bash. The tests include a real Git commit in an
  isolated repository; a staged 801-line new source must reject that commit.

- [x] **Step 5: Document the policy**

  Add this bullet to `Agent.md` under **Change discipline**:

  ```markdown
  - Target roughly 200-400 lines for cohesive source files. At roughly 500-600
    lines, consider splitting cohesive submodules when adding significant
    responsibilities instead of piling unrelated logic into large files.
    Preserve behavior, public and crate module paths, and scan, elevation,
    indexing, and filtering invariants.
  ```

  Add this section to `README.md` after **Development checks**:

  ````markdown
  ## Optional source-length hook

  Enable the repository's pre-commit hook once per clone:

  ```powershell
  git config core.hooksPath .githooks
  ```

  The hook checks staged Rust files under `src/`. It warns above 500 lines
  and blocks files above 800 lines. Existing files already above 800 lines
  may be committed only if they do not grow; they still produce a warning.
  Split oversized files into cohesive modules. In an emergency, bypass the
  hook with `git commit --no-verify`.
  ````

  The two inner triple-backtick lines are part of the README section; do not
  add the surrounding outer fence.

- [ ] **Step 6: Review and hand off external verification**

  Run `git --no-pager diff --check` and inspect `git --no-pager status --short`.
  Confirm no Rust source or application behavior changed. Verify the hook is
  recorded executable with `git ls-files --stage -- .githooks/pre-commit` after
  staging; its mode must be `100755`. Do not change the user's `core.hooksPath`.

  On a machine with Rust, run:

  ```powershell
  cargo fmt --check
  cargo clippy --all-targets -- -D warnings
  cargo test
  ```

  Report these checks as pending until their actual results are available.
