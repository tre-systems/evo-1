# Maintenance Notes

`evo-1` is a Rust evolutionary simulation with two supported execution paths:

- Native headless runs for experiments and smoke tests.
- WebAssembly browser runs with WebGPU rendering and WebGL/Canvas2D fallbacks.

The intended live site is `https://evo-1.tre.systems` on a Cloudflare Pages project named `evo-1`. Until that Pages project and custom domain are active, browser smoke tests should use the local development server.

## Required Checks

Run these before pushing code changes:

```bash
./scripts/check.sh
```

`scripts/check.sh` runs formatting, locked clippy/tests, the stable WASM check, the pinned nightly threaded-WASM check (`nightly-2026-05-01`), and the Graphviz diagram check.

For the threaded browser package build:

```bash
./scripts/build-wasm.sh
```

For the Cloudflare Pages bundle:

```bash
./scripts/build-pages.sh
```

The threaded WASM path requires `nightly-2026-05-01` with `rust-src` and `wasm32-unknown-unknown` installed, plus `wasm-pack` `0.15.0`:

```bash
rustup toolchain install nightly-2026-05-01 --component rust-src --target wasm32-unknown-unknown
cargo install wasm-pack --locked --version 0.15.0
```

For a quick native behavior smoke test:

```bash
./run_simulation.sh 0.01 1 10 20 100 100
```

For a reproducible ecology smoke test that should reach later generations:

```bash
./run_simulation.sh 0.01 20 50 100 150 150 7
```

For a reproducible battle smoke test that should show nonzero combat pressure:

```bash
./run_scenarios.sh quick_test
```

## Browser Smoke Test

After building `dist/`, run:

```bash
npx wrangler pages dev dist --ip 127.0.0.1 --port 8788
```

Then run automated routing and browser smoke verification across desktop and mobile viewports:

```bash
node scripts/check-routing.mjs
node scripts/smoke-browser.mjs
```

Or verify manually at `http://127.0.0.1:8788` (or `http://127.0.0.1:8000` with `python3 server.py`):

- The page starts the simulation automatically.
- The population, behavior-state, predator/prey, birth, and kill stats advance without pressing a start button.
- `Pause`, `Step +1`, `Reset`, scenario presets, color lenses, and canvas tools work cleanly on desktop and mobile.
- The runtime panel reports renderer (`WebGPU`, `WebGL`, or `Canvas2D` with fallback detail) and CPU worker status.
- The browser console does not show initialization errors.
