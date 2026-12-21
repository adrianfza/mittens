#!/bin/sh
# What this is and why: docs/workflow.md, "Keeping the repository clean".
set -eu

max_kb=${MITTENS_MAX_FILE_KB:-2048}
max_deleted=${MITTENS_MAX_DELETED:-25}
mode=${1:-tracked}

git() { command git -c core.quotePath=false "$@"; }

case $mode in
    tracked) files=$(git ls-files) ;;
    --staged) files=$(git diff --cached --name-only --diff-filter=ACMR) ;;
    *) echo "usage: check-tracked.sh [--staged]" >&2; exit 2 ;;
esac

problems=$(mktemp)
trap 'rm -f "$problems"' EXIT

is_build_output() {
    case $1 in
        target/*) return 0 ;;
        */target/*) git cat-file -e ":${1%%/target/*}/Cargo.toml" 2>/dev/null ;;
        *) return 1 ;;
    esac
}

printf '%s\n' "$files" | while IFS= read -r file; do
    [ -n "$file" ] || continue
    if is_build_output "$file"; then
        echo "build output: $file" >> "$problems"
        continue
    fi
    case $file in
        *.exe | *.pdb) echo "program: $file" >> "$problems"; continue ;;
        *.zip | *.7z) echo "archive: $file" >> "$problems"; continue ;;
        *.log) echo "log file (it can hold what you typed): $file" >> "$problems"; continue ;;
        .env | .env.* | */.env | */.env.*) echo "secrets file: $file" >> "$problems"; continue ;;
    esac
    bytes=$(git cat-file -s ":$file" 2>/dev/null) || continue
    if [ "$bytes" -gt $((max_kb * 1024)) ]; then
        echo "bigger than $max_kb KB ($bytes bytes): $file" >> "$problems"
    fi
done

if [ "$mode" = --staged ] && [ -z "${MITTENS_ALLOW_DELETE:-}" ]; then
    deleted=$(git diff --cached --name-only --diff-filter=D | wc -l | tr -d ' ')
    if [ "$deleted" -gt "$max_deleted" ]; then
        echo "this commit deletes $deleted files (the limit is $max_deleted): check git status, a folder may be missing" >> "$problems"
    fi
fi

if [ -s "$problems" ]; then
    echo "check-tracked: this does not belong in the repository:" >&2
    sed 's/^/  /' "$problems" >&2
    echo "Take a file out of git but keep it on disk: git rm -r --cached <path>" >&2
    echo "Delete on purpose: MITTENS_ALLOW_DELETE=1 git commit ...   Skip all checks once: git commit --no-verify" >&2
    exit 1
fi
