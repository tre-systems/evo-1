import init, {
  createEvoOneSimulation,
  ParallelProcessor,
} from "../pkg/evo_1.js";

const SCENARIOS = {
  balanced: {
    label: "Balanced Ecology (Seed 42)",
    agents: 500,
    resources: 500,
    maxAgents: 5000,
    maxResources: 2000,
    seed: 42,
  },
  arena: {
    label: "Predator Arena (Seed 101)",
    agents: 650,
    resources: 420,
    maxAgents: 5000,
    maxResources: 2000,
    seed: 101,
  },
  bloom: {
    label: "Dense Swarm (Seed 303)",
    agents: 800,
    resources: 750,
    maxAgents: 5000,
    maxResources: 2000,
    seed: 303,
  },
  scarcity: {
    label: "Resource Scarcity (Seed 7)",
    agents: 350,
    resources: 260,
    maxAgents: 5000,
    maxResources: 2000,
    seed: 7,
  },
  random: {
    label: "Fresh Random Seed",
    agents: 500,
    resources: 500,
    maxAgents: 5000,
    maxResources: 2000,
    seed: null,
  },
};

const state = {
  simulation: null,
  processor: null,
  isRunning: false,
  parallelInitialized: false,
  frameCount: 0,
  lastFpsTime: performance.now(),
  lastStepTime: performance.now(),
  tempoMultiplier: 1,
  stepAccumulator: 0,
  camera: { zoom: 1, panX: 0, panY: 0 },
  pointer: { active: false, moved: false, startX: 0, startY: 0, lastX: 0, lastY: 0 },
  tool: "feed",
  renderingMode: "-",
  renderingDetail: "",
};

const dom = {
  canvas: document.getElementById("canvas"),
  status: document.getElementById("status"),
  controlPanel: document.getElementById("controlPanel"),
  hidePanelBtn: document.getElementById("hidePanelBtn"),
  showPanelBtn: document.getElementById("showPanelBtn"),
  panelRevealBar: document.getElementById("panelRevealBar"),
  playPauseBtn: document.getElementById("playPauseBtn"),
  hudPlayPauseBtn: document.getElementById("hudPlayPauseBtn"),
  stepBtn: document.getElementById("stepBtn"),
  resetBtn: document.getElementById("resetBtn"),
  fitViewBtn: document.getElementById("fitViewBtn"),
  zoomInBtn: document.getElementById("zoomInBtn"),
  zoomOutBtn: document.getElementById("zoomOutBtn"),
  scenarioSelect: document.getElementById("scenarioSelect"),
  rerollSeedBtn: document.getElementById("rerollSeedBtn"),
  seedDisplay: document.getElementById("seedDisplay"),
  colorModeSelect: document.getElementById("colorModeSelect"),
  simTempo: document.getElementById("simTempo"),
  simTempoValue: document.getElementById("simTempoValue"),
  motionSmoothness: document.getElementById("motionSmoothness"),
  motionSmoothnessValue: document.getElementById("motionSmoothnessValue"),
  motionSpeed: document.getElementById("motionSpeed"),
  motionSpeedValue: document.getElementById("motionSpeedValue"),
  motionWander: document.getElementById("motionWander"),
  motionWanderValue: document.getElementById("motionWanderValue"),
  foodGrowth: document.getElementById("foodGrowth"),
  foodGrowthValue: document.getElementById("foodGrowthValue"),
  birthRate: document.getElementById("birthRate"),
  birthRateValue: document.getElementById("birthRateValue"),
  hudAgents: document.getElementById("hudAgents"),
  hudGen: document.getElementById("hudGen"),
  hudMode: document.getElementById("hudMode"),
  renderingMode: document.getElementById("renderingMode"),
  renderingDetail: document.getElementById("renderingDetail"),
  workerStatus: document.getElementById("workerStatus"),
  workerDetail: document.getElementById("workerDetail"),
};

function updateStatus(message, type = "info") {
  dom.status.className = `status ${type}`;
  dom.status.textContent = message;
}

function setPanelOpen(open, restoreFocus = false) {
  document.body.dataset.panel = open ? "open" : "closed";
  dom.controlPanel.inert = !open;
  dom.panelRevealBar.hidden = open;
  dom.hidePanelBtn.setAttribute("aria-expanded", String(open));
  dom.showPanelBtn.setAttribute("aria-expanded", String(open));

  if (restoreFocus) {
    if (open) {
      dom.hidePanelBtn.focus();
    } else {
      dom.showPanelBtn.focus();
    }
  }
}

