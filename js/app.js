import init, {
  createEvoOneSimulation,
  ParallelProcessor,
} from "../pkg/evo_1.js";
import { EcologySoundscape } from "./audio.js";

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

const MAX_HISTORY_SAMPLES = 160;
const BASE_SIM_HZ = 30;
const WORLD_FIT_PADDING = 0.985;
const WORLD_COVER_OVERSCAN = 1.01;

const soundscape = new EcologySoundscape();

const state = {
  simulation: null,
  processor: null,
  isRunning: false,
  parallelInitialized: false,
  frameCount: 0,
  lastFpsTime: performance.now(),
  lastStepTime: performance.now(),
  lastStatsUiTime: 0,
  lastAudioUpdateTime: 0,
  lastMaxGen: 0,
  tempoMultiplier: 1,
  stepAccumulator: 0,
  camera: { zoom: 1, panX: 0, panY: 0 },
  fillScreen: true,
  pointer: { active: false, moved: false, startX: 0, startY: 0, lastX: 0, lastY: 0 },
  tool: "feed",
  renderingMode: "-",
  renderingDetail: "",
  history: [],
  lastSampleStep: -1,
};

const dom = {
  canvas: document.getElementById("canvas"),
  status: document.getElementById("status"),
  controlPanel: document.getElementById("controlPanel"),
  hidePanelBtn: document.getElementById("hidePanelBtn"),
  showPanelBtn: document.getElementById("showPanelBtn"),
  panelRevealBar: document.getElementById("panelRevealBar"),
  playPauseBtn: document.getElementById("playPauseBtn"),
  stepBtn: document.getElementById("stepBtn"),
  resetBtn: document.getElementById("resetBtn"),
  fitViewBtn: document.getElementById("fitViewBtn"),
  zoomInBtn: document.getElementById("zoomInBtn"),
  zoomOutBtn: document.getElementById("zoomOutBtn"),
  soundToggleBtn: document.getElementById("soundToggleBtn"),
  soundVolume: document.getElementById("soundVolume"),
  soundVolumeValue: document.getElementById("soundVolumeValue"),
  scenarioSelect: document.getElementById("scenarioSelect"),
  rerollSeedBtn: document.getElementById("rerollSeedBtn"),
  seedDisplay: document.getElementById("seedDisplay"),
  copyLinkBtn: document.getElementById("copyLinkBtn"),
  colorModeSelect: document.getElementById("colorModeSelect"),
  trailPersistence: document.getElementById("trailPersistence"),
  trailPersistenceValue: document.getElementById("trailPersistenceValue"),
  bloomStrength: document.getElementById("bloomStrength"),
  bloomStrengthValue: document.getElementById("bloomStrengthValue"),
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
  sparklineCanvas: document.getElementById("sparklineCanvas"),
  inspectorEmpty: document.getElementById("inspectorEmpty"),
  inspectorCard: document.getElementById("inspectorCard"),
  clearInspectBtn: document.getElementById("clearInspectBtn"),
  inspectSwatch: document.getElementById("inspectSwatch"),
  inspectRole: document.getElementById("inspectRole"),
  inspectMeta: document.getElementById("inspectMeta"),
  inspectKills: document.getElementById("inspectKills"),
  inspectEnergy: document.getElementById("inspectEnergy"),
  inspectAge: document.getElementById("inspectAge"),
  inspectSpeed: document.getElementById("inspectSpeed"),
  inspectSize: document.getElementById("inspectSize"),
  inspectAggression: document.getElementById("inspectAggression"),
  inspectSense: document.getElementById("inspectSense"),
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

  if (open) {
    if (state.simulation) {
      state.lastStatsUiTime = performance.now();
      updateStats(state.simulation.get_stats());
    } else {
      drawSparkline();
      refreshInspector();
    }
  }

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
  dom.playPauseBtn.setAttribute("aria-label", `${label} simulation`);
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
  syncRangeProgress(dom.trailPersistence, dom.trailPersistenceValue, (v) =>
    v === 0 ? "Off" : `${v}%`,
  );
  syncRangeProgress(dom.bloomStrength, dom.bloomStrengthValue, (v) =>
    v === 0 ? "Off" : `${v}%`,
  );
  syncRangeProgress(dom.soundVolume, dom.soundVolumeValue, (v) => `${v}%`);
  syncRangeProgress(dom.simTempo, dom.simTempoValue, (v) => `${(v / 100).toFixed(2)}×`);
  syncRangeProgress(dom.motionSmoothness, dom.motionSmoothnessValue, (v) => `${v}%`);
  syncRangeProgress(dom.motionSpeed, dom.motionSpeedValue, (v) => `${v}%`);
  syncRangeProgress(dom.motionWander, dom.motionWanderValue, (v) => `${v}%`);
  syncRangeProgress(dom.foodGrowth, dom.foodGrowthValue, (v) => `${v}%`);
  syncRangeProgress(dom.birthRate, dom.birthRateValue, (v) => `${v}%`);
}

