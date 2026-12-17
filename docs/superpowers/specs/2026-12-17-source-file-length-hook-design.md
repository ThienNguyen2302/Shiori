# Source File Length Hook Design

## Goal

Encourage cohesive source files and prevent oversized files from growing
without changing application behavior or introducing Node dependencies.

## File-length guidance

Add a guideline to `Agent.md`: target roughly 200-400 lines for cohesive
source files. Treat roughly 500-600 lines as a signal to split cohesive
submodules when adding significant responsibilities. Avoid adding unrelated
logic to large files. Any split must preserve existing behavior, public and
crate module paths, and scan, elevation, indexing, and filtering invariants.Q

## Hook and checker

Add a `.githooks/pre-commit` Bash hook and a small self-contained Bash checker.
Git for Windows supplies Bash when invoked from PowerShell or Git Bash.
Mark the hook executable in Git for Unix and macOS. No Python, Node, or
third-party packages are required.

Inspect added, copied, modified, and renamed staged `.rs` files under `src/`.
Do not inspect `tests/`, documentation, generated build outputs, or vendor
directories outside `src/`. Count all lines in matching files, including
inline test modules and a final line without a newline. Read the staged blob,
not the working-tree file.

- At 500 lines or fewer, allow the file without a size warning.
- Above 500 through 800 lines, warn with the path and line count, but allow it.
- Above 800 lines, block new files and files whose committed baseline was 800
  lines or fewer.
- If the committed baseline already exceeds 800 lines, allow the staged file
  only if its line count is no greater than that baseline. Warn with the path,
  staged count, and baseline count. Block growth even by one line.
- Compare a detected rename or copy to its original committed path; use Git's
  rename/copy detection. If Git identifies a changed file as a new addition
  rather than a rename or copy, treat it as new.

Show all warnings and violations, and exit nonzero if any file violates the
policy. Include guidance to split the file, or use `git commit --no-verify`
for an emergency bypass. Git or blob-read failures must produce an explicit
error and a nonzero exit; do not silently skip files. Handle filenames safely,
including spaces and newlines, using NUL-delimited Git output.

## Documentation and verification

Document hook activation in `README.md`:

```text
git config core.hooksPath .githooks
```

Explain the warning, hard limit, existing-file exception, and emergency bypass.
Activation is opt-in per clone; do not change the user's Git configuration.

Exercise the hook in a temporary Git repository without changing the project's
index. Cover 500/501 and 800/801 boundaries, an oversized existing file that
shrinks, stays the same, or grows, new oversized files, detected renames,
filenames containing spaces, and different staged versus unstaged contents.
Check an unterminated final line and explicit failure reporting. Confirm
non-source and unstaged files are ignored.

Do not run Cargo on this machine. On a machine with Rust, run:

```text
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

No application source, public module path, scan, elevation, indexing,
filtering, or layout behavior is changed by this work.