function updateRunningUi(running) {
  state.isRunning = running;
  document.body.dataset.running = running ? "true" : "false";
  const label = running ? "Pause" : "Resume";
  dom.playPauseBtn.textContent = label;
  dom.hudPlayPauseBtn.textContent = label;
  dom.playPauseBtn.setAttribute("aria-label", `${label} simulation`);
  dom.hudPlayPauseBtn.setAttribute("aria-label", `${label} simulation`);
  dom.stepBtn.disabled = running || !state.simulation;
}

function syncRangeProgress(input, outputEl, formatter) {
  const min = Number(input.min || 0);
  const max = Number(input.max || 100);
  const val = Number(input.value);
  input.style.setProperty("--attr-min", String(min));
  input.style.setProperty("--attr-max", String(max));
  input.style.setProperty("--control-value", String(val));
  const text = formatter(val);
  outputEl.textContent = text;
  input.setAttribute("aria-valuetext", text);
}

function syncAllSliders() {
  syncRangeProgress(dom.simTempo, dom.simTempoValue, (v) => `${(v / 100).toFixed(2)}×`);
  syncRangeProgress(dom.motionSmoothness, dom.motionSmoothnessValue, (v) => `${v}%`);
  syncRangeProgress(dom.motionSpeed, dom.motionSpeedValue, (v) => `${v}%`);
  syncRangeProgress(dom.motionWander, dom.motionWanderValue, (v) => `${v}%`);
  syncRangeProgress(dom.foodGrowth, dom.foodGrowthValue, (v) => `${v}%`);
  syncRangeProgress(dom.birthRate, dom.birthRateValue, (v) => `${v}%`);
}

function applyMotionControls() {
  syncRangeProgress(dom.motionSmoothness, dom.motionSmoothnessValue, (v) => `${v}%`);
  syncRangeProgress(dom.motionSpeed, dom.motionSpeedValue, (v) => `${v}%`);
  syncRangeProgress(dom.motionWander, dom.motionWanderValue, (v) => `${v}%`);
  if (!state.simulation) return;

  state.simulation.set_motion_controls(
    Number(dom.motionSmoothness.value) / 100,
    Number(dom.motionSpeed.value) / 100,
    Number(dom.motionWander.value) / 100,
  );
}

function applyEcologyControls() {
  syncRangeProgress(dom.foodGrowth, dom.foodGrowthValue, (v) => `${v}%`);
  syncRangeProgress(dom.birthRate, dom.birthRateValue, (v) => `${v}%`);
  if (!state.simulation) return;

  state.simulation.set_ecology_controls(
    Number(dom.foodGrowth.value) / 100,
    Number(dom.birthRate.value) / 100,
  );
}

function applyTempoControl() {
  syncRangeProgress(dom.simTempo, dom.simTempoValue, (v) => `${(v / 100).toFixed(2)}×`);
  state.tempoMultiplier = Number(dom.simTempo.value) / 100;
}

function syncCamera() {
  if (!state.simulation) return;
  state.simulation.set_camera(state.camera.zoom, state.camera.panX, state.camera.panY);
  if (!state.isRunning) {
    state.simulation.render_only();
  }
}

function resetCamera() {
  state.camera = { zoom: 1, panX: 0, panY: 0 };
  syncCamera();
}

function zoomBy(factor) {
  state.camera.zoom = Math.min(Math.max(state.camera.zoom * factor, 0.4), 8.0);
  syncCamera();
}

function resizeCanvas() {
  const rect = dom.canvas.getBoundingClientRect();
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const nextWidth = Math.max(1, Math.round(rect.width * dpr));
  const nextHeight = Math.max(1, Math.round(rect.height * dpr));
  if (dom.canvas.width !== nextWidth || dom.canvas.height !== nextHeight) {
    dom.canvas.width = nextWidth;
    dom.canvas.height = nextHeight;
    if (state.simulation && !state.isRunning) {
      state.simulation.render_only();
    }
  }
}

function updateSeedBadge() {
  if (!state.simulation) return;
  dom.seedDisplay.textContent = `#${state.simulation.get_seed_text()}`;
}

