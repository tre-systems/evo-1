# Agent Notes

Operational guidance for repo agents working in `evo-1`.

## Project

`evo-1` is the original TRE selection-field evolutionary ecology simulation with two supported runtimes: a native headless runner for reproducible experiments and a WebAssembly browser app for interactive visualization.

Read these before substantial work:

- [docs/implementation.md](docs/implementation.md) — runtime boundaries, module map, frame pipeline, and patterns.
- [docs/api-reference.md](docs/api-reference.md) — public Rust, WASM, and headless APIs.
- [docs/diagrams/README.md](docs/diagrams/README.md) — Graphviz sources, rendered PNGs, and diagram checks.
- [docs/deployment.md](docs/deployment.md) — Cloudflare Pages build (`dist/`) and COOP/COEP header requirements.

## Verification

Run the full check suite before pushing changes:

```bash
./scripts/check.sh
```

Individual checks mirrored in `.github/workflows/ci.yml`:

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo check --locked --target wasm32-unknown-unknown
RUSTFLAGS='--cfg getrandom_backend="wasm_js" -C target-feature=+atomics,+bulk-memory -C link-arg=--shared-memory -C link-arg=--max-memory=1073741824 -C link-arg=--import-memory -C link-arg=--export=__heap_base -C link-arg=--export=__wasm_init_tls -C link-arg=--export=__tls_size -C link-arg=--export=__tls_align -C link-arg=--export=__tls_base' \
  RUSTUP_TOOLCHAIN=nightly-2026-05-01 \
  cargo check --locked --target wasm32-unknown-unknown --features wasm-bindgen-rayon -Z build-std=panic_abort,std
node scripts/check-diagrams.mjs
```

Browser bundle and E2E verification:

```bash
./scripts/build-pages.sh
npx wrangler pages dev dist --ip 127.0.0.1 --port 8788
node scripts/check-routing.mjs
node scripts/smoke-browser.mjs
```

Keep the pinned nightly toolchain (`nightly-2026-05-01`) and `wasm-pack` version (`0.15.0`) aligned across `.github/workflows/ci.yml`, `scripts/`, `README.md`, and docs.

## Architecture Rules

- Keep platform adapters (`src/lib.rs`, `src/headless.rs`, `src/bin/headless.rs`, `src/renderer/`) separate from core simulation rules (`src/ecs/`, `src/simulation/`, `src/genes.rs`).
- All random draws in simulation runs flow through `EcsWorld`'s seeded `StdRng` so seeded experiments and parallel vs sequential resource updates remain bit-for-bit deterministic.
- `agent::Agent` and `resource::Resource` are read-only snapshot DTOs; domain mutations belong in `src/ecs/`.
- `src/render_data.rs` owns cross-platform instance packing, HSL color conversion, and `ViewportTransform` coordinate mapping so desktop/mobile browser behavior is testable natively with `cargo test`.
- Rendering falls back gracefully from WebGPU (`src/renderer/webgpu.rs` + `organisms.wgsl`) to WebGL (`src/renderer/webgl.rs`) to Canvas2D (`src/renderer/canvas2d.rs`).

## Code Map

- WASM bindings + native test facade: `src/lib.rs` (`EvoOneSimulation`, `createEvoOneSimulation`, `ParallelProcessor`, `HeadlessSimulation`)
- Simulation facade + stats: `src/simulation/mod.rs`, `src/simulation/stats.rs`
- ECS world & domain systems: `src/ecs/mod.rs`, `src/ecs/components.rs`, `src/ecs/spatial.rs`, `src/ecs/motion.rs`, `src/ecs/decisions.rs`, `src/ecs/interactions.rs`, `src/ecs/reproduction.rs`
- Genetics: `src/genes.rs`
- Shared render transforms & instance packing: `src/render_data.rs`
- Browser renderers (wasm32-only): `src/renderer/mod.rs`, `src/renderer/webgpu.rs`, `src/renderer/webgpu_bridge.js`, `src/renderer/organisms.wgsl`, `src/renderer/webgl.rs`, `src/renderer/canvas2d.rs`
- Native runner: `src/headless.rs`, `src/bin/headless.rs`
- Browser UI: `index.html`, `styles/app.css`, `js/app.js`

## Docs & Diagrams

- Write docs in present tense describing current behavior.
- Update `.dot` sources under `docs/diagrams/` and regenerate PNGs via `node scripts/render-diagrams.mjs && node scripts/check-diagrams.mjs` whenever system boundaries or pipeline stages change.
