// Generative, fully-synthesized ecological soundscape — no sample files.
// Architecture combines patterns from evo (6-voice lineage-hue chord pad,
// spatial drop pings), galacto (tape saturation, octave-up shimmer reverb,
// coherent 0.1 Hz breathing swell, twinkling harmonic sparkle, soft-attack
// non-startling notes), and geno-2 (dual-channel xorshift32 convolver IR,
// damped feedback delay, gentle master compression, polyphony cap).

const CHORD_FREQS = [110.0, 146.83, 164.81, 220.0, 246.94, 329.63]; // A2 D3 E3 A3 B3 E4 (A sus/add9)
const VOICE_PANS = [-0.68, -0.4, -0.14, 0.14, 0.4, 0.68];
const SPARKLE_FREQS = [440.0, 587.33, 659.25, 880.0]; // A4 D5 E5 A5 (clamped well below 2.2 kHz)
const EVENT_SCALE = [440.0, 493.88, 587.33, 659.25, 739.99, 880.0, 987.77]; // A Dorian / pentatonic upper
const PING_SCALE = [523.25, 587.33, 659.25, 783.99, 880.0, 1046.5]; // C5 D5 E5 G5 A5 C6
const BREATH_RAD_PER_SEC = (Math.PI * 2) / 10.0; // ~0.1 Hz (6 breaths/min)
const MAX_ACTIVE_NOTES = 14;

function makeTapeCurve(drive = 2.5, samples = 1024) {
  const curve = new Float32Array(samples);
  for (let i = 0; i < samples; i += 1) {
    const x = -1 + (2 * i) / (samples - 1);
    curve[i] = Math.tanh(drive * x) / drive;
  }
  return curve;
}

function makeOctaveUpCurve(samples = 1024) {
  const curve = new Float32Array(samples);
  for (let i = 0; i < samples; i += 1) {
    const x = -1 + (2 * i) / (samples - 1);
    curve[i] = 2 * x * x - 1;
  }
  return curve;
}

function makeDeterministicReverbIR(ctx, seconds = 5.0, decayTau = 1.65) {
  const sr = ctx.sampleRate;
  const len = Math.floor(sr * seconds);
  const buf = ctx.createBuffer(2, len, sr);
  const dt = 1 / sr;
  const seeds = [0x1234abcd >>> 0, 0x7890fedc >>> 0];

  for (let ch = 0; ch < 2; ch += 1) {
    const data = buf.getChannelData(ch);
    let seed = seeds[ch];
    let t = 0;
    for (let i = 0; i < len; i += 1) {
      seed ^= (seed << 13) >>> 0;
      seed ^= seed >>> 17;
      seed ^= (seed << 5) >>> 0;
      const noise = (seed / 0xffffffff) * 2 - 1;
      const decay = Math.exp(-t / decayTau);
      const early = Math.max(0, Math.min(1, 1 - t / 0.36));
      data[i] = noise * decay * (0.38 + 0.62 * early);
      t += dt;
    }
  }
  return buf;
}

function makeOceanNoiseBuffer(ctx, seconds = 4.0) {
  const sr = ctx.sampleRate;
  const len = Math.floor(sr * seconds);
  const buf = ctx.createBuffer(2, len, sr);
  const seeds = [0x2468ace1 >>> 0, 0x13579bdf >>> 0];
  for (let ch = 0; ch < 2; ch += 1) {
    const data = buf.getChannelData(ch);
    let seed = seeds[ch];
    let last = 0;
    for (let i = 0; i < len; i += 1) {
      seed ^= (seed << 13) >>> 0;
      seed ^= seed >>> 17;
      seed ^= (seed << 5) >>> 0;
      const white = (seed / 0xffffffff) * 2 - 1;
      // Gentle pink/brown tilt for velvety deep-water texture
      last = last * 0.92 + white * 0.08;
      data[i] = last * 3.2;
    }
  }
  return buf;
}