function updateStats(stats) {
  const setText = (id, value) => {
    const el = document.getElementById(id);
    if (el) el.textContent = value;
  };
  const count = (value) => value ?? 0;

  const agents = count(stats.agent_count);
  const maxGen = count(stats.max_generation);
  setText("agentCount", agents);
  setText("resourceCount", count(stats.resource_count));
  setText("totalEnergy", Math.round(count(stats.total_energy)));
  setText("maxGen", maxGen);
  setText("totalKills", count(stats.total_kills));
  setText("totalBirths", count(stats.total_birth_events));
  setText("predatorAgents", count(stats.predator_agents));
  setText("preyAgents", count(stats.prey_agents));
  setText("feedingAgents", count(stats.feeding_agents));
  setText("huntingAgents", count(stats.hunting_agents));
  setText("fleeingAgents", count(stats.fleeing_agents));
  setText("fightingAgents", count(stats.fighting_agents));
  setText("reproducingAgents", count(stats.reproducing_agents));
  setText("reproductionCandidates", count(stats.reproduction_candidates));
  setText("avgAge", Math.round(count(stats.average_age)));
  setText("simStep", count(stats.step));

  dom.hudAgents.textContent = `${agents} agents`;
  dom.hudGen.textContent = `Gen ${maxGen}`;
}

function updateFPS() {
  const now = performance.now();
  const elapsed = now - state.lastFpsTime;
  state.frameCount += 1;
  if (elapsed >= 500) {
    const fps = Math.round((state.frameCount * 1000) / elapsed);
    document.getElementById("fps").textContent = fps;
    state.frameCount = 0;
    state.lastFpsTime = now;
  }
}

function formatRunningBanner() {
  const mode = state.renderingMode;
  const fallback = mode !== "WebGPU";
  const prefix = state.isRunning ? "Running" : "Paused";
  const suffix = fallback ? ` (${mode} fallback)` : ` (${mode})`;
  return {
    message: `${prefix} · Seed #${state.simulation.get_seed_text()}${suffix}`,
    tone: fallback ? "warning" : "success",
  };
}

function refreshBanner() {
  if (!state.simulation) return;
  const { message, tone } = formatRunningBanner();
  updateStatus(message, tone);
}

function stepOnce() {
  if (!state.simulation) return;
  state.simulation.update();
  updateStats(state.simulation.get_stats());
}

function animate(now) {
  if (!state.simulation || !state.isRunning) return;

  const dt = Math.min((now - state.lastStepTime) / 1000, 0.1);
  state.lastStepTime = now;
  state.stepAccumulator += dt * 60 * state.tempoMultiplier;

  const steps = Math.min(Math.floor(state.stepAccumulator), 3);
  if (steps >= 1) {
    state.stepAccumulator -= steps;
    for (let i = 0; i < steps; i += 1) {
      state.simulation.update();
    }
    updateStats(state.simulation.get_stats());
  } else {
    state.simulation.render_only();
  }

  updateFPS();
  requestAnimationFrame(animate);
}

function startSimulation() {
  if (!state.simulation || state.isRunning) return;
  updateRunningUi(true);
  state.lastStepTime = performance.now();
  state.stepAccumulator = 0;
  refreshBanner();
  requestAnimationFrame(animate);
}

function pauseSimulation() {
  if (!state.simulation || !state.isRunning) return;
  updateRunningUi(false);
  refreshBanner();
}

function togglePlayPause() {
  if (state.isRunning) {
    pauseSimulation();
  } else {
    startSimulation();
  }
}

function applyScenario(key, customSeed = undefined) {
  if (!state.simulation) return;
  const preset = SCENARIOS[key] ?? SCENARIOS.balanced;
  const seed = customSeed === undefined ? preset.seed : customSeed;
  state.simulation.reset_with_scenario(
    preset.agents,
    preset.resources,
    preset.maxAgents,
    preset.maxResources,
    seed ?? undefined,
  );
  applyMotionControls();
  applyEcologyControls();
  state.simulation.set_color_mode(Number(dom.colorModeSelect.value));
  resetCamera();
  updateSeedBadge();
  updateStats(state.simulation.get_stats());
  refreshBanner();
}

function handleCanvasInteraction(clientX, clientY) {
  if (!state.simulation) return;
  const rect = dom.canvas.getBoundingClientRect();
  const dprX = dom.canvas.width / Math.max(rect.width, 1);
  const dprY = dom.canvas.height / Math.max(rect.height, 1);
  const canvasX = (clientX - rect.left) * dprX;
  const canvasY = (clientY - rect.top) * dprY;

  const [wx, wy] = state.simulation.canvas_to_world(
    canvasX,
    canvasY,
    dom.canvas.width,
    dom.canvas.height,
  );

  if (state.tool === "spawn") {
    state.simulation.add_agent(wx, wy);
  } else if (state.tool === "feed") {
    state.simulation.add_resource(wx, wy);
  }

  updateStats(state.simulation.get_stats());
  if (!state.isRunning) {
    state.simulation.render_only();
  }
}

