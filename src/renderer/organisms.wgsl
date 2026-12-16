struct Uniforms {
  worldSize: vec2<f32>,
  canvasSize: vec2<f32>,
  camera: vec4<f32>, // x = scale, y = centerWorldX, z = centerWorldY, w = time
  params: vec4<f32>, // x = kind (0=resource, 1=agent, 2=field, 3=wake, 4=selection, 5=pulse), y = colorMode, z = trailGain, w = 0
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
  @location(7) worldPos: vec2<f32>,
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
    return vec3<f32>(0.42, 0.78, 0.96); // Seeking
  }
  if (state < 1.5) {
    return vec3<f32>(1.00, 0.30, 0.22); // Hunting
  }
  if (state < 2.5) {
    return vec3<f32>(0.36, 0.96, 0.56); // Feeding
  }
  if (state < 3.5) {
    return vec3<f32>(1.00, 0.82, 0.32); // Reproducing
  }
  if (state < 4.5) {
    return vec3<f32>(1.00, 0.46, 0.16); // Fighting
  }
  return vec3<f32>(0.36, 0.84, 1.00);   // Fleeing
}

fn resolveAgentColor(
  hue: f32,
  energy: f32,
  state: f32,
  aggression: f32,
  isPredator: f32,
  colorMode: f32,
) -> vec3<f32> {
  let geneColor = hslToRgb(hue, 0.78, 0.48 + energy * 0.18);
  let behaviorColor = stateTint(state);
  let roleColor = select(
    hslToRgb(188.0, 0.84, 0.54 + energy * 0.16),
    hslToRgb(14.0, 0.90, 0.54 + energy * 0.14),
    isPredator >= 0.5
  );
  let energyColor = hslToRgb(225.0 - energy * 170.0, 0.86, 0.48 + energy * 0.18);

  var color = mix(geneColor, behaviorColor, 0.30 + aggression * 0.18);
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
  @location(0) center: vec2<f32>,
  @location(1) velocity: vec2<f32>,
  @location(2) size: f32,
  @location(3) hue: f32,
  @location(4) energy: f32,
  @location(5) state: f32,
  @location(6) traits: vec4<f32>,
  @location(7) genetics: vec4<f32>,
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

  // Selection-field backdrop
  if (kind > 1.5 && kind < 2.5) {
    let uv = local * 0.5 + 0.5;
    let worldPos = uv * uniforms.worldSize;
    var out: VertexOut;
    out.position = worldToClip(worldPos);
    out.local = uv;
    out.hue = 0.0;
    out.energy = 1.0;
    out.state = 0.0;
    out.traits = vec4<f32>(0.0);
    out.genetics = vec4<f32>(0.0);
    out.kind = kind;
    out.worldPos = worldPos;
    return out;
  }

  // Inspected organism selection ring & world-space event pulses
  if (kind > 3.5) {
    let position = center + local * size;
    var out: VertexOut;
    out.position = worldToClip(position);
    out.local = local;
    out.hue = hue;
    out.energy = energy;
    out.state = state;
    out.traits = traits;
    out.genetics = genetics;
    out.kind = kind;
    out.worldPos = position;
    return out;
  }

  let isWake = kind > 2.5;
  let isAgent = kind > 0.5 && !isWake;
  let speed = length(velocity);
  var direction = vec2<f32>(1.0, 0.0);
  if (speed > 0.0001) {
    direction = normalize(velocity);
  }
  let tangent = vec2<f32>(-direction.y, direction.x);

  let aggression = traits.z;
  let stealth = traits.w;
  let isPredator = genetics.x;
  let speedGene = genetics.y;
  let time = uniforms.camera.w;

  if (isWake) {
    let wakeLength = size * (1.2 + min(speed * 0.14, 1.4));
    let wakeWidth = size * (0.48 + energy * 0.16);
    let wakeCenter = center - direction * (size * 0.42);
    let worldOffset = direction * local.x * wakeLength + tangent * local.y * wakeWidth;
    let position = wakeCenter + worldOffset;
    var out: VertexOut;
    out.position = worldToClip(position);
    out.local = local;
    out.hue = hue;
    out.energy = energy;
    out.state = state;
    out.traits = vec4<f32>(traits.x, traits.y, aggression, min(speed * 0.36, 1.0));
    out.genetics = genetics;
    out.kind = kind;
    out.worldPos = position;
    return out;
  }

  let lengthScale = select(
    1.18,
    1.32 + aggression * 0.46 + speedGene * 0.24 + min(speed * 0.028, 0.38) + isPredator * 0.18,
    isAgent
  );
  let widthScale = select(
    1.18,
    0.84 + energy * 0.24 - stealth * 0.14 - isPredator * 0.12,
    isAgent
  );
  let resourceBreath = 1.0 + 0.09 * sin(time * 2.0 + center.x * 0.017 + center.y * 0.011);
  let agentBreath = 1.0 + 0.045 * sin(time * 2.8 + hue * 0.03);
  let spawnRippleExpand = select(1.0, 1.0 + (1.0 - traits.x) * 0.45, isAgent && traits.x < 0.98);
  let breath = select(resourceBreath, agentBreath * spawnRippleExpand, isAgent);

  let worldOffset =
    direction * local.x * size * lengthScale * breath +
    tangent * local.y * size * widthScale * breath;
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
  out.worldPos = position;
  return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
  let time = uniforms.camera.w;
  let gridDeriv = max(fwidth(in.worldPos / 50.0), vec2<f32>(0.001));

  // Selection-field abyss backdrop, ultra-subtle precision grid & edge luminescence
  if (uniforms.params.x > 1.5 && uniforms.params.x < 2.5) {
    let uv = in.local;
    let centerDist = length(uv - vec2<f32>(0.5));
    let bg = mix(
      vec3<f32>(0.022, 0.044, 0.088),
      vec3<f32>(0.009, 0.015, 0.032),
      smoothstep(0.06, 0.80, centerDist)
    );

    let grid = abs(fract(in.worldPos / 50.0 - 0.5) - 0.5) / gridDeriv;
    let gridLine = 1.0 - min(min(grid.x, grid.y), 1.0);

    let edgeDist = min(
      min(in.worldPos.x, uniforms.worldSize.x - in.worldPos.x),
      min(in.worldPos.y, uniforms.worldSize.y - in.worldPos.y)
    );
    let borderLine = 1.0 - smoothstep(0.0, 2.2 / max(uniforms.camera.x, 0.25), edgeDist);

    let color = bg
      + vec3<f32>(0.07, 0.24, 0.34) * (gridLine * 0.085)
      + vec3<f32>(0.24, 0.72, 0.84) * (borderLine * 0.30);
    return vec4<f32>(color, 1.0);
  }

  // World-space ecological event pulses (0=birth, 1=predation strike, 2=nutrient bloom)
  if (in.kind > 4.5) {
    let dist = length(in.local);
    if (dist > 1.0) {
      discard;
    }
    let progress = in.energy;
    let fade = in.traits.x;
    let ringCenter = mix(0.28, 0.88, progress);
    let ring = smoothstep(0.18, 0.0, abs(dist - ringCenter));
    let flash = (1.0 - smoothstep(0.0, 0.48, dist)) * pow(max(0.0, 1.0 - progress), 2.2);

    var pulseColor = mix(hslToRgb(in.hue, 0.80, 0.72), vec3<f32>(1.00, 0.86, 0.48), 0.42);
    if (in.state > 1.5) {
      pulseColor = vec3<f32>(0.42, 0.96, 0.62); // nutrient bloom
    } else if (in.state > 0.5) {
      pulseColor = mix(vec3<f32>(1.00, 0.34, 0.20), vec3<f32>(1.00, 0.76, 0.34), flash); // predation strike
    }

    let alpha = (ring * 0.56 + flash * 0.48) * fade * fade;
    return vec4<f32>(pulseColor, min(alpha, 0.84));
  }

  // Inspected organism selection ring
  if (in.kind > 3.5) {
    let dist = length(in.local);
    if (dist > 1.0) {
      discard;
    }
    let pulse = 0.5 + 0.5 * sin(time * 4.2);
    let outerRing = smoothstep(0.96, 0.84, dist) * smoothstep(0.72, 0.84, dist);
    let innerRing = smoothstep(0.62, 0.54, dist) * smoothstep(0.46, 0.54, dist);
    let angle = atan2(in.local.y, in.local.x);
    let ticks = smoothstep(0.55, 0.85, sin(angle * 4.0 + time * 1.4));
    let ringCol = mix(vec3<f32>(0.34, 0.88, 0.96), vec3<f32>(1.00, 0.84, 0.42), ticks * 0.45);
    let alpha = outerRing * (0.68 + 0.22 * pulse) + innerRing * 0.30;
    return vec4<f32>(ringCol, min(alpha, 0.92));
  }

  // Bioluminescent trail wake splat (drawn into offscreen accumulation texture)
  if (in.kind > 2.5) {
    let dist = length(in.local);
    if (dist > 1.0) {
      discard;
    }
    let death = in.traits.y;
    let aggression = in.traits.z;
    let speedFactor = in.traits.w;
    let isPredator = in.genetics.x;
    let color = resolveAgentColor(
      in.hue,
      in.energy,
      in.state,
      aggression,
      isPredator,
      uniforms.params.y,
    );
    let tailBias = smoothstep(-1.0, 0.45, in.local.x);
    let glow = pow(max(0.0, 1.0 - dist), 2.1) * (0.50 + 0.50 * tailBias);
    let boost = select(0.30, 0.50, in.state > 0.5);
    let strength = glow * boost * (0.45 + speedFactor * 0.85) * (0.45 + in.energy * 0.55) * (1.0 - death * 0.85) * uniforms.params.z;
    return vec4<f32>(color * strength, 1.0);
  }

  // Breathing nutrient spores
  if (in.kind < 0.5) {
    let dist = length(in.local);
    if (dist > 1.0) {
      discard;
    }
    let spawn = in.traits.x;
    let depletion = in.traits.y;
    let organic = 0.5 + 0.5 * sin(in.local.x * 10.0 + in.local.y * 8.0 + time * 2.1);
    let base = hslToRgb(in.hue, 0.64, 0.48 + in.energy * 0.14);
    let glow = hslToRgb(142.0, 0.72, 0.78);
    let color = mix(base, glow, 0.30 + organic * 0.12);
    let outerHalo = pow(max(0.0, 1.0 - dist), 2.1) * 0.34;
    let innerCore = (1.0 - smoothstep(0.0, 0.38, dist)) * 0.46;
    let alpha = (outerHalo + innerCore) * (1.0 - depletion * 0.78) * (0.55 + spawn * 0.45);
    return vec4<f32>(color, min(alpha, 0.66));
  }

  // Rich tapered organic silhouette for living agents
  let spawn = in.traits.x;
  let death = in.traits.y;
  let aggression = in.traits.z;
  let stealth = in.traits.w;
  let isPredator = in.genetics.x;
  let senseGene = in.genetics.z;

  // Taper rear tail slightly & sharpen front tip on predators
  let rearTaper = mix(0.62, 1.04, smoothstep(-1.0, 0.25, in.local.x));
  let frontTaper = mix(1.0, select(0.84, 0.62, isPredator >= 0.5), smoothstep(0.25, 1.0, in.local.x));
  let shapedLocal = vec2<f32>(in.local.x, in.local.y / max(rearTaper * frontTaper, 0.35));
  let bodyDist = length(shapedLocal);
  let rawDist = length(in.local);

  // Expanding birth ripple while spawn_fade < 0.98
  var birthRipple = 0.0;
  if (spawn < 0.98 && rawDist <= 1.0) {
    let ringPos = 0.38 + spawn * 0.58;
    birthRipple = smoothstep(0.11, 0.0, abs(rawDist - ringPos)) * (1.0 - spawn) * 0.85;
  }

  if (bodyDist > 1.0 && birthRipple <= 0.005) {
    discard;
  }

  let edge = 1.0 - smoothstep(0.70, 1.0, bodyDist);
  let membrane = smoothstep(0.98, 0.68, bodyDist) * smoothstep(0.36, 0.92, bodyDist);
  let nucleusDist = length((shapedLocal - vec2<f32>(0.24, 0.0)) * vec2<f32>(1.35, 1.75));
  let nucleus = 1.0 - smoothstep(0.0, 0.55, nucleusDist);
  let spine = (1.0 - smoothstep(0.0, 0.24, abs(shapedLocal.y))) * smoothstep(-0.6, 0.65, shapedLocal.x) * edge;
  let organic = 0.5 + 0.5 * sin(in.local.x * 11.0 + in.local.y * 8.0 + time * 2.2);

  var color = resolveAgentColor(
    in.hue,
    in.energy,
    in.state,
    aggression,
    isPredator,
    uniforms.params.y,
  );

  let shellHue = select(in.hue + 22.0, 18.0, isPredator >= 0.5);
  let shell = hslToRgb(shellHue, 0.68, 0.82);
  color = mix(color, shell, membrane * 0.38);
  color += nucleus * vec3<f32>(0.34, 0.32, 0.28);
  color += spine * select(vec3<f32>(0.08, 0.14, 0.18), vec3<f32>(0.26, 0.14, 0.06), isPredator >= 0.5);
  color += organic * 0.03;
  color = mix(color, vec3<f32>(0.82, 0.98, 1.00), birthRipple * 0.65);

  let aura = pow(max(0.0, 1.0 - rawDist), 2.2) * (0.10 + senseGene * 0.14);
  let stateGlow = select(0.10, 0.30, in.state > 0.5);
  let bodyAlpha = select(
    0.0,
    (edge * 0.50 + membrane * 0.34 + nucleus * 0.32 + aura + stateGlow * (1.0 - bodyDist)) *
      (0.88 - stealth * 0.18) *
      (0.48 + in.energy * 0.52) *
      (1.0 - death * 0.78) *
      (0.55 + spawn * 0.45),
    bodyDist <= 1.0
  );

  let alpha = min(bodyAlpha + birthRipple, 0.96);
  return vec4<f32>(color, alpha);
}
