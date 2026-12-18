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