function setupCanvasInteractions() {
  dom.canvas.addEventListener(
    "wheel",
    (e) => {
      e.preventDefault();
      zoomBy(Math.exp(-e.deltaY * 0.0012));
    },
    { passive: false },
  );

  dom.canvas.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 && e.pointerType === "mouse") return;
    state.pointer.active = true;
    state.pointer.moved = false;
    state.pointer.startX = e.clientX;
    state.pointer.startY = e.clientY;
    state.pointer.lastX = e.clientX;
    state.pointer.lastY = e.clientY;
    dom.canvas.setPointerCapture(e.pointerId);
  });

  dom.canvas.addEventListener("pointermove", (e) => {
    if (!state.pointer.active) return;
    const totalMove = Math.hypot(
      e.clientX - state.pointer.startX,
      e.clientY - state.pointer.startY,
    );
    if (!state.pointer.moved && totalMove > 4) {
      state.pointer.moved = true;
      document.body.dataset.panning = "true";
    }
    if (!state.pointer.moved) return;

    const rect = dom.canvas.getBoundingClientRect();
    const dpr = dom.canvas.width / Math.max(rect.width, 1);
    const fitScale =
      Math.min(
        dom.canvas.width / state.simulation.get_world_width(),
        dom.canvas.height / state.simulation.get_world_height(),
      ) * 0.96;
    const effectiveScale = Math.max(fitScale * state.camera.zoom, 0.01);
    const dx = ((e.clientX - state.pointer.lastX) * dpr) / effectiveScale;
    const dy = ((e.clientY - state.pointer.lastY) * dpr) / effectiveScale;

    state.camera.panX += dx;
    state.camera.panY += dy;
    state.pointer.lastX = e.clientX;
    state.pointer.lastY = e.clientY;
    syncCamera();
  });

  const endPointer = (e) => {
    if (!state.pointer.active) return;
    const wasTap = !state.pointer.moved;
    state.pointer.active = false;
    state.pointer.moved = false;
    delete document.body.dataset.panning;
    try {
      dom.canvas.releasePointerCapture(e.pointerId);
    } catch {}

    if (wasTap && state.tool !== "pan") {
      if (e.shiftKey && state.tool === "feed") {
        const prevTool = state.tool;
        state.tool = "spawn";
        handleCanvasInteraction(e.clientX, e.clientY);
        state.tool = prevTool;
      } else {
        handleCanvasInteraction(e.clientX, e.clientY);
      }
    }
  };

  dom.canvas.addEventListener("pointerup", endPointer);
  dom.canvas.addEventListener("pointercancel", endPointer);
}

function setupControls() {
  dom.hidePanelBtn.addEventListener("click", () => setPanelOpen(false, true));
  dom.showPanelBtn.addEventListener("click", () => setPanelOpen(true, true));
  dom.playPauseBtn.addEventListener("click", togglePlayPause);
  dom.hudPlayPauseBtn.addEventListener("click", togglePlayPause);
  dom.stepBtn.addEventListener("click", () => {
    if (!state.isRunning) {
      stepOnce();
    }
  });
  dom.resetBtn.addEventListener("click", () => applyScenario(dom.scenarioSelect.value));
  dom.scenarioSelect.addEventListener("change", () => applyScenario(dom.scenarioSelect.value));
  dom.rerollSeedBtn.addEventListener("click", () => {
    const freshSeed = Math.floor(100_000 + Math.random() * 899_999_999);
    applyScenario(dom.scenarioSelect.value, freshSeed);
  });

  dom.colorModeSelect.addEventListener("change", () => {
    if (!state.simulation) return;
    state.simulation.set_color_mode(Number(dom.colorModeSelect.value));
    if (!state.isRunning) state.simulation.render_only();
  });

  dom.fitViewBtn.addEventListener("click", resetCamera);
  dom.zoomInBtn.addEventListener("click", () => zoomBy(1.25));
  dom.zoomOutBtn.addEventListener("click", () => zoomBy(0.8));

  for (const input of document.querySelectorAll('input[name="canvasTool"]')) {
    input.addEventListener("change", (e) => {
      if (e.target.checked) {
        state.tool = e.target.value;
        document.body.dataset.tool = state.tool;
      }
    });
  }

  dom.simTempo.addEventListener("input", applyTempoControl);
  [dom.motionSmoothness, dom.motionSpeed, dom.motionWander].forEach((control) => {
    control.addEventListener("input", applyMotionControls);
  });
  [dom.foodGrowth, dom.birthRate].forEach((control) => {
    control.addEventListener("input", applyEcologyControls);
  });

  document.addEventListener("keydown", (e) => {
    const tag = e.target?.tagName;
    if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA") return;

    if (e.key === " ") {
      e.preventDefault();
      togglePlayPause();
    } else if (e.key === "s" || e.key === "S") {
      if (!state.isRunning) stepOnce();
    } else if (e.key === "r" || e.key === "R") {
      applyScenario(dom.scenarioSelect.value);
    } else if (e.key === "h" || e.key === "H") {
      setPanelOpen(document.body.dataset.panel !== "open", true);
    } else if (e.key === "f" || e.key === "F") {
      resetCamera();
    } else if (e.key === "Escape" && document.body.dataset.panel === "open") {
      setPanelOpen(false, true);
    }
  });
}

