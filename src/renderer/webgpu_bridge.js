const FLOATS_PER_INSTANCE = 16;
const BYTES_PER_INSTANCE = FLOATS_PER_INSTANCE * 4;
const HDR_FORMAT = "rgba16float";

// Full-screen HDR post-processing: trail decay, bright-pass downsample,
// 9-tap separable Gaussian bloom, deep-abyss ambient depth, and filmic tonemap.
const POST_WGSL = /* wgsl */ `
struct PostUniforms {
  bloomStrength: f32,
  trailPersistence: f32,
  exposure: f32,
  showBorder: f32,
  worldSize: vec2<f32>,
  canvasSize: vec2<f32>,
  camera: vec4<f32>, // x = scale, y = centerWorldX, z = centerWorldY, w = time
};

struct PostOut {
  @builtin(position) pos: vec4<f32>,
  @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) idx: u32) -> PostOut {
  var positions = array<vec2<f32>, 3>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>( 3.0, -1.0),
    vec2<f32>(-1.0,  3.0),
  );
  let p = positions[idx];
  var out: PostOut;
  out.pos = vec4<f32>(p, 0.0, 1.0);
  out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
  return out;
}

@group(0) @binding(0) var<uniform> fadeParams: PostUniforms;

@fragment
fn fs_fade() -> @location(0) vec4<f32> {
  return vec4<f32>(0.0, 0.0, 0.0, 1.0 - fadeParams.trailPersistence);
}
`;

const BLUR_WGSL = /* wgsl */ `
@group(0) @binding(0) var srcTex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

struct PostOut {
  @builtin(position) pos: vec4<f32>,
  @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) idx: u32) -> PostOut {
  var positions = array<vec2<f32>, 3>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>( 3.0, -1.0),
    vec2<f32>(-1.0,  3.0),
  );
  let p = positions[idx];
  var out: PostOut;
  out.pos = vec4<f32>(p, 0.0, 1.0);
  out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
  return out;
}

@fragment
fn fs_bright(in: PostOut) -> @location(0) vec4<f32> {
  let texel = 1.0 / vec2<f32>(textureDimensions(srcTex));
  var c = textureSample(srcTex, samp, in.uv + texel * vec2<f32>(-0.5, -0.5)).rgb;
  c += textureSample(srcTex, samp, in.uv + texel * vec2<f32>( 0.5, -0.5)).rgb;
  c += textureSample(srcTex, samp, in.uv + texel * vec2<f32>(-0.5,  0.5)).rgb;
  c += textureSample(srcTex, samp, in.uv + texel * vec2<f32>( 0.5,  0.5)).rgb;
  c *= 0.25;
  let bright = max(c - vec3<f32>(0.36), vec3<f32>(0.0));
  return vec4<f32>(bright, 1.0);
}

fn gaussian(uv: vec2<f32>, dir: vec2<f32>) -> vec3<f32> {
  let texel = 1.0 / vec2<f32>(textureDimensions(srcTex));
  var weights = array<f32, 5>(0.227027, 0.1945946, 0.1216216, 0.054054, 0.016216);
  var result = textureSample(srcTex, samp, uv).rgb * weights[0];
  for (var i = 1; i < 5; i = i + 1) {
    let offset = dir * texel * f32(i) * 1.25;
    result += textureSample(srcTex, samp, uv + offset).rgb * weights[i];
    result += textureSample(srcTex, samp, uv - offset).rgb * weights[i];
  }
  return result;
}

@fragment
fn fs_blur_h(in: PostOut) -> @location(0) vec4<f32> {
  return vec4<f32>(gaussian(in.uv, vec2<f32>(1.0, 0.0)), 1.0);
}

@fragment
fn fs_blur_v(in: PostOut) -> @location(0) vec4<f32> {
  return vec4<f32>(gaussian(in.uv, vec2<f32>(0.0, 1.0)), 1.0);
}
`;

