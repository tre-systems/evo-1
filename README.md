# evo-1

[![evo-1 live WebGPU selection-field ecology](public/og-preview.png)](https://evo-1.tre.systems/)

`evo-1` is a Rust selection-field evolutionary ecology simulation with two supported runtimes: a native headless runner for reproducible experiments and a WebAssembly browser app ([evo-1.tre.systems](https://evo-1.tre.systems/)) for interactive visualization.

It is the first project in the TRE evo series: a bounded selection-field ecology sandbox where organisms forage, school, flee, hunt, fight, reproduce, decompose, and diverge under visible selection pressure.

## What It Contains

- Modular ECS simulation state using `hecs` (`src/ecs/`), split across components, spatial hash grid, motion settings, perception/schooling, movement/edge repulsion, consumption/combat/decomposition interactions, and reproduction.
- Deterministic seeded simulation core (`SimulationConfig::seed` / `HeadlessConfig::seed` / browser scenario seeds) with bit-identical sequential and parallel resource updates.
- Genetic traits, crossover blending, bounded Gaussian mutation, `pack_mentality` kin schooling, and heritable predator/prey dynamics (`src/genes.rs`).
- Native headless experiment runner with Rayon-enabled resource updates (`src/headless.rs`, `src/bin/headless.rs`).
- Art-first browser app (`index.html`, `styles/app.css`, `js/app.js`, `js/audio.js`) with an unobstructed full-bleed canvas, collapsible controls drawer (ecology trend sparklines, organism inspector, scenario presets, shareable `?seed=` URLs, trait color lenses, motion trails, optional ambient Web Audio, and Fill Screen / Fit World framing), optional `wasm-bindgen-rayon` worker pool, and graceful WebGPU -> WebGL -> Canvas2D rendering fallbacks (`src/renderer/`).
- Graphviz architecture diagrams committed as `.dot` sources and rendered PNGs under `docs/diagrams/`.

## Quick Start

### Prerequisites

- Rust stable (`rustfmt`, `clippy`) for native builds and standard checks.
- `wasm32-unknown-unknown` target on stable for WASM checks.
- `nightly-2026-05-01` with `rust-src` and `wasm32-unknown-unknown` for the threaded WASM build.
- `wasm-pack` `0.15.0` for browser packages.
- Node.js + npm (for Playwright browser smoke verification and Wrangler Pages testing).
- Graphviz for diagram rendering.

```bash
rustup target add wasm32-unknown-unknown
rustup toolchain install nightly-2026-05-01 --component rust-src --target wasm32-unknown-unknown
cargo install wasm-pack --locked --version 0.15.0
npm install
# Install Graphviz with your package manager; on macOS:
brew install graphviz
```

### Browser App

```bash
./scripts/build-wasm.sh
python3 server.py
```

Open `http://127.0.0.1:8000`.

`server.py` binds to `127.0.0.1` and sends the COOP/COEP headers required for `SharedArrayBuffer` and `wasm-bindgen-rayon`.

### Cloudflare Pages

The intended production target is `https://evo-1.tre.systems` on a Cloudflare Pages project named `evo-1`.

Build the deployable static bundle:

```bash
./scripts/build-pages.sh
```

Deploy it directly with Wrangler:

```bash
npx wrangler pages deploy dist --project-name evo-1
```

For the Pages dashboard/Git integration, use `./scripts/build-pages.sh` as the build command and `dist` as the build output directory.

The bundle includes `public/404.html` at its root so missing pages and assets return HTTP 404. With `npx wrangler pages dev dist --ip 127.0.0.1 --port 8788` running, verify routes, isolation headers, and desktop + mobile browser behavior:

```bash
node scripts/check-routing.mjs
node scripts/smoke-browser.mjs
```

Pass an origin as the first argument to either script to verify a deployed site.

### Headless Runner

```bash
cargo run --release --locked --bin headless -- 2.0 20 500 500 3000 2000
```

The positional arguments are:

```text
duration_minutes speed_multiplier initial_agents initial_resources max_agents max_resources [--seed seed]
```

Convenience scripts are available:

```bash
./run_simulation.sh
./run_simulation.sh 1.0 10 200 200 1000 800 202
./run_scenarios.sh
./run_scenarios.sh quick_test
```

`run_scenarios.sh` is the source of truth for the named scenario catalog. Named scenarios carry fixed seeds so ecology changes can be compared across runs.

## Local Checks

Run the full local check suite before pushing code changes:

```bash
./scripts/check.sh
```

It runs formatting, clippy, unit/integration tests, stable WASM checking, the pinned threaded-WASM check (`nightly-2026-05-01`), and Graphviz diagram validation.

Refresh rendered diagrams after editing `.dot` files:

```bash
node scripts/render-diagrams.mjs
node scripts/check-diagrams.mjs
```

## Documentation

- [Agent Notes](AGENTS.md) - verification gate, code map, and architectural rules.
- [Architecture and Patterns](docs/implementation.md) - runtime boundaries, module map, frame pipeline, and recurring implementation patterns.
- [Product Vision](docs/vision.md) - original ambition, research notes, and iteration roadmap.
- [API Reference](docs/api-reference.md) - public Rust, WASM, and headless interfaces.
- [Architecture Diagrams](docs/diagrams/README.md) - Graphviz sources, rendered PNGs, conventions, and render commands.
- [Deployment](docs/deployment.md) - Cloudflare Pages build, headers, and `evo-1.tre.systems` setup.
- [Maintenance Notes](docs/maintenance.md) - required checks, browser smoke test, and deployment status.
- [Documentation Index](docs/README.md) - compact docs map.

## Browser Requirements

The browser app uses WebGPU when available and degrades gracefully to WebGL or Canvas2D when WebGPU is unavailable. Web Workers and `SharedArrayBuffer` require cross-origin isolation; use `python3 server.py` or `npx wrangler pages dev dist` locally so COOP/COEP headers are present.

## License

MIT License. See [LICENSE](LICENSE).