export class EcologySoundscape {
  constructor() {
    this.ctx = null;
    this.master = null;
    this.brightness = null;
    this.breathGain = null;
    this.reverbSend = null;
    this.delaySend = null;
    this.delayFeedback = null;
    this.padFilter = null;
    this.shimmerGain = null;
    this.voiceGains = [];
    this.subGain = null;
    this.noiseGain = null;
    this.sparkleGain = null;
    this.sparkleFilter = null;

    this.enabled = false;
    this.desiredEnabled = true; // armed for gentle start on first user gesture
    this.paused = false;
    this.volume = 0.48;
    this.lastBirthMs = 0;
    this.lastKillMs = 0;
    this.lastTotals = { births: null, kills: null };
    this.activeNoteEnds = [];
  }

  ensureContext() {
    if (this.ctx) return true;
    const AudioCtx = window.AudioContext || window.webkitAudioContext;
    if (!AudioCtx) return false;

    try {
      const ctx = new AudioCtx();

      // Master chain: master -> subsonic HP -> 4x tape saturator -> living LP -> comp -> breath -> out
      const master = ctx.createGain();
      master.gain.value = 0.0001;

      const subsonicHp = ctx.createBiquadFilter();
      subsonicHp.type = "highpass";
      subsonicHp.frequency.value = 32;
      subsonicHp.Q.value = 0.707;

      const saturator = ctx.createWaveShaper();
      saturator.curve = makeTapeCurve(2.5, 1024);
      saturator.oversample = "2x";

      const brightness = ctx.createBiquadFilter();
      brightness.type = "lowpass";
      brightness.frequency.value = 1150;
      brightness.Q.value = 0.55;

      const comp = ctx.createDynamicsCompressor();
      comp.threshold.value = -20;
      comp.knee.value = 18;
      comp.ratio.value = 3.0;
      comp.attack.value = 0.004;
      comp.release.value = 0.3;

      const breathGain = ctx.createGain();
      breathGain.gain.value = 1.0;

      master.connect(subsonicHp);
      subsonicHp.connect(saturator);
      saturator.connect(brightness);
      brightness.connect(comp);
      comp.connect(breathGain);
      breathGain.connect(ctx.destination);

      // Slow brightness breathing LFO
      const brightnessLfo = ctx.createOscillator();
      brightnessLfo.type = "sine";
      brightnessLfo.frequency.value = 0.055;
      const brightnessLfoDepth = ctx.createGain();
      brightnessLfoDepth.gain.value = 240;
      brightnessLfo.connect(brightnessLfoDepth);
      brightnessLfoDepth.connect(brightness.frequency);
      brightnessLfo.start();

      // Lush damped stereo reverb bus (procedural impulse response)
      const reverbSend = ctx.createGain();
      reverbSend.gain.value = 1.0;
      const convolver = ctx.createConvolver();
      convolver.normalize = true;
      convolver.buffer = makeDeterministicReverbIR(ctx, 3.0, 1.35);
      const reverbLp = ctx.createBiquadFilter();
      reverbLp.type = "lowpass";
      reverbLp.frequency.value = 2100;
      reverbLp.Q.value = 0.5;
      const reverbWet = ctx.createGain();
      reverbWet.gain.value = 0.52;
      reverbSend.connect(convolver);
      convolver.connect(reverbLp);
      reverbLp.connect(reverbWet);
      reverbWet.connect(master);

      // Warm damped feedback delay bus
      const delaySend = ctx.createGain();
      delaySend.gain.value = 1.0;
      const delay = ctx.createDelay(2.0);
      delay.delayTime.value = 0.48;
      const delayTone = ctx.createBiquadFilter();
      delayTone.type = "lowpass";
      delayTone.frequency.value = 1650;
      delayTone.Q.value = 0.68;
      const delayFeedback = ctx.createGain();
      delayFeedback.gain.value = 0.42;
      const delayWet = ctx.createGain();
      delayWet.gain.value = 0.26;
      const delayToReverb = ctx.createGain();
      delayToReverb.gain.value = 0.28;

      delaySend.connect(delay);
      delay.connect(delayTone);
      delayTone.connect(delayFeedback);
      delayFeedback.connect(delay);
      delayTone.connect(delayWet);
      delayWet.connect(master);
      delayTone.connect(delayToReverb);
      delayToReverb.connect(reverbSend);

      // Shared warm pad low-pass + octave-up shimmer tap into reverb
      const padFilter = ctx.createBiquadFilter();
      padFilter.type = "lowpass";
      padFilter.frequency.value = 780;
      padFilter.Q.value = 0.65;
      padFilter.connect(master);
      padFilter.connect(reverbSend);

      const shimmerShaper = ctx.createWaveShaper();
      shimmerShaper.curve = makeOctaveUpCurve(1024);
      shimmerShaper.oversample = "2x";
      const shimmerBand = ctx.createBiquadFilter();
      shimmerBand.type = "bandpass";
      shimmerBand.frequency.value = 1850;
      shimmerBand.Q.value = 0.5;
      const shimmerGain = ctx.createGain();
      shimmerGain.gain.value = 0.0;
      padFilter.connect(shimmerShaper);
      shimmerShaper.connect(shimmerBand);
      shimmerBand.connect(shimmerGain);
      shimmerGain.connect(reverbSend);

      // 6 lineage-hue chord voices: warm detuned sine+triangle pairs + analog drift LFOs
      const voiceGains = [];
      for (let i = 0; i < CHORD_FREQS.length; i += 1) {
        const vg = ctx.createGain();
        vg.gain.value = 0.0;

        const pan = ctx.createStereoPanner();
        pan.pan.value = VOICE_PANS[i];

        const o1 = ctx.createOscillator();
        o1.type = "sine";
        o1.frequency.value = CHORD_FREQS[i];
        o1.detune.value = -5;

        const o2 = ctx.createOscillator();
        o2.type = "triangle";
        o2.frequency.value = CHORD_FREQS[i];
        o2.detune.value = 6;
        const o2Trim = ctx.createGain();
        o2Trim.gain.value = 0.45;

        // Analog drift LFO so sustained voices breathe organically
        const drift = ctx.createOscillator();
        drift.type = "sine";
        drift.frequency.value = 0.027 + i * 0.017;
        const driftDepth = ctx.createGain();
        driftDepth.gain.value = 4.2;
        drift.connect(driftDepth);
        driftDepth.connect(o1.detune);
        driftDepth.connect(o2.detune);
        drift.start();

        o1.connect(vg);
        o2.connect(o2Trim);
        o2Trim.connect(vg);
        vg.connect(pan);
        pan.connect(padFilter);

        const voiceDelaySend = ctx.createGain();
        voiceDelaySend.gain.value = 0.22;
        pan.connect(voiceDelaySend);
        voiceDelaySend.connect(delaySend);

        o1.start();
        o2.start();
        voiceGains.push(vg);
      }

      // Mono sub-bass foundation (55 Hz A1)
      const subOsc = ctx.createOscillator();
      subOsc.type = "sine";
      subOsc.frequency.value = 55;
      const subLp = ctx.createBiquadFilter();
      subLp.type = "lowpass";
      subLp.frequency.value = 115;
      const subGain = ctx.createGain();
      subGain.gain.value = 0.0;
      subOsc.connect(subLp);
      subLp.connect(subGain);
      subGain.connect(master);
      subOsc.start();

      // Subtle abyssal ocean current noise bed
      const noiseSrc = ctx.createBufferSource();
      noiseSrc.buffer = makeOceanNoiseBuffer(ctx, 4.0);
      noiseSrc.loop = true;
      const noiseLp1 = ctx.createBiquadFilter();
      noiseLp1.type = "lowpass";
      noiseLp1.frequency.value = 210;
      noiseLp1.Q.value = 0.4;
      const noiseLp2 = ctx.createBiquadFilter();
      noiseLp2.type = "lowpass";
      noiseLp2.frequency.value = 440;
      noiseLp2.Q.value = 0.4;
      const noiseGain = ctx.createGain();
      noiseGain.gain.value = 0.0;
      noiseSrc.connect(noiseLp1);
      noiseLp1.connect(noiseLp2);
      noiseLp2.connect(noiseGain);
      noiseGain.connect(master);
      noiseSrc.start();

      // Twinkling upper-harmonic plankton sparkle bed
      const sparkleFilter = ctx.createBiquadFilter();
      sparkleFilter.type = "lowpass";
      sparkleFilter.frequency.value = 1900;
      sparkleFilter.Q.value = 0.5;
      const sparkleGain = ctx.createGain();
      sparkleGain.gain.value = 0.0;
      sparkleFilter.connect(sparkleGain);
      sparkleGain.connect(reverbSend);
      sparkleGain.connect(master);

      for (let i = 0; i < SPARKLE_FREQS.length; i += 1) {
        const osc = ctx.createOscillator();
        osc.type = "sine";
        osc.frequency.value = SPARKLE_FREQS[i];
        osc.detune.value = (i - 1.5) * 4;

        const vg = ctx.createGain();
        vg.gain.value = 0.5;
        const lfo = ctx.createOscillator();
        lfo.type = "sine";
        lfo.frequency.value = 0.052 + i * 0.031;
        const lfoDepth = ctx.createGain();
        lfoDepth.gain.value = 0.48;
        lfo.connect(lfoDepth);
        lfoDepth.connect(vg.gain);

        const pan = ctx.createStereoPanner();
        pan.pan.value = (i / (SPARKLE_FREQS.length - 1)) * 1.4 - 0.7;

        osc.connect(vg);
        vg.connect(pan);
        pan.connect(sparkleFilter);
        lfo.start();
        osc.start();
      }

      this.ctx = ctx;
      this.master = master;
      this.brightness = brightness;
      this.breathGain = breathGain;
      this.reverbSend = reverbSend;
      this.delaySend = delaySend;
      this.delayFeedback = delayFeedback;
      this.padFilter = padFilter;
      this.shimmerGain = shimmerGain;
      this.voiceGains = voiceGains;
      this.subGain = subGain;
      this.noiseGain = noiseGain;
      this.sparkleGain = sparkleGain;
      this.sparkleFilter = sparkleFilter;
      return true;
    } catch {
      return false;
    }
  }

