#!/usr/bin/env bash
# Builds the pinned engine (bmac-core) once and caches it per commit.
# Reads repo= and commit= from core.lock. Launcher worktrees reuse the cache.
# The cmake flags are a placeholder until spike S-1 (ADR-001) settles them.
set -euo pipefail
cd "$(dirname "$0")/.."

repo="$(sed -n 's/^repo=//p' core.lock)"
commit="$(sed -n 's/^commit=//p' core.lock)"
if [ -z "$repo" ] || [ -z "$commit" ]; then
  echo "core.lock is not pinned yet. Spike S-1 picks the base and fills it in." >&2
  exit 1
fi

cache="${BMAC_CORE_CACHE:-$HOME/Library/Caches/bmac/core}/$commit"
if [ -f "$cache/.built" ]; then
  echo "$cache"
  exit 0
fi

src="$cache/src"
mkdir -p "$cache"
if [ ! -d "$src/.git" ]; then
  git clone --filter=blob:none "$repo" "$src" >&2
fi
git -C "$src" fetch --quiet origin "$commit" >&2
git -C "$src" checkout --quiet "$commit" >&2
git -C "$src" submodule update --init --recursive >&2

cmake -S "$src" -B "$cache/build" -G Ninja -DCMAKE_BUILD_TYPE=RelWithDebInfo >&2
ninja -C "$cache/build" >&2
touch "$cache/.built"
echo "$cache"
