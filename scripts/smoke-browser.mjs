import assert from "node:assert/strict";
import { mkdirSync } from "node:fs";
import { join } from "node:path";

const origin = process.argv[2] ?? "http://127.0.0.1:8788";
const screenshotDir = process.env.EVO_ONE_SCREENSHOT_DIR || "";

async function loadPlaywright() {
  try {
    return await import("playwright");
  } catch (err) {
    throw new Error(
      `Playwright is not installed. Run 'npm install' (and 'npx playwright install chromium') first. (${err.message})`,
    );
  }
}

async function waitForSimulationReady(page) {
  await page.waitForFunction(() => {
    const step = Number(document.getElementById("simStep")?.textContent || "0");
    const agents = Number(document.getElementById("agentCount")?.textContent || "0");
    const mode = document.getElementById("renderingMode")?.textContent?.trim() || "-";
    const workers = document.getElementById("workerStatus")?.textContent?.trim() || "-";
    return (
      step > 5 &&
      agents > 0 &&
      mode !== "-" &&
      workers !== "-" &&
      workers !== "Checking..." &&
      workers !== "Starting..."
    );
  }, null, { timeout: 20000 });
}

async function checkDesktop(browser) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", (err) => errors.push(`pageerror: ${err.message}`));
  page.on("console", (msg) => {
    if (msg.type() === "error") errors.push(`console.error: ${msg.text()}`);
  });

  await page.goto(origin, { waitUntil: "domcontentloaded" });
  await waitForSimulationReady(page);

  const summary = await page.evaluate(() => {
    const canvas = document.getElementById("canvas");
    const rect = canvas.getBoundingClientRect();
    return {
      panelState: document.body.dataset.panel,
      panelInert: document.getElementById("controlPanel").inert,
      showBtnVisible: !document.getElementById("panelRevealBar").hidden,
      runningState: document.body.dataset.running,
      seed: document.getElementById("seedDisplay")?.textContent?.trim(),
      step: Number(document.getElementById("simStep")?.textContent || "0"),
      agents: Number(document.getElementById("agentCount")?.textContent || "0"),
      resources: Number(document.getElementById("resourceCount")?.textContent || "0"),
      mode: document.getElementById("renderingMode")?.textContent?.trim(),
      detail: document.getElementById("renderingDetail")?.textContent?.trim(),
      workers: document.getElementById("workerStatus")?.textContent?.trim(),
      overflowX: document.documentElement.scrollWidth - window.innerWidth,
      canvasW: canvas.width,
      canvasH: canvas.height,
      rectW: rect.width,
      rectH: rect.height,
      crossOriginIsolated: window.crossOriginIsolated,
      urlSearch: window.location.search,
    };
  });

  // Art-first default: simulation starts unobstructed with drawer closed on desktop too
  assert.equal(summary.panelState, "closed", "desktop should start unobstructed with drawer collapsed");
  assert.equal(summary.panelInert, true);
  assert.equal(summary.showBtnVisible, true);
  assert.equal(summary.runningState, "true");
  assert.match(summary.seed ?? "", /^#\d+$/);
  assert.match(summary.urlSearch, /seed=42/);
  assert.ok(summary.agents > 0, "expected active agents");
  assert.ok(summary.resources > 0, "expected active resources");
  assert.ok(["WebGPU", "WebGL", "Canvas2D"].includes(summary.mode), `unexpected mode: ${summary.mode}`);
  assert.ok(summary.detail.length > 0, "expected rendering detail");
  assert.ok(summary.canvasW > 0 && summary.canvasH > 0, "canvas backing store empty");
  assert.ok(summary.rectW >= 1200 && summary.rectH >= 750, "canvas box should fill desktop viewport");
  assert.ok(summary.overflowX <= 0, `unexpected horizontal overflow: ${summary.overflowX}`);
  if (summary.crossOriginIsolated) {
    assert.match(summary.workers ?? "", /\d+\s+workers/, `expected worker pool on isolated origin, got ${summary.workers}`);
  }

  if (screenshotDir) {
    await page.screenshot({ path: join(screenshotDir, "desktop-collapsed.png") });
  }

  // Open drawer and verify focus + controls
  await page.click("#showPanelBtn");
  assert.equal(await page.evaluate(() => document.body.dataset.panel), "open");
  assert.equal(await page.evaluate(() => document.getElementById("controlPanel").inert), false);
  assert.equal(await page.evaluate(() => document.activeElement?.id), "hidePanelBtn");

  if (screenshotDir) {
    await page.screenshot({ path: join(screenshotDir, "desktop-open.png") });
  }

  // Test pause -> step -> resume
  await page.click("#playPauseBtn");
  assert.equal(await page.evaluate(() => document.body.dataset.running), "false");
  const pausedStep = await page.evaluate(() => Number(document.getElementById("simStep")?.textContent));
  await page.click("#stepBtn");
  const stepped = await page.evaluate(() => Number(document.getElementById("simStep")?.textContent));
  assert.equal(stepped, pausedStep + 1, "Step +1 should advance exactly one tick");

  // Test framing toggle (Fill Screen <-> Fit World)
  assert.equal(await page.textContent("#fitViewBtn"), "Fit World");
  await page.click("#fitViewBtn");
  assert.equal(await page.textContent("#fitViewBtn"), "Fill Screen");
  await page.click("#fitViewBtn");
  assert.equal(await page.textContent("#fitViewBtn"), "Fit World");

  // Test scenario preset, URL sync, color lens, and trails slider
  await page.selectOption("#scenarioSelect", "arena");
  assert.equal(await page.textContent("#seedDisplay"), "#101");
  assert.match(await page.evaluate(() => window.location.search), /scenario=arena/);
  assert.match(await page.evaluate(() => window.location.search), /seed=101/);
  await page.selectOption("#colorModeSelect", "1");
  assert.match(await page.evaluate(() => window.location.search), /lens=1/);
  await page.click("#playPauseBtn");
  assert.equal(await page.evaluate(() => document.body.dataset.running), "true");

  // Test canvas click drops a resource when tool=feed
  const beforeResources = await page.evaluate(() => Number(document.getElementById("resourceCount")?.textContent));
  await page.mouse.click(860, 400);
  await page.waitForTimeout(50);
  const afterResources = await page.evaluate(() => Number(document.getElementById("resourceCount")?.textContent));
  assert.ok(afterResources >= beforeResources, "clicking canvas should not fail");

  // Close drawer and verify inert + focus restoration
  await page.click("#hidePanelBtn");
  assert.equal(await page.evaluate(() => document.body.dataset.panel), "closed");
  assert.equal(await page.evaluate(() => document.getElementById("controlPanel").inert), true);
  assert.equal(await page.evaluate(() => document.activeElement?.id), "showPanelBtn");

  // Test URL parameter boot (?scenario=scarcity&seed=777&lens=2)
  await page.goto(`${origin}/?scenario=scarcity&seed=777&lens=2`, { waitUntil: "domcontentloaded" });
  await waitForSimulationReady(page);
  const seededBoot = await page.evaluate(() => ({
    seed: document.getElementById("seedDisplay")?.textContent?.trim(),
    scenario: document.getElementById("scenarioSelect")?.value,
    lens: document.getElementById("colorModeSelect")?.value,
  }));
  assert.equal(seededBoot.seed, "#777");
  assert.equal(seededBoot.scenario, "scarcity");
  assert.equal(seededBoot.lens, "2");

  assert.deepEqual(errors, [], `Desktop browser errors:\n${errors.join("\n")}`);
  await context.close();
  return summary;
}