async function initializeWorkerThreads() {
  if (!state.processor || state.parallelInitialized) return;

  if (!window.crossOriginIsolated || typeof SharedArrayBuffer === "undefined") {
    state.simulation?.set_parallel_resources_enabled(false);
    dom.workerStatus.textContent = "Single-thread";
    dom.workerDetail.textContent = "Requires COOP/COEP isolation";
    return;
  }

  try {
    dom.workerStatus.textContent = "Starting...";
    dom.workerDetail.textContent = "Booting rayon worker pool";
    await state.processor.initialize();

    if (state.processor.is_rayon_available()) {
      state.parallelInitialized = true;
      state.simulation?.set_parallel_resources_enabled(true);
      const count = state.processor.get_worker_count();
      dom.workerStatus.textContent = `${count} workers`;
      dom.workerDetail.textContent = "WASM SharedArrayBuffer pool";
    } else {
      state.simulation?.set_parallel_resources_enabled(false);
      dom.workerStatus.textContent = "Single-thread";
      dom.workerDetail.textContent = "Compiled without worker pool";
    }
  } catch (error) {
    state.simulation?.set_parallel_resources_enabled(false);
    dom.workerStatus.textContent = "Single-thread";
    dom.workerDetail.textContent = "Worker pool fallback";
    console.warn("CPU worker initialization failed:", error);
  }
}

async function main() {
  const isCompactViewport = window.matchMedia("(max-width: 720px)").matches;
  setPanelOpen(!isCompactViewport, false);
  syncAllSliders();
  setupControls();
  setupCanvasInteractions();
  resizeCanvas();
  window.addEventListener("resize", resizeCanvas);

  try {
    updateStatus("Loading WebAssembly simulation...", "info");
    await init();

    state.processor = new ParallelProcessor();
    dom.workerStatus.textContent = "Checking...";

    const defaultPreset = SCENARIOS[dom.scenarioSelect.value] ?? SCENARIOS.balanced;
    state.simulation = await createEvoOneSimulation("canvas", defaultPreset.seed);
    applyMotionControls();
    applyEcologyControls();
    applyTempoControl();
    state.simulation.set_color_mode(Number(dom.colorModeSelect.value));

    state.renderingMode = state.simulation.get_rendering_mode();
    state.renderingDetail = state.simulation.get_rendering_detail();

    dom.renderingMode.textContent = state.renderingMode;
    dom.renderingDetail.textContent = state.renderingDetail;
    dom.hudMode.textContent = state.renderingMode;

    const rendererCard = dom.renderingMode.closest(".stat-card");
    if (rendererCard) {
      rendererCard.dataset.tone = state.renderingMode === "WebGPU" ? "green" : "warn";
    }

    updateSeedBadge();
    updateStats(state.simulation.get_stats());
    state.simulation.render_only();

    dom.playPauseBtn.disabled = false;
    dom.hudPlayPauseBtn.disabled = false;
    dom.resetBtn.disabled = false;
    dom.rerollSeedBtn.disabled = false;

    startSimulation();
    void initializeWorkerThreads();
  } catch (error) {
    updateStatus(`Initialization failed: ${error}`, "error");
    console.error("Initialization error:", error);
  }
}

main();
