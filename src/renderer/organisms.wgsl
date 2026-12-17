struct Uniforms {
  worldSize: vec2<f32>,
  canvasSize: vec2<f32>,
  camera: vec4<f32>, // x = scale, y = centerWorldX, z = centerWorldY, w = time
  params: vec4<f32>, // x = kind (0=resource, 1=agent, 4=selection, 5=pulse), y = colorMode, z = unused, w = interpAlpha
};

@group(0) @binding(0) var<uniform> uniforms: Uniforms;

struct VertexOut {
  @builtin(position) position: vec4<f32>,
  @location(0) local: vec2<f32>,
  @location(1) hue: f32,
  @location(2) energy: f32,
  @location(3) state: f32,
  @location(4) traits: vec4<f32>,
  @location(5) genetics: vec4<f32>,
  @location(6) kind: f32,
  @location(7) motionSeed: vec2<f32>, // x = normalized speed (0..1), y = stable genotype seed
};

fn hslToRgb(hue: f32, saturation: f32, lightness: f32) -> vec3<f32> {
  let wrappedHue = ((hue % 360.0) + 360.0) % 360.0;
  let c = (1.0 - abs(2.0 * lightness - 1.0)) * saturation;
  let h = wrappedHue / 60.0;
  let x = c * (1.0 - abs((h % 2.0) - 1.0));
  var rgb = vec3<f32>(0.0);
  if (h < 1.0) {
    rgb = vec3<f32>(c, x, 0.0);
  } else if (h < 2.0) {
    rgb = vec3<f32>(x, c, 0.0);
  } else if (h < 3.0) {
    rgb = vec3<f32>(0.0, c, x);
  } else if (h < 4.0) {
    rgb = vec3<f32>(0.0, x, c);
  } else if (h < 5.0) {
    rgb = vec3<f32>(x, 0.0, c);
  } else {
    rgb = vec3<f32>(c, 0.0, x);
  }
  let m = lightness - c * 0.5;
  return rgb + vec3<f32>(m);
}

fn stateTint(state: f32) -> vec3<f32> {
  if (state < 0.5) {
    return vec3<f32>(0.42, 0.80, 0.98); // Seeking
  }
  if (state < 1.5) {
    return vec3<f32>(1.00, 0.30, 0.22); // Hunting
  }
  if (state < 2.5) {
    return vec3<f32>(0.34, 0.98, 0.56); // Feeding
  }
  if (state < 3.5) {
    return vec3<f32>(1.00, 0.84, 0.34); // Reproducing
  }
  if (state < 4.5) {
    return vec3<f32>(1.00, 0.44, 0.16); // Fighting
  }
  return vec3<f32>(0.36, 0.86, 1.00);   // Fleeing
}

fn resolveAgentColor(
  hue: f32,
  energy: f32,
  state: f32,
  aggression: f32,
  isPredator: f32,
  colorMode: f32,
) -> vec3<f32> {
  let geneColor = hslToRgb(hue, 0.84, 0.50 + energy * 0.16);
  let behaviorColor = stateTint(state);
  let roleColor = select(
    hslToRgb(188.0, 0.86, 0.54 + energy * 0.14),
    hslToRgb(14.0, 0.92, 0.54 + energy * 0.14),
    isPredator >= 0.5
  );
  let energyColor = hslToRgb(225.0 - energy * 170.0, 0.88, 0.50 + energy * 0.16);

  var color = mix(geneColor, behaviorColor, 0.24 + aggression * 0.16);
  if (colorMode > 2.5) {
    color = behaviorColor;
  } else if (colorMode > 1.5) {
    color = energyColor;
  } else if (colorMode > 0.5) {
    color = roleColor;
  }
  return color;
}

fn worldToClip(worldPos: vec2<f32>) -> vec4<f32> {
  let canvasPos = uniforms.canvasSize * 0.5 + (worldPos - uniforms.camera.yz) * uniforms.camera.x;
  let clip = (canvasPos / uniforms.canvasSize) * 2.0 - 1.0;
  return vec4<f32>(clip.x, -clip.y, 0.0, 1.0);
}

