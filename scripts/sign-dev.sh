#!/usr/bin/env bash
# Signs a dev build with the local identity in BMAC_SIGN_IDENTITY and a fixed identifier. The designated
# requirement then stays the same across rebuilds, so macOS keeps the Keychain access it granted.
# CI and the self-hosted runner never have the identity: with BMAC_SIGN_IDENTITY unset this prints SKIP
# and exits 0. Hardened runtime, entitlements and secure timestamps belong to release signing (ADR-005).
#
# Usage:
#   scripts/sign-dev.sh <binary> <identifier>
#   scripts/sign-dev.sh --run <identifier> <binary> [args...]
# The --run form signs, then runs the binary with args. It is the cargo runner that `just dev` sets.
#
# Messages go to stderr, so the stdout of a binary run with --run stays its own.
set -euo pipefail

usage() {
  echo "usage: sign-dev.sh <binary> <identifier>" >&2
  echo "       sign-dev.sh --run <identifier> <binary> [args...]" >&2
  exit 2
}

run=0
if [ "${1:-}" = "--run" ]; then
  run=1
  shift
  [ $# -ge 2 ] || usage
  identifier="$1"
  binary="$2"
  shift 2
else
  [ $# -eq 2 ] || usage
  binary="$1"
  identifier="$2"
  shift 2
fi

[ -n "$identifier" ] || usage
# A relative path gets ./ so a name starting with - is never read as an option, and exec never
# searches PATH for a bare name.
case "$binary" in
  /*) ;;
  *) binary="./$binary" ;;
esac
if [ ! -f "$binary" ]; then
  echo "sign-dev: no such file: $binary" >&2
  exit 1
fi
name="$(basename "$binary")"

if [ -z "${BMAC_SIGN_IDENTITY:-}" ]; then
  echo "SKIP sign-dev: BMAC_SIGN_IDENTITY not set, $name left as built" >&2
else
  # An ad-hoc designated requirement is the binary's hash, which changes on every rebuild.
  if [ "$BMAC_SIGN_IDENTITY" = "-" ]; then
    echo "sign-dev: BMAC_SIGN_IDENTITY must name a certificate identity, not ad-hoc (-)" >&2
    exit 1
  fi
  # No secure timestamp: it needs Apple's timestamp server on every build, and dev builds never ship.
  codesign --force --sign "$BMAC_SIGN_IDENTITY" --identifier "$identifier" --timestamp=none "$binary"
  codesign --verify --strict "$binary"
  echo "sign-dev: signed $name as $identifier" >&2
fi

if [ "$run" -eq 1 ]; then
  exec "$binary" "$@"
fi
