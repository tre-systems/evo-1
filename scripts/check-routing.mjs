import assert from "node:assert/strict";

const origin = new URL(process.argv[2] ?? "http://127.0.0.1:8788");

async function check(path, expected) {
  const response = await fetch(new URL(path, origin), {
    redirect: "manual",
    signal: AbortSignal.timeout(15000),
  });
  assert.equal(response.status, expected, path);
  return response;
}

const home = await check("/", 200);
const html = await home.text();
assert.match(html, /<canvas\b/);
assert.match(html, /id="seedDisplay"/);
assert.equal(home.headers.get("cross-origin-opener-policy"), "same-origin");
assert.equal(home.headers.get("cross-origin-embedder-policy"), "require-corp");

const css = await check("/styles/app.css", 200);
assert.match(css.headers.get("content-type") ?? "", /^text\/css\b/);
await css.body?.cancel();

const appJs = await check("/js/app.js", 200);
assert.match(appJs.headers.get("content-type") ?? "", /javascript/);
await appJs.body?.cancel();

const audioJs = await check("/js/audio.js", 200);
assert.match(audioJs.headers.get("content-type") ?? "", /javascript/);
await audioJs.body?.cancel();

const favicon = await check("/favicon.svg", 200);
assert.match(favicon.headers.get("content-type") ?? "", /svg/);
await favicon.body?.cancel();

const ogPreview = await check("/og-preview.png", 200);
assert.match(ogPreview.headers.get("content-type") ?? "", /^image\/png\b/);
await ogPreview.body?.cancel();

const wasm = await check("/pkg/evo_1_bg.wasm", 200);
assert.match(wasm.headers.get("content-type") ?? "", /^application\/wasm\b/);
await wasm.body?.cancel();

for (const path of ["/routing-check/missing-page", "/pkg/missing.wasm", "/assets/missing.css"]) {
  const response = await check(path, 404);
  const body = await response.text();
  assert.match(body, /<h1>Page not found<\/h1>/);
  assert.match(body, /href="\/"/);
  assert.doesNotMatch(body, /<canvas\b/i);
}
console.log("Homepage, assets, isolation headers, WASM and 404 routes passed.");