function applyTrailControl() {
  syncRangeProgress(dom.trailPersistence, dom.trailPersistenceValue, (v) =>
    v === 0 ? "Off" : `${v}%`,
  );
  if (!state.simulation) return;
  state.simulation.set_trail_persistence(Number(dom.trailPersistence.value) / 100);
  if (!state.isRunning) {
    state.simulation.render_only();
  }
}

function applyBloomControl() {
  syncRangeProgress(dom.bloomStrength, dom.bloomStrengthValue, (v) =>
    v === 0 ? "Off" : `${v}%`,
  );
  if (!state.simulation) return;
  state.simulation.set_bloom_strength(Number(dom.bloomStrength.value) / 100);
  if (!state.isRunning) {
    state.simulation.render_only();
  }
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

function syncFramingButton() {
  dom.fitViewBtn.textContent = state.fillScreen ? "Fit World" : "Fill Screen";
  dom.fitViewBtn.setAttribute(
    "aria-label",
    state.fillScreen ? "Fit entire bounded world in view" : "Fill viewport edge-to-edge",
  );
}

function setFillScreen(fill) {
  state.fillScreen = Boolean(fill);
  state.camera = { zoom: 1, panX: 0, panY: 0 };
  syncFramingButton();
  if (!state.simulation) return;
  state.simulation.set_fill_screen(state.fillScreen);
  syncCamera();
}

function toggleFraming() {
  setFillScreen(!state.fillScreen);
}

function syncSoundUi() {
  const on = soundscape.enabled;
  dom.soundToggleBtn.textContent = on ? "Sound: On" : "Sound: Off";
  dom.soundToggleBtn.setAttribute("aria-pressed", String(on));
}

function applySoundVolume() {
  syncRangeProgress(dom.soundVolume, dom.soundVolumeValue, (v) => `${v}%`);
  soundscape.setVolume(Number(dom.soundVolume.value) / 100);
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
  const dpr = Math.min(window.devicePixelRatio || 1, 1.5);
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

function readInitialQueryParams() {
  const params = new URLSearchParams(window.location.search);
  const scenarioRaw = params.get("scenario");
  const scenario = scenarioRaw && Object.hasOwn(SCENARIOS, scenarioRaw) ? scenarioRaw : "balanced";

  const seedRaw = params.get("seed");
  let seed = undefined;
  if (seedRaw !== null && /^\d+$/.test(seedRaw.trim())) {
    const parsed = Number(seedRaw.trim());
    if (Number.isSafeInteger(parsed) && parsed >= 0) {
      seed = parsed;
    }
  }

  const lensRaw = params.get("lens");
  const lens = lensRaw !== null && ["0", "1", "2", "3"].includes(lensRaw) ? lensRaw : "0";
  return { scenario, seed, lens };
}

function syncShareUrl() {
  if (!state.simulation) return;
  const url = new URL(window.location.href);
  url.searchParams.set("scenario", dom.scenarioSelect.value);
  url.searchParams.set("seed", state.simulation.get_seed_text());
  if (dom.colorModeSelect.value !== "0") {
    url.searchParams.set("lens", dom.colorModeSelect.value);
  } else {
    url.searchParams.delete("lens");
  }
  try {
    window.history.replaceState(null, "", url);
  } catch {}
}

function updateSeedBadge() {
  if (!state.simulation) return;
  dom.seedDisplay.textContent = `#${state.simulation.get_seed_text()}`;
  syncShareUrl();
}

function recordHistorySample(stats) {
  const step = stats.step ?? 0;
  if (state.history.length > 0 && step - state.lastSampleStep < 4 && step >= state.lastSampleStep) {
    return;
  }
  state.lastSampleStep = step;
  state.history.push({
    agents: stats.agent_count ?? 0,
    resources: stats.resource_count ?? 0,
    speed: stats.average_speed ?? 0,
  });
  if (state.history.length > MAX_HISTORY_SAMPLES) {
    state.history.shift();
  }
  if (document.body.dataset.panel === "open") {
    drawSparkline();
  }
}

function drawSparkline() {
  const canvas = dom.sparklineCanvas;
  if (!canvas) return;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;

  const w = canvas.width;
  const h = canvas.height;
  ctx.clearRect(0, 0, w, h);

  // Subtle horizontal reference guides
  ctx.strokeStyle = "rgba(214, 227, 248, 0.1)";
  ctx.lineWidth = 1;
  for (const frac of [0.25, 0.5, 0.75]) {
    const y = Math.round(h * frac) + 0.5;
    ctx.beginPath();
    ctx.moveTo(0, y);
    ctx.lineTo(w, y);
    ctx.stroke();
  }

  const samples = state.history;
  if (samples.length < 2) return;

  const maxAgents = Math.max(100, ...samples.map((s) => s.agents));
  const maxResources = Math.max(100, ...samples.map((s) => s.resources));
  const maxSpeed = Math.max(2.6, ...samples.map((s) => s.speed));

  const plotSeries = (selector, maxVal, color, lineWidth = 1.6) => {
    ctx.beginPath();
    for (let i = 0; i < samples.length; i += 1) {
      const x = (i / (samples.length - 1)) * (w - 4) + 2;
      const ratio = Math.min(Math.max(selector(samples[i]) / maxVal, 0), 1);
      const y = h - 5 - ratio * (h - 10);
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.strokeStyle = color;
    ctx.lineWidth = lineWidth;
    ctx.lineJoin = "round";
    ctx.stroke();
  };

  plotSeries((s) => s.resources, maxResources, "rgba(107, 224, 146, 0.85)", 1.4);
  plotSeries((s) => s.speed, maxSpeed, "rgba(235, 183, 120, 0.9)", 1.4);
  plotSeries((s) => s.agents, maxAgents, "#58d8e8", 1.9);
}

function refreshInspector() {
  if (!state.simulation) return;
  const inspected = state.simulation.get_selected_agent();
  if (!inspected) {
    dom.inspectorCard.hidden = true;
    dom.clearInspectBtn.hidden = true;
    dom.inspectorEmpty.hidden = false;
    return;
  }

  dom.inspectorEmpty.hidden = true;
  dom.inspectorCard.hidden = false;
  dom.clearInspectBtn.hidden = false;

  const hue = Math.round(inspected.genes?.color_hue ?? 190);
  dom.inspectSwatch.style.background = `hsl(${hue}, 82%, 58%)`;
  dom.inspectRole.textContent = inspected.is_predator ? "Predator" : "Forager";
  dom.inspectMeta.textContent = `Gen ${inspected.generation} · ${inspected.state}`;
  dom.inspectKills.textContent = `${inspected.kills} ${inspected.kills === 1 ? "kill" : "kills"}`;
  dom.inspectEnergy.textContent = `${Math.round(inspected.energy)}/${Math.round(inspected.max_energy)}`;
  dom.inspectAge.textContent = `${Math.round(inspected.age)}`;
  dom.inspectSpeed.textContent = `${(inspected.genes?.speed ?? 0).toFixed(2)}`;
  dom.inspectSize.textContent = `${(inspected.genes?.size ?? 0).toFixed(2)}`;
  dom.inspectAggression.textContent = `${Math.round((inspected.genes?.aggression ?? 0) * 100)}%`;
  dom.inspectSense.textContent = `${Math.round(inspected.genes?.sense_range ?? 0)}`;
}

function clearSelection() {
  if (!state.simulation) return;
  state.simulation.select_agent(undefined);
  refreshInspector();
  if (!state.isRunning) {
    state.simulation.render_only();
  }
}

function updateStats(stats) {
  const setText = (id, value) => {
    const el = document.getElementById(id);
    if (el) el.textContent = value;
  };
  const count = (value) => value ?? 0;

  setText("agentCount", count(stats.agent_count));
  setText("resourceCount", count(stats.resource_count));
  setText("totalEnergy", Math.round(count(stats.total_energy)));
  const maxGen = count(stats.max_generation);
  state.lastMaxGen = maxGen;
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

  recordHistorySample(stats);
  if (state.simulation) {
    soundscape.updateFromFeatures(
      state.simulation.get_audio_features(),
      count(stats.max_generation),
    );
  }
  if (document.body.dataset.panel === "open") {
    refreshInspector();
  }
}

function updateFPS() {
  const now = performance.now();
  const elapsed = now - state.lastFpsTime;
  state.frameCount += 1;
  if (elapsed >= 500) {
    const fps = Math.round((state.frameCount * 1000) / elapsed);
    const fpsEl = document.getElementById("fps");
    if (fpsEl) fpsEl.textContent = fps;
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

  const dt = Math.min((now - state.lastStepTime) / 1000, 0.08);
  state.lastStepTime = now;
  state.stepAccumulator += dt * BASE_SIM_HZ * state.tempoMultiplier;

  const steps = Math.min(Math.floor(state.stepAccumulator), 2);
  let stepped = false;
  if (steps >= 1) {
    state.stepAccumulator -= steps;
    for (let i = 0; i < steps; i += 1) {
      state.simulation.step_only();
    }
    stepped = true;
  }
  state.simulation.render_with_interp(Math.min(Math.max(state.stepAccumulator, 0), 1));

  if (stepped) {
    const panelOpen = document.body.dataset.panel === "open";
    const statsInterval = panelOpen ? 90 : 250;
    if (now - state.lastStatsUiTime >= statsInterval) {
      state.lastStatsUiTime = now;
      state.lastAudioUpdateTime = now;
      updateStats(state.simulation.get_stats());
    } else if (now - state.lastAudioUpdateTime >= 110) {
      state.lastAudioUpdateTime = now;
      soundscape.updateFromFeatures(state.simulation.get_audio_features(), state.lastMaxGen);
    }
  }

  updateFPS();
  requestAnimationFrame(animate);
}

function startSimulation() {
  if (!state.simulation || state.isRunning) return;
  updateRunningUi(true);
  soundscape.setPaused(false);
  state.lastStepTime = performance.now();
  state.stepAccumulator = 0;
  refreshBanner();
  requestAnimationFrame(animate);
}

function pauseSimulation() {
  if (!state.simulation || !state.isRunning) return;
  updateRunningUi(false);
  soundscape.setPaused(true);
  state.lastStatsUiTime = performance.now();
  updateStats(state.simulation.get_stats());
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
  state.history = [];
  state.lastSampleStep = -1;
  soundscape.resetTracking();
  state.simulation.reset_with_scenario(
    preset.agents,
    preset.resources,
    preset.maxAgents,
    preset.maxResources,
    seed ?? undefined,
  );
  applyMotionControls();
  applyEcologyControls();
  applyTrailControl();
  applyBloomControl();
  state.simulation.set_color_mode(Number(dom.colorModeSelect.value));
  resetCamera();
  updateSeedBadge();
  updateStats(state.simulation.get_stats());
  refreshInspector();
  refreshBanner();
}

function handleCanvasInteraction(clientX, clientY, toolOverride = null) {
  if (!state.simulation) return;
  const activeTool = toolOverride ?? state.tool;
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
  const nx = (clientX - rect.left) / Math.max(rect.width, 1);
  const ny = (clientY - rect.top) / Math.max(rect.height, 1);

  if (activeTool === "inspect") {
    const pickRadius = 26 / Math.max(state.camera.zoom, 0.5);
    const pickedId = state.simulation.pick_agent_at(wx, wy, pickRadius);
    if (pickedId && document.body.dataset.panel !== "open") {
      setPanelOpen(true, false);
    }
    refreshInspector();
  } else if (activeTool === "spawn") {
    state.simulation.add_agent(wx, wy);
    soundscape.ping(nx, ny, "spawn");
    updateStats(state.simulation.get_stats());
  } else if (activeTool === "feed") {
    state.simulation.add_resource(wx, wy);
    soundscape.ping(nx, ny, "feed");
    updateStats(state.simulation.get_stats());
  }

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
    const scaleX = dom.canvas.width / state.simulation.get_world_width();
    const scaleY = dom.canvas.height / state.simulation.get_world_height();
    const baseScale = state.fillScreen
      ? Math.max(scaleX, scaleY) * WORLD_COVER_OVERSCAN
      : Math.min(scaleX, scaleY) * WORLD_FIT_PADDING;
    const effectiveScale = Math.max(baseScale * state.camera.zoom, 0.01);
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

    if (!wasTap) return;
    if (e.altKey) {
      handleCanvasInteraction(e.clientX, e.clientY, "inspect");
    } else if (e.shiftKey && state.tool === "feed") {
      handleCanvasInteraction(e.clientX, e.clientY, "spawn");
    } else if (state.tool !== "pan") {
      handleCanvasInteraction(e.clientX, e.clientY);
    }
  };

  dom.canvas.addEventListener("pointerup", endPointer);
  dom.canvas.addEventListener("pointercancel", endPointer);
}

function setupControls() {
  dom.hidePanelBtn.addEventListener("click", () => setPanelOpen(false, true));
  dom.showPanelBtn.addEventListener("click", () => setPanelOpen(true, true));
  dom.playPauseBtn.addEventListener("click", togglePlayPause);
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

  dom.copyLinkBtn.addEventListener("click", async () => {
    syncShareUrl();
    const shareUrl = window.location.href;
    const prevLabel = dom.copyLinkBtn.textContent;
    try {
      await navigator.clipboard.writeText(shareUrl);
      dom.copyLinkBtn.textContent = "Copied";
    } catch {
      dom.copyLinkBtn.textContent = "Ready";
    }
    window.setTimeout(() => {
      dom.copyLinkBtn.textContent = prevLabel;
    }, 1500);
  });

  dom.clearInspectBtn.addEventListener("click", clearSelection);

  dom.colorModeSelect.addEventListener("change", () => {
    if (!state.simulation) return;
    state.simulation.set_color_mode(Number(dom.colorModeSelect.value));
    syncShareUrl();
    if (!state.isRunning) state.simulation.render_only();
  });

  dom.trailPersistence.addEventListener("input", applyTrailControl);
  dom.bloomStrength.addEventListener("input", applyBloomControl);
  dom.fitViewBtn.addEventListener("click", toggleFraming);
  dom.zoomInBtn.addEventListener("click", () => zoomBy(1.25));
  dom.zoomOutBtn.addEventListener("click", () => zoomBy(0.8));
  dom.soundToggleBtn.addEventListener("click", async () => {
    await soundscape.toggle();
    syncSoundUi();
  });
  dom.soundVolume.addEventListener("input", applySoundVolume);
  document.addEventListener("visibilitychange", () => soundscape.applyGain());

  // Unlock generative Web Audio gently on first user gesture (mirrors evo.tre.systems)
  const armGestureAudio = () => {
    void soundscape.unlockFromGesture().then(syncSoundUi);
  };
  window.addEventListener("pointerdown", armGestureAudio, { once: true, passive: true });
  window.addEventListener("keydown", armGestureAudio, { once: true, passive: true });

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
      toggleFraming();
    } else if (e.key === "m" || e.key === "M") {
      void soundscape.toggle().then(syncSoundUi);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      const next = Math.round(soundscape.adjustVolume(0.08) * 100);
      dom.soundVolume.value = String(next);
      applySoundVolume();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      const next = Math.round(soundscape.adjustVolume(-0.08) * 100);
      dom.soundVolume.value = String(next);
      applySoundVolume();
    } else if (e.key === "Escape") {
      if (document.body.dataset.panel === "open") {
        setPanelOpen(false, true);
      } else {
        clearSelection();
      }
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
  // Art-first default: keep the simulation canvas completely unobstructed on load.
  setPanelOpen(false, false);

  const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (reducedMotion) {
    dom.trailPersistence.value = "0";
  }

  const initialQuery = readInitialQueryParams();
  dom.scenarioSelect.value = initialQuery.scenario;
  dom.colorModeSelect.value = initialQuery.lens;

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

    const preset = SCENARIOS[dom.scenarioSelect.value] ?? SCENARIOS.balanced;
    const initialSeed = initialQuery.seed === undefined ? preset.seed : initialQuery.seed;
    state.simulation = await createEvoOneSimulation("canvas", initialSeed ?? undefined);

    if (
      preset.agents !== 500 ||
      preset.resources !== 500 ||
      preset.maxAgents !== 5000 ||
      preset.maxResources !== 2000
    ) {
      state.simulation.reset_with_scenario(
        preset.agents,
        preset.resources,
        preset.maxAgents,
        preset.maxResources,
        initialSeed ?? undefined,
      );
    }

    applyMotionControls();
    applyEcologyControls();
    applyTempoControl();
    applyTrailControl();
    applyBloomControl();
    applySoundVolume();
    syncFramingButton();
    syncSoundUi();
    state.simulation.set_fill_screen(state.fillScreen);
    state.simulation.set_color_mode(Number(dom.colorModeSelect.value));

    state.renderingMode = state.simulation.get_rendering_mode();
    state.renderingDetail = state.simulation.get_rendering_detail();

    dom.renderingMode.textContent = state.renderingMode;
    dom.renderingDetail.textContent = state.renderingDetail;

    const rendererCard = dom.renderingMode.closest(".stat-card");
    if (rendererCard) {
      rendererCard.dataset.tone = state.renderingMode === "WebGPU" ? "green" : "warn";
    }

    updateSeedBadge();
    updateStats(state.simulation.get_stats());
    refreshInspector();
    state.simulation.render_only();

    dom.playPauseBtn.disabled = false;
    dom.resetBtn.disabled = false;
    dom.rerollSeedBtn.disabled = false;

    startSimulation();
    void initializeWorkerThreads();
  } catch (error) {
    console.error("Failed to initialize simulation:", error);
    updateStatus(`Error: ${error?.message ?? error}`, "error");
    setPanelOpen(true, false);
  }
}

main();