const COMPOSITE_WGSL = /* wgsl */ `
struct PostUniforms {
  bloomStrength: f32,
  trailPersistence: f32,
  exposure: f32,
  showBorder: f32,
  worldSize: vec2<f32>,
  canvasSize: vec2<f32>,
  camera: vec4<f32>,
};

@group(0) @binding(0) var sceneTex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(1) @binding(0) var bloomTex: texture_2d<f32>;
@group(2) @binding(0) var<uniform> post: PostUniforms;

struct PostOut {
  @builtin(position) pos: vec4<f32>,
  @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) idx: u32) -> PostOut {
  var positions = array<vec2<f32>, 3>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>( 3.0, -1.0),
    vec2<f32>(-1.0,  3.0),
  );
  let p = positions[idx];
  var out: PostOut;
  out.pos = vec4<f32>(p, 0.0, 1.0);
  out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
  return out;
}

@fragment
fn fs_composite(in: PostOut) -> @location(0) vec4<f32> {
  let scene = textureSample(sceneTex, samp, in.uv).rgb;
  let bloom = textureSample(bloomTex, samp, in.uv).rgb;

  // Atmospheric deep-ocean abyssal depth gradient (rich blue-teal glow in center -> deep midnight corners)
  let dist = length(in.uv - vec2<f32>(0.5)) / 0.70710678;
  let deepCore = vec3<f32>(0.028, 0.068, 0.135);
  let deepEdge = vec3<f32>(0.008, 0.014, 0.032);
  let ambient = mix(deepCore, deepEdge, clamp(dist * dist, 0.0, 1.0));

  // Subtle world boundary sheen when viewing the full bounded field
  let canvasPos = in.uv * post.canvasSize;
  let worldPos = post.camera.yz + (canvasPos - post.canvasSize * 0.5) / max(post.camera.x, 0.01);
  let inBounds =
    step(0.0, worldPos.x) * step(worldPos.x, post.worldSize.x) *
    step(0.0, worldPos.y) * step(worldPos.y, post.worldSize.y);
  let edgeDist = min(
    min(worldPos.x, post.worldSize.x - worldPos.x),
    min(worldPos.y, post.worldSize.y - worldPos.y),
  );
  let borderWidth = 2.0 / max(post.camera.x, 0.25);
  let borderGlow = (1.0 - smoothstep(0.0, borderWidth, abs(edgeDist))) * inBounds * post.showBorder;

  let hdr = scene + bloom * post.bloomStrength + ambient + vec3<f32>(0.18, 0.58, 0.72) * (borderGlow * 0.28);
  var mapped = vec3<f32>(1.0) - exp(-hdr * post.exposure);

  // Subtle photographic vignette keeps attention anchored in the living field
  let vignette = smoothstep(1.38, 0.36, dist);
  mapped *= mix(0.76, 1.0, vignette);

  return vec4<f32>(mapped, 1.0);
}
`;

function createUniform(device, pipeline, size = 48) {
  const buffer = device.createBuffer({
    size,
    usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
  });
  const bindGroup = device.createBindGroup({
    layout: pipeline.getBindGroupLayout(0),
    entries: [{ binding: 0, resource: { buffer } }],
  });
  return { buffer, bindGroup };
}

function ensureInstanceBuffer(renderer, slot, count) {
  const required = Math.max(BYTES_PER_INSTANCE, count * BYTES_PER_INSTANCE);
  const existing = renderer[slot];
  if (existing && existing.size >= required) {
    return existing.buffer;
  }
  const size = 2 ** Math.ceil(Math.log2(required));
  const buffer = renderer.device.createBuffer({
    size,
    usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST,
  });
  renderer[slot] = { buffer, size };
  return buffer;
}

