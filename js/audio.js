const PENTATONIC_HZ = [293.66, 329.63, 369.99, 440.0, 493.88, 587.33, 659.25, 739.99];

/**
 * Opt-in procedural deep-water Web Audio soundscape driven by ecological births,
 * predation strikes, and swarm density. Always starts muted and creates its
 * AudioContext lazily on user interaction.
 */
export class EcologySoundscape {
  constructor() {
    this.ctx = null;
    this.master = null;
    this.droneFilter = null;
    this.droneGain = null;
    this.enabled = false;
    this.paused = false;
    this.volume = 0.35;
    this.lastBirthMs = 0;
    this.lastKillMs = 0;
    this.lastTotals = { births: null, kills: null };
  }

  ensureContext() {
    if (this.ctx) return true;
    const AudioCtx = window.AudioContext || window.webkitAudioContext;
    if (!AudioCtx) return false;
    try {
      const ctx = new AudioCtx();
      const master = ctx.createGain();
      master.gain.value = 0.0001;
      master.connect(ctx.destination);

      const filter = ctx.createBiquadFilter();
      filter.type = "lowpass";
      filter.frequency.value = 260;
      filter.Q.value = 0.9;

      const droneGain = ctx.createGain();
      droneGain.gain.value = 0.14;
      filter.connect(droneGain);
      droneGain.connect(master);

      for (const [freq, type, detune] of [
        [73.42, "sine", -4],
        [110.0, "triangle", 5],
        [146.83, "sine", 2],
      ]) {
        const osc = ctx.createOscillator();
        const voiceGain = ctx.createGain();
        osc.type = type;
        osc.frequency.value = freq;
        osc.detune.value = detune;
        voiceGain.gain.value = type === "triangle" ? 0.22 : 0.42;
        osc.connect(voiceGain);
        voiceGain.connect(filter);
        osc.start();
      }

      this.ctx = ctx;
      this.master = master;
      this.droneFilter = filter;
      this.droneGain = droneGain;
      return true;
    } catch {
      return false;
    }
  }

  applyGain() {
    if (!this.ctx || !this.master) return;
    const active = this.enabled && !this.paused && !document.hidden;
    const target = active ? Math.max(0.0001, this.volume * 0.45) : 0.0001;
    this.master.gain.setTargetAtTime(target, this.ctx.currentTime, 0.08);
  }

  async setEnabled(enabled) {
    if (enabled) {
      if (!this.ensureContext()) return false;
      if (this.ctx.state === "suspended") {
        try {
          await this.ctx.resume();
        } catch {
          return false;
        }
      }
      this.enabled = true;
      this.applyGain();
      return true;
    }
    this.enabled = false;
    this.applyGain();
    return false;
  }

  async toggle() {
    return this.setEnabled(!this.enabled);
  }

  setVolume(norm) {
    this.volume = Math.min(Math.max(Number(norm) || 0, 0), 1);
    this.applyGain();
  }

  setPaused(paused) {
    this.paused = Boolean(paused);
    this.applyGain();
  }

  resetTracking() {
    this.lastTotals = { births: null, kills: null };
  }

  updateFromStats(stats) {
    const births = stats.total_birth_events ?? 0;
    const kills = stats.total_kill_events ?? stats.total_kills ?? 0;

    if (this.lastTotals.births === null) {
      this.lastTotals = { births, kills };
      return;
    }

    const newBirths = Math.max(0, births - this.lastTotals.births);
    const newKills = Math.max(0, kills - this.lastTotals.kills);
    this.lastTotals = { births, kills };

    if (!this.enabled || this.paused || document.hidden || !this.ctx || !this.master) {
      return;
    }

    const now = performance.now();
    const agents = stats.agent_count ?? 0;
    const density = Math.min(agents / 750, 1);
    this.droneFilter?.frequency.setTargetAtTime(210 + density * 280, this.ctx.currentTime, 0.35);

    if (newBirths > 0 && now - this.lastBirthMs > 170) {
      this.lastBirthMs = now;
      this.playBirthChime(stats.max_generation ?? 0);
    }
    if (newKills > 0 && now - this.lastKillMs > 250) {
      this.lastKillMs = now;
      this.playKillPulse();
    }
  }

  playBirthChime(generation) {
    const t = this.ctx.currentTime;
    const osc = this.ctx.createOscillator();
    const gain = this.ctx.createGain();
    const idx = (generation + Math.floor(Math.random() * PENTATONIC_HZ.length)) % PENTATONIC_HZ.length;

    osc.type = "sine";
    osc.frequency.setValueAtTime(PENTATONIC_HZ[idx], t);
    gain.gain.setValueAtTime(0.0001, t);
    gain.gain.exponentialRampToValueAtTime(0.11, t + 0.025);
    gain.gain.exponentialRampToValueAtTime(0.0001, t + 0.55);

    osc.connect(gain);
    gain.connect(this.master);
    osc.start(t);
    osc.stop(t + 0.6);
  }

  playKillPulse() {
    const t = this.ctx.currentTime;
    const osc = this.ctx.createOscillator();
    const gain = this.ctx.createGain();

    osc.type = "triangle";
    osc.frequency.setValueAtTime(146.83, t);
    osc.frequency.exponentialRampToValueAtTime(82.41, t + 0.24);
    gain.gain.setValueAtTime(0.0001, t);
    gain.gain.exponentialRampToValueAtTime(0.14, t + 0.015);
    gain.gain.exponentialRampToValueAtTime(0.0001, t + 0.28);

    osc.connect(gain);
    gain.connect(this.master);
    osc.start(t);
    osc.stop(t + 0.32);
  }
}
