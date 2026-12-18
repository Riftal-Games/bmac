#!/usr/bin/env bash
# Builds the pinned engine (bmac-core) once and caches it per commit.
# Reads repo= and commit= from core.lock. Launcher worktrees reuse the cache.
# Needs Homebrew cmake, ninja and openssl@3. ANGLE and MoltenVK are not fetched here (ADR-001).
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
# bmac-core's own script checks the submodules out from upstream and applies its patches (docs/upstream/patches.md).
"$src/bmac-prepare.sh" >&2

# Client-only build, no Qt: the flags measured in spike S-1 (docs/decisions/ADR-001).
# CMake 4 refuses the cmake_minimum_required(2.6) of several submodules without the policy floor.
cmake -S "$src" -B "$cache/build" -G Ninja \
  -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_POLICY_VERSION_MINIMUM=3.5 \
  -DCMAKE_OSX_ARCHITECTURES=arm64 \
  -DBUILD_UI=OFF -DBUILD_WEBVIEW=OFF -DENABLE_QT_ERROR_UI=OFF \
  -DMSA_DAEMON_PATH=. -DXAL_WEBVIEW_QT_PATH=. \
  -DUSE_OWN_CURL=ON \
  -DOPENSSL_ROOT_DIR="$(brew --prefix openssl@3)" >&2
ninja -C "$cache/build" >&2
touch "$cache/.built"
echo "$cache"
