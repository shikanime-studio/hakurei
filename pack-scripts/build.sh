#!/bin/sh
# Build the scripts of the content packs: `pack-scripts/PACK/NAME` becomes
# `packs/PACK/scripts/NAME.wasm`. The result is committed, so that nobody needs
# this to run the game or to change anything else in a pack.
#
#   rustup target add wasm32-unknown-unknown
#   pack-scripts/build.sh
set -eu
cd "$(dirname "$0")/.."

export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
export CARGO_PROFILE_RELEASE_LTO=true
export CARGO_PROFILE_RELEASE_OPT_LEVEL=s
export CARGO_PROFILE_RELEASE_PANIC=abort
export CARGO_PROFILE_RELEASE_STRIP=symbols
# Paths of this computer have no place in the file.
export RUSTFLAGS="--remap-path-prefix=$HOME=/ --remap-path-prefix=$PWD=/"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}"

for folder in pack-scripts/*/*/; do
  name="$(basename "$folder")"
  pack="$(basename "$(dirname "$folder")")"
  cargo build --release --locked --target wasm32-unknown-unknown \
    --package "$pack-$name"
  built="$(echo "${pack}_$name" | tr - _)"
  mkdir -p "packs/$pack/scripts"
  cp "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/$built.wasm" \
    "packs/$pack/scripts/$name.wasm"
  chmod 644 "packs/$pack/scripts/$name.wasm"
done