function ensureRenderTargets(renderer, width, height) {
  if (renderer.rtWidth === width && renderer.rtHeight === height && renderer.hdrTex) {
    return false;
  }
  if (renderer.hdrTex) {
    renderer.hdrTex.destroy();
    renderer.bloomTexA.destroy();
    renderer.bloomTexB.destroy();
  }

  const bw = Math.max(1, Math.floor(width / 4));
  const bh = Math.max(1, Math.floor(height / 4));
  const makeTex = (label, w, h) =>
    renderer.device.createTexture({
      label,
      size: [w, h],
      format: HDR_FORMAT,
      usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING,
    });

  const hdrTex = makeTex("evo-1 hdr scene", width, height);
  const bloomTexA = makeTex("evo-1 bloom A", bw, bh);
  const bloomTexB = makeTex("evo-1 bloom B", bw, bh);
  const hdrView = hdrTex.createView();
  const bloomViewA = bloomTexA.createView();
  const bloomViewB = bloomTexB.createView();

  const makeSampleGroup = (pipeline, view) =>
    renderer.device.createBindGroup({
      layout: pipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: view },
        { binding: 1, resource: renderer.linearSampler },
      ],
    });

  renderer.hdrTex = hdrTex;
  renderer.hdrView = hdrView;
  renderer.bloomTexA = bloomTexA;
  renderer.bloomTexB = bloomTexB;
  renderer.bloomViewA = bloomViewA;
  renderer.bloomViewB = bloomViewB;

  renderer.brightGroup = makeSampleGroup(renderer.brightPipeline, hdrView);
  renderer.blurHGroup = makeSampleGroup(renderer.blurHPipeline, bloomViewA);
  renderer.blurVGroup = makeSampleGroup(renderer.blurVPipeline, bloomViewB);
  renderer.compSceneGroup = makeSampleGroup(renderer.compositePipeline, hdrView);
  renderer.compBloomGroup = renderer.device.createBindGroup({
    layout: renderer.compositePipeline.getBindGroupLayout(1),
    entries: [{ binding: 0, resource: bloomViewA }],
  });

  renderer.rtWidth = width;
  renderer.rtHeight = height;
  return true;
}

async function compileModule(device, label, code) {
  const mod = device.createShaderModule({ label, code });
  if (typeof mod.getCompilationInfo === "function") {
    const info = await mod.getCompilationInfo();
    const errs = info.messages.filter((m) => m.type === "error");
    if (errs.length > 0) {
      throw new Error(`${label}: ${errs.map((m) => m.message).join("; ")}`);
    }
  }
  return mod;
}

