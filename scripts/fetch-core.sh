#!/usr/bin/env bash
# Builds the pinned engine (bmac-core) once and caches it per commit, then puts this workspace's sign-in window
# (crates/signin-window) beside the client on every run, so a cache hit also gets the current one.
# Reads repo= and commit= from core.lock. Launcher worktrees reuse the cache.
# Needs Homebrew cmake, ninja and openssl@3. ANGLE and MoltenVK are not fetched here (ADR-001).
# Prints the cache folder; the client is build/mcpelauncher-client/mcpelauncher-client in it.
set -euo pipefail
cd "$(dirname "$0")/.."

repo="$(sed -n 's/^repo=//p' core.lock)"
commit="$(sed -n 's/^commit=//p' core.lock)"
if [ -z "$repo" ] || [ -z "$commit" ]; then
  echo "core.lock is not pinned yet. Spike S-1 picks the base and fills it in." >&2
  exit 1
fi

cache="${BMAC_CORE_CACHE:-$HOME/Library/Caches/bmac/core}/$commit"

# The client is configured with XAL_WEBVIEW_QT_PATH=., so it runs mcpelauncher-webview from the folder of its own
# resolved path. A game running from this install keeps its helper: the new copy is renamed over the old one.
install_sign_in_helper() {
  local built dest
  built="$(cargo build --release --locked -p signin-window --bin mcpelauncher-webview \
    --message-format=json-render-diagnostics |
    sed -n 's/.*"executable":"\([^"]*mcpelauncher-webview\)".*/\1/p' | tail -n 1)"
  if [ ! -x "$built" ]; then
    echo "cargo did not report a mcpelauncher-webview executable" >&2
    exit 1
  fi
  dest="$cache/build/mcpelauncher-client/mcpelauncher-webview"
  if ! cmp -s "$built" "$dest"; then
    cp "$built" "$dest.tmp.$$"
    mv -f "$dest.tmp.$$" "$dest"
  fi
}

if [ -f "$cache/.built" ]; then
  install_sign_in_helper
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
# Every submodule, nested ones included, is a Riftal-Games repository (docs/upstream/core-build.md).
git -C "$src" submodule update --init --recursive >&2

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
install_sign_in_helper
echo "$cache"