  applyGain() {
    if (!this.ctx || !this.master) return;
    const active = this.enabled && !this.paused && !document.hidden;
    const target = active ? Math.max(0.0001, this.volume * 0.52) : 0.0001;
    this.master.gain.setTargetAtTime(target, this.ctx.currentTime, 0.28);
  }

  async setEnabled(enabled) {
    this.desiredEnabled = Boolean(enabled);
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

  async unlockFromGesture() {
    if (!this.desiredEnabled || this.enabled) return this.enabled;
    return this.setEnabled(true);
  }

  async toggle() {
    return this.setEnabled(!this.enabled);
  }

  setVolume(norm) {
    this.volume = Math.min(Math.max(Number(norm) || 0, 0), 1);
    this.applyGain();
  }

  adjustVolume(delta) {
    this.setVolume(this.volume + delta);
    return this.volume;
  }

  setPaused(paused) {
    this.paused = Boolean(paused);
    this.applyGain();
  }

  resetTracking() {
    this.lastTotals = { births: null, kills: null };
  }

  _canSpawnNote(now) {
    this.activeNoteEnds = this.activeNoteEnds.filter((end) => end > now);
    return this.activeNoteEnds.length < MAX_ACTIVE_NOTES;
  }

  updateFromFeatures(features, maxGen = 0) {
    if (!features || features.length < 12) return;
    const pop = features[0] ?? 0;
    const vitality = Math.min(Math.max(features[1] ?? 0, 0), 1);
    const predShare = Math.min(Math.max(features[2] ?? 0, 0), 1);
    const activity = Math.min(Math.max(features[3] ?? 0, 0), 1);
    const births = features[10] ?? 0;
    const kills = features[11] ?? 0;

    if (this.lastTotals.births === null) {
      this.lastTotals = { births, kills };
    }
    const newBirths = Math.max(0, births - this.lastTotals.births);
    const newKills = Math.max(0, kills - this.lastTotals.kills);
    this.lastTotals = { births, kills };

    if (!this.enabled || this.paused || document.hidden || !this.ctx || !this.master) {
      return;
    }

    const t = this.ctx.currentTime;
    const popLevel = Math.min(pop / 520, 1);
    const breath = 0.5 + 0.5 * Math.sin(t * BREATH_RAD_PER_SEC);

    // Master living brightness & coherent 0.1 Hz breath swell
    const cutoff = 360 + 2300 * vitality * (0.45 + 0.55 * popLevel);
    this.brightness?.frequency.setTargetAtTime(cutoff * (0.93 + 0.07 * breath), t, 0.5);
    this.breathGain?.gain.setTargetAtTime(0.9 + 0.1 * breath, t, 0.45);

    // Pad warmth & octave shimmer
    const padCutoff = 260 + 1100 * vitality * (1 - predShare * 0.25);
    this.padFilter?.frequency.setTargetAtTime(padCutoff, t, 0.5);
    this.shimmerGain?.gain.setTargetAtTime(0.11 * vitality * popLevel * (0.65 + 0.35 * breath), t, 0.6);

    // 6-voice harmonic chord shaped directly by on-screen lineage hue distribution
    for (let i = 0; i < this.voiceGains.length; i += 1) {
      const share = Math.max(0, features[4 + i] ?? 0);
      const targetGain = 0.105 * popLevel * Math.pow(share, 0.72) * (0.86 + 0.14 * breath);
      this.voiceGains[i].gain.setTargetAtTime(targetGain, t, 0.45);
    }

    // Sub-bass & deep-water current bed
    this.subGain?.gain.setTargetAtTime(0.16 * popLevel * (0.85 + 0.15 * breath), t, 0.45);
    this.noiseGain?.gain.setTargetAtTime(0.032 * (0.35 + 0.65 * activity) * popLevel, t, 0.6);

    // Delicate high bio-sparkle bed when thriving
    this.sparkleGain?.gain.setTargetAtTime(0.022 * vitality * popLevel * (0.5 + 0.5 * breath), t, 0.7);
    this.delayFeedback?.gain.setTargetAtTime(0.36 + 0.14 * vitality, t, 0.6);

    const nowMs = performance.now();
    if (newBirths > 0 && nowMs - this.lastBirthMs > 280) {
      this.lastBirthMs = nowMs;
      this.playBirthBloom(maxGen, Math.random() * 1.4 - 0.7);
    }
    if (newKills > 0 && nowMs - this.lastKillMs > 380) {
      this.lastKillMs = nowMs;
      this.playPredationSwell(Math.random() * 1.2 - 0.6);
    }
  }

  // Soft-attack non-startling harmonic bloom on ecological births
  playBirthBloom(generation, panPos = 0) {
    if (!this.ctx || !this.enabled || !this._canSpawnNote(this.ctx.currentTime)) return;
    const ctx = this.ctx;
    const t0 = ctx.currentTime + 0.008;
    const dur = 1.25;
    const idx = (generation + Math.floor(Math.random() * EVENT_SCALE.length)) % EVENT_SCALE.length;
    const freq = EVENT_SCALE[idx];

    const osc = ctx.createOscillator();
    osc.type = "sine";
    osc.frequency.setValueAtTime(freq, t0);

    const harmonic = ctx.createOscillator();
    harmonic.type = "triangle";
    harmonic.frequency.setValueAtTime(freq * 1.5, t0);
    const hGain = ctx.createGain();
    hGain.gain.value = 0.18;

    const env = ctx.createGain();
    env.gain.setValueAtTime(0.0001, t0);
    env.gain.linearRampToValueAtTime(0.085, t0 + 0.16);
    env.gain.exponentialRampToValueAtTime(0.0005, t0 + dur);

    const pan = ctx.createStereoPanner();
    pan.pan.value = Math.max(-0.9, Math.min(0.9, panPos));

    osc.connect(env);
    harmonic.connect(hGain);
    hGain.connect(env);
    env.connect(pan);
    pan.connect(this.master);
    pan.connect(this.reverbSend);
    pan.connect(this.delaySend);

    osc.start(t0);
    harmonic.start(t0);
    osc.stop(t0 + dur + 0.08);
    harmonic.stop(t0 + dur + 0.08);
    this.activeNoteEnds.push(t0 + dur + 0.08);
  }

  // Warm dark oceanic sub-swell on predation strikes (never harsh)
  playPredationSwell(panPos = 0) {
    if (!this.ctx || !this.enabled || !this._canSpawnNote(this.ctx.currentTime)) return;
    const ctx = this.ctx;
    const t0 = ctx.currentTime + 0.006;
    const dur = 0.55;

    const osc = ctx.createOscillator();
    osc.type = "triangle";
    osc.frequency.setValueAtTime(146.83, t0);
    osc.frequency.exponentialRampToValueAtTime(82.41, t0 + dur * 0.85);

    const lp = ctx.createBiquadFilter();
    lp.type = "lowpass";
    lp.frequency.value = 380;

    const env = ctx.createGain();
    env.gain.setValueAtTime(0.0001, t0);
    env.gain.linearRampToValueAtTime(0.11, t0 + 0.045);
    env.gain.exponentialRampToValueAtTime(0.0005, t0 + dur);

    const pan = ctx.createStereoPanner();
    pan.pan.value = Math.max(-0.8, Math.min(0.8, panPos));

    osc.connect(lp);
    lp.connect(env);
    env.connect(pan);
    pan.connect(this.master);
    pan.connect(this.reverbSend);

    osc.start(t0);
    osc.stop(t0 + dur + 0.06);
    this.activeNoteEnds.push(t0 + dur + 0.06);
  }

  // Spatial crystalline bell ping on interactive canvas drops (pitch = height, pan = X)
  ping(nx, ny, kind = "feed") {
    if (!this.ctx || !this.enabled || this.ctx.state !== "running") return;
    if (!this._canSpawnNote(this.ctx.currentTime)) return;

    const ctx = this.ctx;
    const t0 = ctx.currentTime + 0.004;
    const clampedY = Math.max(0, Math.min(1, ny));
    const idx = Math.min(
      PING_SCALE.length - 1,
      Math.max(0, Math.floor((1 - clampedY) * PING_SCALE.length)),
    );
    const freq = PING_SCALE[idx] * (kind === "spawn" ? 0.75 : 1.0);
    const dur = 1.05;

    const osc = ctx.createOscillator();
    osc.type = kind === "spawn" ? "sine" : "triangle";
    osc.frequency.setValueAtTime(freq, t0);

    const env = ctx.createGain();
    env.gain.setValueAtTime(0.0001, t0);
    env.gain.linearRampToValueAtTime(0.16, t0 + 0.025);
    env.gain.exponentialRampToValueAtTime(0.0005, t0 + dur);

    const pan = ctx.createStereoPanner();
    pan.pan.value = Math.max(-0.95, Math.min(0.95, nx * 2 - 1));

    osc.connect(env);
    env.connect(pan);
    pan.connect(this.master);
    pan.connect(this.reverbSend);
    pan.connect(this.delaySend);

    osc.start(t0);
    osc.stop(t0 + dur + 0.08);
    this.activeNoteEnds.push(t0 + dur + 0.08);
  }
}
