#!/usr/bin/env bash
# Verify the cross-platform render-backend + Linux devshell wiring.
#
# There is no cargo step in CI (see .github/workflows/nix.yaml), so this is the
# project's ad-hoc gate for the invariants that keep the client buildable and
# runnable on Linux without regressing macOS.
#
# Usage: ./scripts/verify-portability.sh
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1

pass=0
fail=0
chk() {
  if [ "$2" -eq 0 ]; then
    echo "PASS  $1"
    pass=$((pass + 1))
  else
    echo "FAIL  $1"
    fail=$((fail + 1))
  fi
}

# --- static invariants -------------------------------------------------------

grep -q 'Backends::PRIMARY' hakurei-app/src/main.rs
chk "render backend is PRIMARY" $?

! grep -q 'Backends::METAL' hakurei-app/src/main.rs
chk "no macOS-only METAL pin" $?

# PRIMARY must exclude GL: naga 24's GLSL backend hits unreachable!() in the
# upscaling pipeline. Assert against wgpu's own source, not from memory --
# a wgpu bump that folds GL into PRIMARY must fail here.
wgpu_types=$(find ~/.config/cargo/registry/src -maxdepth 2 -name 'wgpu-types-*' -type d 2>/dev/null | head -1)
if [ -n "$wgpu_types" ]; then
  tr -d '\r' <"$wgpu_types/src/lib.rs" | grep -Pzoq \
    'const PRIMARY = Self::VULKAN.bits\(\)\s*\|\s*Self::METAL.bits\(\)\s*\|\s*Self::DX12.bits\(\)\s*\|\s*Self::BROWSER_WEBGPU.bits\(\);'
  chk "wgpu PRIMARY excludes GL" $?
else
  echo "SKIP  wgpu PRIMARY excludes GL (registry not vendored)"
fi

grep -q 'resolver = "3"' Cargo.toml
chk "workspace resolver matches edition 2024" $?

grep -q 'lib.optionals pkgs.stdenv.hostPlatform.isLinux' flake.nix
chk "Linux-only packages guarded (keeps darwin eval)" $?

# graphicsLibs must be bound once and reused, not duplicated.
[ "$(grep -c 'graphicsLibs' flake.nix)" -eq 3 ]
chk "graphicsLibs defined once, used twice" $?

# --- behavioral checks (inside the devshell) ---------------------------------

nix develop --accept-flake-config --no-pure-eval --command bash -c '
  pkg-config --exists alsa    || exit 21   # alsa-sys build.rs
  pkg-config --exists libudev || exit 22   # libudev-sys build.rs
  cargo build --workspace 2>&1 | grep -q "defaulting to .resolver" && exit 23
  cargo build --workspace 2>&1 | tail -1 | grep -q Finished || exit 24
  cargo test -p hakurei-core 2>&1 | grep -q "test result: FAILED" && exit 25
  exit 0
' >/dev/null 2>&1
chk "devshell: sys libs resolve, no resolver warning, build + core tests green" $?

# Runtime adapter. Requires a GPU/display; skipped in headless CI.
if [ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]; then
  nix develop --accept-flake-config --no-pure-eval --command bash -c '
    timeout 90 cargo run -p hakurei-app 2>&1 | grep -q "AdapterInfo"
  ' >/dev/null 2>&1
  chk "runtime: wgpu acquires an adapter" $?
else
  echo "SKIP  runtime adapter check (no display)"
fi

echo "----"
echo "passed=$pass failed=$fail"
[ "$fail" -eq 0 ]
