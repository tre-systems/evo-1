struct Uniforms {
  worldSize: vec2<f32>,
  canvasSize: vec2<f32>,
  camera: vec4<f32>, // x = scale, y = centerWorldX, z = centerWorldY, w = time
  params: vec4<f32>, // x = kind (0=resource, 1=agent, 2=field), y = colorMode, z = 0, w = 0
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
    return vec3<f32>(0.45, 0.78, 0.94); // Seeking
  }
  if (state < 1.5) {
    return vec3<f32>(1.00, 0.28, 0.20); // Hunting
  }
  if (state < 2.5) {
    return vec3<f32>(0.40, 0.96, 0.55); // Feeding
  }
  if (state < 3.5) {
    return vec3<f32>(1.00, 0.80, 0.30); // Reproducing
  }
  if (state < 4.5) {
    return vec3<f32>(1.00, 0.44, 0.14); // Fighting
  }
  return vec3<f32>(0.38, 0.80, 1.00);   // Fleeing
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

  if (kind > 1.5) {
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

  let isAgent = kind > 0.5;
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
  let lengthScale = select(
    1.0,
    1.18 + aggression * 0.42 + speedGene * 0.25 + min(speed * 0.025, 0.35),
    isAgent
  );
  let widthScale = select(
    1.0,
    0.78 + energy * 0.24 - stealth * 0.16 - isPredator * 0.10,
    isAgent
  );
  let time = uniforms.camera.w;
  let resourceBreath = 1.0 + 0.07 * sin(time * 1.8 + center.x * 0.017 + center.y * 0.011);
  let agentBreath = 1.0 + 0.04 * sin(time * 2.4 + hue * 0.03);
  let breath = select(resourceBreath, agentBreath, isAgent);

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

  // Selection-field grid & world boundary frame
  if (uniforms.params.x > 1.5) {
    let uv = in.local;
    let centerDist = length(uv - vec2<f32>(0.5));
    let bg = mix(vec3<f32>(0.028, 0.056, 0.105), vec3<f32>(0.012, 0.022, 0.046), smoothstep(0.05, 0.78, centerDist));

    let grid = abs(fract(in.worldPos / 50.0 - 0.5) - 0.5) / gridDeriv;
    let gridLine = 1.0 - min(min(grid.x, grid.y), 1.0);

    let edgeDist = min(min(in.worldPos.x, uniforms.worldSize.x - in.worldPos.x), min(in.worldPos.y, uniforms.worldSize.y - in.worldPos.y));
    let borderLine = 1.0 - smoothstep(0.0, 2.4 / max(uniforms.camera.x, 0.25), edgeDist);

    let color = bg + vec3<f32>(0.09, 0.30, 0.38) * (gridLine * 0.14) + vec3<f32>(0.24, 0.72, 0.82) * (borderLine * 0.36);
    return vec4<f32>(color, 1.0);
  }

  let dist = length(in.local);
  if (dist > 1.0) {
    discard;
  }

  let edge = 1.0 - smoothstep(0.76, 1.0, dist);
  let membrane = smoothstep(0.98, 0.70, dist) * smoothstep(0.40, 0.94, dist);
  let core = 1.0 - smoothstep(0.0, 0.34, dist);
  let organic = 0.5 + 0.5 * sin(in.local.x * 12.0 + in.local.y * 9.0 + time * 1.8);

  if (in.kind < 0.5) {
    let spawn = in.traits.x;
    let depletion = in.traits.y;
    let base = hslToRgb(in.hue, 0.56, 0.46 + in.energy * 0.12);
    let glow = hslToRgb(132.0, 0.52, 0.72);
    let color = mix(base, glow, 0.25 + organic * 0.08);
    let softHalo = pow(max(0.0, 1.0 - dist), 1.8) * 0.34;
    let nutrientCore = (1.0 - smoothstep(0.0, 0.45, dist)) * 0.32;
    let alpha = (softHalo + nutrientCore) * (1.0 - depletion * 0.76) * (0.55 + spawn * 0.45);
    return vec4<f32>(color, min(alpha, 0.58));
  }

  let spawn = in.traits.x;
  let death = in.traits.y;
  let aggression = in.traits.z;
  let stealth = in.traits.w;
  let isPredator = in.genetics.x;
  let senseGene = in.genetics.z;
  let colorMode = uniforms.params.y;

  let geneColor = hslToRgb(in.hue, 0.74, 0.46 + in.energy * 0.18);
  let behaviorColor = stateTint(in.state);
  let roleColor = select(
    hslToRgb(188.0, 0.80, 0.52 + in.energy * 0.16),
    hslToRgb(14.0, 0.88, 0.52 + in.energy * 0.14),
    isPredator >= 0.5
  );
  let energyColor = hslToRgb(225.0 - in.energy * 170.0, 0.84, 0.46 + in.energy * 0.18);

  var color = mix(geneColor, behaviorColor, 0.32 + aggression * 0.18);
  if (colorMode > 2.5) {
    color = behaviorColor;
  } else if (colorMode > 1.5) {
    color = energyColor;
  } else if (colorMode > 0.5) {
    color = roleColor;
  }

  let shellHue = select(in.hue + 18.0, 14.0, isPredator >= 0.5);
  let shell = hslToRgb(shellHue, 0.58, 0.78);
  color = mix(color, shell, membrane * 0.32);
  color += core * vec3<f32>(0.24, 0.22, 0.17);
  color += organic * 0.035;

  let aura = pow(max(0.0, 1.0 - dist), 2.1) * (0.10 + senseGene * 0.14);
  let stateGlow = select(0.12, 0.34, in.state > 0.5);
  let alpha = (edge * 0.44 + membrane * 0.30 + core * 0.28 + aura + stateGlow * (1.0 - dist)) *
    (0.86 - stealth * 0.20) *
    (0.45 + in.energy * 0.55) *
    (1.0 - death * 0.78) *
    (0.55 + spawn * 0.45);

  return vec4<f32>(color, min(alpha, 0.94));
}