export async function createWebGpuRenderer(canvasId, shaderSource) {
  if (!globalThis.navigator?.gpu) {
    throw new Error("WebGPU API unavailable in this browser");
  }

  const canvas = document.getElementById(canvasId);
  if (!(canvas instanceof HTMLCanvasElement)) {
    throw new Error(`Canvas '${canvasId}' was not found`);
  }

  const adapter = await navigator.gpu.requestAdapter({ powerPreference: "high-performance" });
  if (!adapter) {
    throw new Error("No WebGPU graphics adapter available");
  }

  const device = await adapter.requestDevice();
  device.addEventListener("uncapturederror", (event) => {
    console.error("WebGPU uncaptured error:", event.error?.message ?? event.error);
  });
  const format = navigator.gpu.getPreferredCanvasFormat();

  device.pushErrorScope("validation");
  const orgMod = await compileModule(device, "evo-1 organisms", shaderSource);
  const postMod = await compileModule(device, "evo-1 post fade", POST_WGSL);
  const blurMod = await compileModule(device, "evo-1 bloom blur", BLUR_WGSL);
  const compMod = await compileModule(device, "evo-1 composite", COMPOSITE_WGSL);

  const instanceLayout = {
    arrayStride: BYTES_PER_INSTANCE,
    stepMode: "instance",
    attributes: [
      { shaderLocation: 0, offset: 0, format: "float32x2" },
      { shaderLocation: 1, offset: 8, format: "float32x2" },
      { shaderLocation: 2, offset: 16, format: "float32" },
      { shaderLocation: 3, offset: 20, format: "float32" },
      { shaderLocation: 4, offset: 24, format: "float32" },
      { shaderLocation: 5, offset: 28, format: "float32" },
      { shaderLocation: 6, offset: 32, format: "float32x4" },
      { shaderLocation: 7, offset: 48, format: "float32x4" },
    ],
  };

  // Alpha-blended HDR scene pipeline (living food gardens & undulating organisms)
  const scenePipeline = device.createRenderPipeline({
    label: "evo-1 hdr organisms",
    layout: "auto",
    vertex: { module: orgMod, entryPoint: "vs_main", buffers: [instanceLayout] },
    fragment: {
      module: orgMod,
      entryPoint: "fs_main",
      targets: [{
        format: HDR_FORMAT,
        blend: {
          color: { srcFactor: "src-alpha", dstFactor: "one-minus-src-alpha", operation: "add" },
          alpha: { srcFactor: "one", dstFactor: "one-minus-src-alpha", operation: "add" },
        },
      }],
    },
    primitive: { topology: "triangle-list" },
  });

  // Additive HDR event spark pipeline (predation strikes, birth blooms, nutrient drops)
  const pulsePipeline = device.createRenderPipeline({
    label: "evo-1 hdr pulses",
    layout: "auto",
    vertex: { module: orgMod, entryPoint: "vs_main", buffers: [instanceLayout] },
    fragment: {
      module: orgMod,
      entryPoint: "fs_main",
      targets: [{
        format: HDR_FORMAT,
        blend: {
          color: { srcFactor: "one", dstFactor: "one", operation: "add" },
          alpha: { srcFactor: "one", dstFactor: "one", operation: "add" },
        },
      }],
    },
    primitive: { topology: "triangle-list" },
  });

  // Crisp swapchain overlay pipeline (inspected organism targeting ring)
  const selectionPipeline = device.createRenderPipeline({
    label: "evo-1 selection overlay",
    layout: "auto",
    vertex: { module: orgMod, entryPoint: "vs_main", buffers: [instanceLayout] },
    fragment: {
      module: orgMod,
      entryPoint: "fs_main",
      targets: [{
        format,
        blend: {
          color: { srcFactor: "src-alpha", dstFactor: "one-minus-src-alpha", operation: "add" },
          alpha: { srcFactor: "one", dstFactor: "one-minus-src-alpha", operation: "add" },
        },
      }],
    },
    primitive: { topology: "triangle-list" },
  });

  // HDR trail fade pass (blends black with alpha = 1 - trailPersistence)
  const fadePipeline = device.createRenderPipeline({
    label: "evo-1 hdr fade",
    layout: "auto",
    vertex: { module: postMod, entryPoint: "vs_full" },
    fragment: {
      module: postMod,
      entryPoint: "fs_fade",
      targets: [{
        format: HDR_FORMAT,
        blend: {
          color: { srcFactor: "src-alpha", dstFactor: "one-minus-src-alpha", operation: "add" },
          alpha: { srcFactor: "one", dstFactor: "one-minus-src-alpha", operation: "add" },
        },
      }],
    },
    primitive: { topology: "triangle-list" },
  });

  const brightPipeline = device.createRenderPipeline({
    label: "evo-1 bright pass",
    layout: "auto",
    vertex: { module: blurMod, entryPoint: "vs_full" },
    fragment: { module: blurMod, entryPoint: "fs_bright", targets: [{ format: HDR_FORMAT }] },
    primitive: { topology: "triangle-list" },
  });

  const blurHPipeline = device.createRenderPipeline({
    label: "evo-1 blur H",
    layout: "auto",
    vertex: { module: blurMod, entryPoint: "vs_full" },
    fragment: { module: blurMod, entryPoint: "fs_blur_h", targets: [{ format: HDR_FORMAT }] },
    primitive: { topology: "triangle-list" },
  });

  const blurVPipeline = device.createRenderPipeline({
    label: "evo-1 blur V",
    layout: "auto",
    vertex: { module: blurMod, entryPoint: "vs_full" },
    fragment: { module: blurMod, entryPoint: "fs_blur_v", targets: [{ format: HDR_FORMAT }] },
    primitive: { topology: "triangle-list" },
  });

  const compositePipeline = device.createRenderPipeline({
    label: "evo-1 tonemap composite",
    layout: "auto",
    vertex: { module: compMod, entryPoint: "vs_full" },
    fragment: { module: compMod, entryPoint: "fs_composite", targets: [{ format }] },
    primitive: { topology: "triangle-list" },
  });

  // Probe swapchain & HDR renderability on a disposable 4x4 canvas so the primary
  // canvas remains unlocked for WebGL/Canvas2D fallback if probe fails.
  const probeCanvas = document.createElement("canvas");
  probeCanvas.width = 4;
  probeCanvas.height = 4;
  probeCanvas.style.cssText = "position:fixed;width:1px;height:1px;opacity:0;pointer-events:none;";
  document.body.appendChild(probeCanvas);
  try {
    const probeContext = probeCanvas.getContext("webgpu");
    if (!probeContext) {
      throw new Error("WebGPU canvas context unavailable");
    }
    probeContext.configure({
      device,
      format,
      alphaMode: "opaque",
      usage: GPUTextureUsage.RENDER_ATTACHMENT,
    });
    const probeHdr = device.createTexture({
      size: [4, 4],
      format: HDR_FORMAT,
      usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING,
    });
    const probeEncoder = device.createCommandEncoder({ label: "evo-1 probe" });
    probeEncoder.beginRenderPass({
      colorAttachments: [{
        view: probeHdr.createView(),
        clearValue: { r: 0, g: 0, b: 0, a: 1 },
        loadOp: "clear",
        storeOp: "store",
      }],
    }).end();
    probeEncoder.beginRenderPass({
      colorAttachments: [{
        view: probeContext.getCurrentTexture().createView(),
        clearValue: { r: 0.008, g: 0.014, b: 0.032, a: 1 },
        loadOp: "clear",
        storeOp: "store",
      }],
    }).end();
    device.queue.submit([probeEncoder.finish()]);
    probeHdr.destroy();
    probeContext.unconfigure();
  } finally {
    probeCanvas.remove();
  }

  const validationError = await device.popErrorScope();
  if (validationError) {
    throw new Error(`WebGPU validation failed: ${validationError.message}`);
  }

  const context = canvas.getContext("webgpu");
  if (!context) {
    throw new Error("WebGPU canvas context unavailable");
  }
  context.configure({
    device,
    format,
    alphaMode: "opaque",
    usage: GPUTextureUsage.RENDER_ATTACHMENT,
  });

  const selectionBuffer = device.createBuffer({
    size: BYTES_PER_INSTANCE,
    usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST,
  });

  const postUniformBuffer = device.createBuffer({
    size: 48,
    usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
  });

  const fadeGroup = device.createBindGroup({
    layout: fadePipeline.getBindGroupLayout(0),
    entries: [{ binding: 0, resource: { buffer: postUniformBuffer } }],
  });

  const compParamsGroup = device.createBindGroup({
    layout: compositePipeline.getBindGroupLayout(2),
    entries: [{ binding: 0, resource: { buffer: postUniformBuffer } }],
  });

  const linearSampler = device.createSampler({
    magFilter: "linear",
    minFilter: "linear",
    addressModeU: "clamp-to-edge",
    addressModeV: "clamp-to-edge",
  });

  const renderer = {
    canvas,
    context,
    device,
    format,
    scenePipeline,
    pulsePipeline,
    selectionPipeline,
    fadePipeline,
    brightPipeline,
    blurHPipeline,
    blurVPipeline,
    compositePipeline,
    selectionBuffer,
    postUniformBuffer,
    fadeGroup,
    compParamsGroup,
    linearSampler,
    hdrTex: null,
    rtWidth: 0,
    rtHeight: 0,
    lastCameraKey: "",
    uniformScratch: new Float32Array(12),
    postScratch: new Float32Array(12),
  };
  renderer.resourceUniform = createUniform(device, scenePipeline);
  renderer.agentUniform = createUniform(device, scenePipeline);
  renderer.pulseUniform = createUniform(device, pulsePipeline);
  renderer.selectionUniform = createUniform(device, selectionPipeline);
  return renderer;
}