@vertex
fn vs_main(
  @builtin(vertex_index) vertexIndex: u32,
  @location(0) rawCenter: vec2<f32>,
  @location(1) velocity: vec2<f32>,
  @location(2) size: f32,
  @location(3) hue: f32,
  @location(4) energy: f32,
  @location(5) state: f32,
  @location(6) traits: vec4<f32>,   // x=spawn, y=death, z=aggression, w=stealth
  @location(7) genetics: vec4<f32>, // x=isPredator, y=speedGene, z=senseGene, w=packMentality
) -> VertexOut {
  var corners = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>( 1.0, -1.0),
    vec2<f32>(-1.0,  1.0),
    vec2<f32>(-1.0,  1.0),
    vec2<f32>( 1.0, -1.0),
    vec2<f32>( 1.0,  1.0),
  );

  let local = corners[vertexIndex];
  let kind = uniforms.params.x;

  // Selection ring & ecological event pulses
  if (kind > 3.5) {
    let position = rawCenter + local * size;
    var out: VertexOut;
    out.position = worldToClip(position);
    out.local = local;
    out.hue = hue;
    out.energy = energy;
    out.state = state;
    out.traits = traits;
    out.genetics = genetics;
    out.kind = kind;
    out.motionSeed = vec2<f32>(0.0, 0.0);
    return out;
  }

  let isAgent = kind > 0.5;
  let interp = select(0.0, uniforms.params.w * 0.16667, isAgent);
  let center = clamp(rawCenter + velocity * interp, vec2<f32>(0.0), uniforms.worldSize);

  let speed = length(velocity);
  let speedNorm = clamp(speed / 3.4, 0.0, 1.0);
  var direction = vec2<f32>(1.0, 0.0);
  if (speed > 0.0001) {
    direction = normalize(velocity);
  }
  let tangent = vec2<f32>(-direction.y, direction.x);

  // Stable per-genotype visual seed (independent of instance index so spawns/deaths never flicker)
  let seed = fract(
    sin(
      hue * 0.1731 +
      genetics.y * 91.7 +
      genetics.z * 53.3 +
      genetics.w * 37.1 +
      rawCenter.x * select(0.013, 0.0, isAgent) +
      rawCenter.y * select(0.019, 0.0, isAgent)
    ) * 43758.5453
  );

  let time = uniforms.camera.w;
  if (!isAgent) {
    // Organic plankton bloom quad: shrinks as patch is grazed down
    let resourceBreath = 1.0 + 0.08 * sin(time * 1.45 + seed * 6.28318);
    let radius = size * (1.15 + energy * 0.95) * resourceBreath;
    let position = center + local * radius;
    var out: VertexOut;
    out.position = worldToClip(position);
    out.local = local;
    out.hue = hue;
    out.energy = energy;
    out.state = state;
    out.traits = traits;
    out.genetics = genetics;
    out.kind = kind;
    out.motionSeed = vec2<f32>(0.0, seed);
    return out;
  }

  let aggression = traits.z;
  let isPredator = genetics.x;
  let speedGene = genetics.y;
  let senseGene = genetics.z;
  let packGene = genetics.w;

  // Generous quad margin so swimming tail undulation, cilia lobes, and sense halos never clip
  let baseLen = 1.65 + aggression * 0.35 + speedGene * 0.28 + isPredator * 0.22 + packGene * 0.12;
  let baseWid = 1.38 + senseGene * 0.18 + (1.0 - isPredator) * 0.12;
  let agentBreath = 1.0 + 0.04 * sin(time * (2.0 + speedGene * 1.6) + seed * 6.28318);
  let birthExpand = select(1.0, 1.0 + (1.0 - traits.x) * 0.45, traits.x < 0.98);

  let worldOffset =
    direction * local.x * size * baseLen * agentBreath * birthExpand +
    tangent * local.y * size * baseWid * agentBreath * birthExpand;
  let position = center + worldOffset;

  var out: VertexOut;
  out.position = worldToClip(position);
  out.local = local;
  out.hue = hue;
  out.energy = energy;
  out.state = state;
  out.traits = traits;
  out.genetics = genetics;
  out.kind = kind;
  out.motionSeed = vec2<f32>(speedNorm, seed);
  return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
  let time = uniforms.camera.w;
  let seed = in.motionSeed.y;

  // World-space ecological event pulses (HDR additive: 0=birth, 1=predation strike, 2=nutrient bloom)
  if (in.kind > 4.5) {
    let dist = length(in.local);
    if (dist > 1.0) {
      discard;
    }
    let progress = in.energy;
    let fade = in.traits.x;
    let ringCenter = mix(0.24, 0.90, progress);
    let ring = smoothstep(0.17, 0.0, abs(dist - ringCenter));
    let flash = (1.0 - smoothstep(0.0, 0.50, dist)) * pow(max(0.0, 1.0 - progress), 2.0);

    var pulseColor = mix(hslToRgb(in.hue, 0.85, 0.72), vec3<f32>(1.00, 0.88, 0.52), 0.40) * 1.45;
    if (in.state > 1.5) {
      pulseColor = vec3<f32>(0.36, 1.05, 0.64) * 1.15; // nutrient bloom
    } else if (in.state > 0.5) {
      pulseColor = mix(vec3<f32>(1.35, 0.36, 0.22), vec3<f32>(1.45, 0.88, 0.36), flash); // predation strike
    }

    let intensity = (ring * 0.72 + flash * 0.62) * fade * fade;
    return vec4<f32>(pulseColor * intensity, intensity);
  }

  // Inspected organism selection targeting ring (drawn crisp on swapchain)
  if (in.kind > 3.5) {
    let dist = length(in.local);
    if (dist > 1.0) {
      discard;
    }
    let pulse = 0.5 + 0.5 * sin(time * 4.2);
    let outerRing = smoothstep(0.96, 0.84, dist) * smoothstep(0.72, 0.84, dist);
    let innerRing = smoothstep(0.60, 0.52, dist) * smoothstep(0.44, 0.52, dist);
    let angle = atan2(in.local.y, in.local.x);
    let ticks = smoothstep(0.55, 0.85, sin(angle * 4.0 + time * 1.4));
    let ringCol = mix(vec3<f32>(0.34, 0.90, 0.98), vec3<f32>(1.00, 0.86, 0.44), ticks * 0.45);
    let alpha = outerRing * (0.72 + 0.22 * pulse) + innerRing * 0.32;
    return vec4<f32>(ringCol, min(alpha, 0.94));
  }

  // Living bioluminescent plankton nutrient gardens (drawn into HDR scene before organisms)
  if (in.kind < 0.5) {
    let rawSq = dot(in.local, in.local);
    if (rawSq > 1.25) {
      discard;
    }
    let angle = atan2(in.local.y, in.local.x);
    let t = time * 0.55;
    let wobble =
      sin(angle * 3.0 + seed * 6.28318 + t) * 0.08 +
      sin(angle * 5.0 - seed * 11.3 - t * 0.7) * 0.04;
    let dist = length(in.local) / (1.0 + wobble);
    if (dist > 1.0) {
      discard;
    }

    let spawn = in.traits.x;
    let depletion = in.traits.y;
    let glow = max(0.0, 1.0 - dist);
    let soft = glow * glow;
    let core = pow(glow, 4.2);
    let shimmer = 0.90 + 0.10 * sin(time * 1.6 + seed * 6.28318 + dist * 3.4);

    // Rich food glows warm emerald-gold; grazed-out spores cool to dim teal
    let lush = vec3<f32>(0.26, 0.96, 0.52);
    let spent = vec3<f32>(0.05, 0.22, 0.28);
    let tint = mix(spent, lush, in.energy);
    let vitality = (0.30 + in.energy * 0.95) * (1.0 - depletion * 0.80) * (0.45 + spawn * 0.55);
    let field = (soft * 0.34 + core * 1.12) * vitality * shimmer;
    return vec4<f32>(tint * field, min(soft * 0.55 * vitality + core * 0.45, 0.72));
  }

  // Lifelike undulating organisms with species-distinct body plans & HDR bioluminescence
  let rawSq = dot(in.local, in.local);
  let spawn = in.traits.x;
  if (rawSq > 1.15 && spawn >= 0.98) {
    discard;
  }
  let motion = in.motionSeed.x;
  let death = in.traits.y;
  let aggression = in.traits.z;
  let stealth = in.traits.w;
  let isPredator = in.genetics.x;
  let speedGene = in.genetics.y;
  let senseGene = in.genetics.z;
  let packGene = in.genetics.w;

  let along = in.local.x;
  let across = in.local.y;

  // Active swimming undulation along body axis — moving cells visibly wiggle as they swim!
  let swimFreq = 2.6 + speedGene * 3.8 + motion * 4.4;
  let swimPhase = time * swimFreq + seed * 6.28318;
  let tailEnvelope = smoothstep(0.28, -0.92, along);
  let waveAmp = (0.06 + motion * 0.13) * (0.75 + speedGene * 0.45);
  let tailWave = sin(swimPhase - along * 5.0) * waveAmp * tailEnvelope;

  // Archetype morphology driven by evolved genes:
  // - Predators: sleek razor dart with dorsal flares
  // - Schoolers (high pack): graceful streamlined teardrop fish
  // - Solitary/grazers: organic soft-lobed amoeba/diatom with breathing cilia
  let streamline = clamp(speedGene * 0.55 + motion * 0.25 + isPredator * 0.30, 0.0, 1.0);
  var width = mix(0.76, 0.42, streamline);
  var lobeFreq = 5.0;
  var lobeAmp = 0.045;

  if (isPredator >= 0.5) {
    width *= 0.82;
    lobeFreq = 3.0;
    lobeAmp = 0.04;
  } else if (packGene >= 0.52) {
    width *= 0.90;
    lobeFreq = 4.0;
    lobeAmp = 0.035;
  } else {
    width = mix(width, 0.78, 0.45);
    lobeFreq = 6.0;
    lobeAmp = 0.085;
  }

  // Taper prow & slender swimming tail
  let frontTaper = mix(1.0, select(0.78, 0.54, isPredator >= 0.5), smoothstep(0.18, 0.96, along));
  let rearTaper = mix(0.38, 1.05, smoothstep(-0.98, 0.22, along));
  let effWidth = max(width * frontTaper * rearTaper, 0.14);

  let shaped = vec2<f32>(along * 1.12, (across + tailWave) / effWidth);
  let angle = atan2(shaped.y, shaped.x);
  let breathe = time * (1.3 + speedGene * 1.5);
  let wobble =
    sin(angle * lobeFreq + seed * 6.28318 + breathe) * lobeAmp +
    sin(angle * (lobeFreq + 2.0) - seed * 9.1 - breathe * 0.7) * lobeAmp * 0.45;
  let baseRadius = 0.86 - lobeAmp;
  let bodyDist = length(shaped) / max(0.55, baseRadius + wobble);
  let rawDist = length(in.local);

  // Delicate expanding birth ring while spawn_fade < 0.98
  var birthRipple = 0.0;
  if (spawn < 0.98 && rawDist <= 1.0) {
    let ringPos = 0.32 + spawn * 0.62;
    birthRipple = smoothstep(0.10, 0.0, abs(rawDist - ringPos)) * (1.0 - spawn) * 0.95;
  }

  if (bodyDist > 1.25 && birthRipple <= 0.004) {
    discard;
  }

  let body = smoothstep(1.02, 0.56, bodyDist);
  let softEdge = smoothstep(1.08, 0.82, bodyDist) * smoothstep(0.52, 0.88, bodyDist);
  let inner = smoothstep(0.72, 0.10, bodyDist);
  // Wide soft bioluminescent aura scaled by sense_range gene
  let aura = pow(max(0.0, 1.0 - bodyDist / 1.25), 2.5) * (0.28 + senseGene * 0.42);

  // Offset glowing nucleus + glossy specular highlight + dorsal bioluminescent spine
  let nucleusPos = vec2<f32>(0.26, 0.0) + vec2<f32>(cos(seed * 6.28318), sin(seed * 6.28318)) * 0.06;
  let nucleus = smoothstep(0.32, 0.0, length((shaped - nucleusPos) * vec2<f32>(1.15, 1.45)));
  let specPos = vec2<f32>(0.36, -0.18);
  let specular = smoothstep(0.26, 0.0, length(shaped - specPos));
  let spine = (1.0 - smoothstep(0.0, 0.24, abs(shaped.y))) * smoothstep(-0.75, 0.58, shaped.x) * body;

  // Vitality drives HDR luminance: healthy organisms glow past bloom threshold; starving dim to embers
  let isActiveCombat = step(0.5, in.state) * (1.0 - step(2.5, in.state) * step(in.state, 3.5));
  let vitality = (0.36 + in.energy * 1.18) * (1.0 + isActiveCombat * 0.18);

  let baseColor = resolveAgentColor(
    in.hue,
    in.energy,
    in.state,
    aggression,
    isPredator,
    uniforms.params.y,
  );
  let vivid = pow(max(baseColor, vec3<f32>(0.001)), vec3<f32>(0.84)) * vitality;
  let cytoplasm = vivid * (body * 0.82 + inner * 0.52 + aura * 0.44);
  let membrane = mix(vivid, vec3<f32>(0.90, 0.98, 1.00), 0.45) * softEdge * 0.62;
  let nucleusTint = select(vec3<f32>(0.85, 0.98, 1.00), vec3<f32>(1.25, 0.86, 0.46), isPredator >= 0.5);
  let nucleusRgb = mix(vivid, nucleusTint, 0.58) * nucleus * select(0.55, 0.92, isPredator >= 0.5);
  let spineRgb = select(
    vec3<f32>(0.10, 0.22, 0.28),
    vec3<f32>(0.42, 0.18, 0.08),
    isPredator >= 0.5
  ) * spine * vitality;
  let specRgb = vec3<f32>(1.05, 0.98, 0.88) * specular * 0.34;
  let rippleRgb = vec3<f32>(0.88, 1.12, 1.22) * birthRipple;

  let rgb = cytoplasm + membrane + nucleusRgb + spineRgb + specRgb + rippleRgb;
  let bodyAlpha = (body * 0.86 + aura * 0.34) *
    (0.92 - stealth * 0.18) *
    (0.45 + in.energy * 0.55) *
    (1.0 - death * 0.82) *
    (0.55 + spawn * 0.45);
  let alpha = min(max(bodyAlpha, birthRipple * 0.85), 0.96);

  return vec4<f32>(rgb, alpha);
}