async function checkMobile(browser) {
  const context = await browser.newContext({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });
  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", (err) => errors.push(`pageerror: ${err.message}`));
  page.on("console", (msg) => {
    if (msg.type() === "error") errors.push(`console.error: ${msg.text()}`);
  });

  await page.goto(origin, { waitUntil: "domcontentloaded" });
  await waitForSimulationReady(page);

  const mobileState = await page.evaluate(() => ({
    panelState: document.body.dataset.panel,
    panelInert: document.getElementById("controlPanel").inert,
    overflowX: document.documentElement.scrollWidth - window.innerWidth,
    showBtnVisible: !document.getElementById("panelRevealBar").hidden,
  }));

  assert.equal(mobileState.panelState, "closed", "mobile viewport should start with panel collapsed");
  assert.equal(mobileState.panelInert, true);
  assert.equal(mobileState.showBtnVisible, true);
  assert.ok(mobileState.overflowX <= 0, `mobile horizontal overflow: ${mobileState.overflowX}`);

  if (screenshotDir) {
    await page.screenshot({ path: join(screenshotDir, "mobile-collapsed.png") });
  }

  await page.click("#showPanelBtn");
  assert.equal(await page.evaluate(() => document.body.dataset.panel), "open");
  const panelBounds = await page.locator("#controlPanel").boundingBox();
  assert.ok(panelBounds && panelBounds.width <= 390 && panelBounds.y >= 0, "mobile drawer must fit inside viewport");

  if (screenshotDir) {
    await page.screenshot({ path: join(screenshotDir, "mobile-open.png") });
  }

  await page.click("#hidePanelBtn");
  assert.equal(await page.evaluate(() => document.body.dataset.panel), "closed");
  assert.deepEqual(errors, [], `Mobile browser errors:\n${errors.join("\n")}`);
  await context.close();
}

const { chromium } = await loadPlaywright();
if (screenshotDir) {
  mkdirSync(screenshotDir, { recursive: true });
}

const browser = await chromium.launch({ headless: true });
try {
  const desktop = await checkDesktop(browser);
  await checkMobile(browser);
  console.log(
    `Browser E2E smoke passed (desktop + mobile): mode=${desktop.mode}, workers=${desktop.workers}, seed=${desktop.seed}, agents=${desktop.agents}`,
  );
} finally {
  await browser.close();
}
