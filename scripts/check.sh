#!/usr/bin/env bash
set -euo pipefail

THREADS_TOOLCHAIN="nightly-2026-05-01"

cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo check --locked --target wasm32-unknown-unknown

if ! rustup toolchain list | grep -q "^${THREADS_TOOLCHAIN}"; then
  echo "Missing ${THREADS_TOOLCHAIN}. Install it with:"
  echo "rustup toolchain install ${THREADS_TOOLCHAIN} --component rust-src --target wasm32-unknown-unknown"
  exit 1
fi

RUSTFLAGS='--cfg getrandom_backend="wasm_js" -C target-feature=+atomics,+bulk-memory -C link-arg=--shared-memory -C link-arg=--max-memory=1073741824 -C link-arg=--import-memory -C link-arg=--export=__heap_base -C link-arg=--export=__wasm_init_tls -C link-arg=--export=__tls_size -C link-arg=--export=__tls_align -C link-arg=--export=__tls_base' \
  RUSTUP_TOOLCHAIN="${THREADS_TOOLCHAIN}" \
  cargo check --locked --target wasm32-unknown-unknown --features wasm-bindgen-rayon -Z build-std=panic_abort,std

node scripts/check-diagrams.mjs