export function renderWebGpu(
  renderer,
  agents,
  agentCount,
  resources,
  resourceCount,
  pulses,
  pulseCount,
  uploadInstances,
  selection,
  hasSelection,
  worldWidth,
  worldHeight,
  scale,
  centerWorldX,
  centerWorldY,
  time,
  colorMode,
  trailPersistence,
  bloomStrength,
  interpAlpha,
  clearTrails,
) {
  const { canvas, context, device, uniformScratch, postScratch } = renderer;
  const width = canvas.width;
  const height = canvas.height;
  if (width === 0 || height === 0) return;

  const resized = ensureRenderTargets(renderer, width, height);
  const persistence = Math.min(Math.max(trailPersistence, 0), 0.95);
  const bloom = Math.min(Math.max(bloomStrength, 0), 1.2);
  const cameraKey = `${scale.toFixed(4)}:${centerWorldX.toFixed(2)}:${centerWorldY.toFixed(2)}:${colorMode}`;
  const cameraMoved = renderer.lastCameraKey !== cameraKey;
  renderer.lastCameraKey = cameraKey;

  const shouldClearHdr = resized || clearTrails || cameraMoved || persistence <= 0.01;

  const writeUniform = (slot, kind) => {
    uniformScratch[0] = worldWidth;
    uniformScratch[1] = worldHeight;
    uniformScratch[2] = width;
    uniformScratch[3] = height;
    uniformScratch[4] = scale;
    uniformScratch[5] = centerWorldX;
    uniformScratch[6] = centerWorldY;
    uniformScratch[7] = time;
    uniformScratch[8] = kind;
    uniformScratch[9] = colorMode;
    uniformScratch[10] = 0;
    uniformScratch[11] = interpAlpha;
    device.queue.writeBuffer(slot.buffer, 0, uniformScratch);
  };

  writeUniform(renderer.resourceUniform, 0);
  writeUniform(renderer.agentUniform, 1);
  writeUniform(renderer.pulseUniform, 5);
  if (hasSelection) {
    writeUniform(renderer.selectionUniform, 4);
    device.queue.writeBuffer(renderer.selectionBuffer, 0, selection);
  }

  postScratch[0] = bloom;
  postScratch[1] = persistence;
  postScratch[2] = 1.15;
  postScratch[3] = 1.0;
  postScratch[4] = worldWidth;
  postScratch[5] = worldHeight;
  postScratch[6] = width;
  postScratch[7] = height;
  postScratch[8] = scale;
  postScratch[9] = centerWorldX;
  postScratch[10] = centerWorldY;
  postScratch[11] = time;
  device.queue.writeBuffer(renderer.postUniformBuffer, 0, postScratch);

  const resourceBuffer = ensureInstanceBuffer(renderer, "resourceBuffer", resourceCount);
  const agentBuffer = ensureInstanceBuffer(renderer, "agentBuffer", agentCount);
  const pulseBuffer = ensureInstanceBuffer(renderer, "pulseBuffer", pulseCount);
  if (uploadInstances) {
    if (resourceCount > 0) device.queue.writeBuffer(resourceBuffer, 0, resources);
    if (agentCount > 0) device.queue.writeBuffer(agentBuffer, 0, agents);
    if (pulseCount > 0) device.queue.writeBuffer(pulseBuffer, 0, pulses);
  }

  const encoder = device.createCommandEncoder({ label: "evo-1 hdr frame" });

  // Pass 1: Persistent HDR scene (trail decay + living nutrient gardens + undulating organisms + event sparks)
  const scenePass = encoder.beginRenderPass({
    colorAttachments: [{
      view: renderer.hdrView,
      clearValue: { r: 0, g: 0, b: 0, a: 1 },
      loadOp: shouldClearHdr ? "clear" : "load",
      storeOp: "store",
    }],
  });

  if (!shouldClearHdr) {
    scenePass.setPipeline(renderer.fadePipeline);
    scenePass.setBindGroup(0, renderer.fadeGroup);
    scenePass.draw(3, 1);
  }

  scenePass.setPipeline(renderer.scenePipeline);
  if (resourceCount > 0) {
    scenePass.setBindGroup(0, renderer.resourceUniform.bindGroup);
    scenePass.setVertexBuffer(0, resourceBuffer);
    scenePass.draw(6, resourceCount);
  }
  if (agentCount > 0) {
    scenePass.setBindGroup(0, renderer.agentUniform.bindGroup);
    scenePass.setVertexBuffer(0, agentBuffer);
    scenePass.draw(6, agentCount);
  }
  if (pulseCount > 0) {
    scenePass.setPipeline(renderer.pulsePipeline);
    scenePass.setBindGroup(0, renderer.pulseUniform.bindGroup);
    scenePass.setVertexBuffer(0, pulseBuffer);
    scenePass.draw(6, pulseCount);
  }
  scenePass.end();

  // Pass 2: Half-resolution HDR bright-pass downsample
  const brightPass = encoder.beginRenderPass({
    colorAttachments: [{
      view: renderer.bloomViewA,
      clearValue: { r: 0, g: 0, b: 0, a: 1 },
      loadOp: "clear",
      storeOp: "store",
    }],
  });
  brightPass.setPipeline(renderer.brightPipeline);
  brightPass.setBindGroup(0, renderer.brightGroup);
  brightPass.draw(3, 1);
  brightPass.end();

  // Pass 3: Horizontal 9-tap Gaussian blur (bloomA -> bloomB)
  const blurHPass = encoder.beginRenderPass({
    colorAttachments: [{
      view: renderer.bloomViewB,
      clearValue: { r: 0, g: 0, b: 0, a: 1 },
      loadOp: "clear",
      storeOp: "store",
    }],
  });
  blurHPass.setPipeline(renderer.blurHPipeline);
  blurHPass.setBindGroup(0, renderer.blurHGroup);
  blurHPass.draw(3, 1);
  blurHPass.end();

  // Pass 4: Vertical 9-tap Gaussian blur (bloomB -> bloomA)
  const blurVPass = encoder.beginRenderPass({
    colorAttachments: [{
      view: renderer.bloomViewA,
      clearValue: { r: 0, g: 0, b: 0, a: 1 },
      loadOp: "clear",
      storeOp: "store",
    }],
  });
  blurVPass.setPipeline(renderer.blurVPipeline);
  blurVPass.setBindGroup(0, renderer.blurVGroup);
  blurVPass.draw(3, 1);
  blurVPass.end();

  // Pass 5: Filmic tonemap composite + crisp selection targeting ring on swapchain
  const view = context.getCurrentTexture().createView();
  const compPass = encoder.beginRenderPass({
    colorAttachments: [{
      view,
      clearValue: { r: 0.008, g: 0.014, b: 0.032, a: 1 },
      loadOp: "clear",
      storeOp: "store",
    }],
  });
  compPass.setPipeline(renderer.compositePipeline);
  compPass.setBindGroup(0, renderer.compSceneGroup);
  compPass.setBindGroup(1, renderer.compBloomGroup);
  compPass.setBindGroup(2, renderer.compParamsGroup);
  compPass.draw(3, 1);

  if (hasSelection) {
    compPass.setPipeline(renderer.selectionPipeline);
    compPass.setBindGroup(0, renderer.selectionUniform.bindGroup);
    compPass.setVertexBuffer(0, renderer.selectionBuffer);
    compPass.draw(6, 1);
  }
  compPass.end();

  device.queue.submit([encoder.finish()]);
}
