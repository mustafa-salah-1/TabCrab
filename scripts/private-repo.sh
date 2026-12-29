#!/usr/bin/env bash
# Explicit, one-time operation. Never push to an existing destination.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=mustafa-salah-1/brave-browser-mcp-rust
test "$(git branch --show-current)" = main
test -z "$(git status --porcelain)"
test -z "$(git remote)"
git ls-files --error-unmatch Cargo.lock >/dev/null
gh auth status --hostname github.com
if gh repo view "$repo" >/dev/null 2>&1; then
    echo 'Repository already exists. Inspect the destination manually.' >&2
    exit 1
fi
# A failed lookup is insufficient proof of absence. Require successful creation.
gh repo create "$repo" --private --source=. --remote=origin
test "$(gh repo view "$repo" --json visibility --jq .visibility)" = PRIVATE
case "$(git remote get-url --push origin)" in
    "https://github.com/$repo"|"https://github.com/$repo.git"|"git@github.com:$repo.git") ;;
    *) echo 'Unexpected origin. Stopping before push.' >&2; exit 1 ;;
esac
git push -u origin main
