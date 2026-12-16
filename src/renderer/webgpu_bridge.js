const FLOATS_PER_INSTANCE = 16;
const BYTES_PER_INSTANCE = FLOATS_PER_INSTANCE * 4;
const TRAIL_FORMAT = "rgba8unorm";

const FIELD_INSTANCE = new Float32Array([
  0, 0, 0, 0,
  1, 0, 1, 0,
  1, 0, 0, 0,
  0, 0, 0, 0,
]);

const TRAIL_POST_WGSL = /* wgsl */ `
struct FadeUniforms {
  decay: f32,
  floorBias: f32,
  pad0: f32,
  pad1: f32,
};

@group(0) @binding(0) var trailSampler: sampler;
@group(0) @binding(1) var trailTex: texture_2d<f32>;
@group(0) @binding(2) var<uniform> fade: FadeUniforms;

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
fn fs_fade(in: PostOut) -> @location(0) vec4<f32> {
  let prev = textureSample(trailTex, trailSampler, in.uv).rgb;
  let next = max(prev * fade.decay - vec3<f32>(fade.floorBias), vec3<f32>(0.0));
  return vec4<f32>(next, 1.0);
}

@fragment
fn fs_composite(in: PostOut) -> @location(0) vec4<f32> {
  let glow = textureSample(trailTex, trailSampler, in.uv).rgb;
  return vec4<f32>(glow, 1.0);
}
`;

function createUniform(device, pipeline) {
  const buffer = device.createBuffer({
    size: 48,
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

function ensureTrailTextures(renderer, width, height) {
  if (renderer.trailWidth === width && renderer.trailHeight === height && renderer.trailTextures) {
    return false;
  }
  if (renderer.trailTextures) {
    renderer.trailTextures[0].destroy();
    renderer.trailTextures[1].destroy();
  }
  const makeTex = (label) =>
    renderer.device.createTexture({
      label,
      size: [width, height],
      format: TRAIL_FORMAT,
      usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING,
    });
  const tex0 = makeTex("evo-1 trail A");
  const tex1 = makeTex("evo-1 trail B");
  const view0 = tex0.createView();
  const view1 = tex1.createView();
  const makeFadeGroup = (view) =>
    renderer.device.createBindGroup({
      layout: renderer.fadePipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: renderer.trailSampler },
        { binding: 1, resource: view },
        { binding: 2, resource: { buffer: renderer.fadeUniformBuffer } },
      ],
    });
  const makeCompositeGroup = (view) =>
    renderer.device.createBindGroup({
      layout: renderer.compositePipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: renderer.trailSampler },
        { binding: 1, resource: view },
      ],
    });

  renderer.trailTextures = [tex0, tex1];
  renderer.trailViews = [view0, view1];
  renderer.fadeBindGroups = [makeFadeGroup(view0), makeFadeGroup(view1)];
  renderer.compositeBindGroups = [makeCompositeGroup(view0), makeCompositeGroup(view1)];
  renderer.trailIndex = 0;
  renderer.trailWidth = width;
  renderer.trailHeight = height;
  return true;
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
  const module = device.createShaderModule({ label: "evo-1 organisms", code: shaderSource });
  const postModule = device.createShaderModule({ label: "evo-1 trails", code: TRAIL_POST_WGSL });
  for (const mod of [module, postModule]) {
    if (typeof mod.getCompilationInfo === "function") {
      const info = await mod.getCompilationInfo();
      const shaderErrors = info.messages.filter((m) => m.type === "error");
      if (shaderErrors.length > 0) {
        throw new Error(shaderErrors.map((m) => m.message).join("; "));
      }
    }
  }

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

  const pipeline = device.createRenderPipeline({
    label: "evo-1 organisms",
    layout: "auto",
    vertex: { module, entryPoint: "vs_main", buffers: [instanceLayout] },
    fragment: {
      module,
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

  const wakePipeline = device.createRenderPipeline({
    label: "evo-1 trail wakes",
    layout: "auto",
    vertex: { module, entryPoint: "vs_main", buffers: [instanceLayout] },
    fragment: {
      module,
      entryPoint: "fs_main",
      targets: [{
        format: TRAIL_FORMAT,
        blend: {
          color: { srcFactor: "one", dstFactor: "one", operation: "add" },
          alpha: { srcFactor: "one", dstFactor: "one", operation: "add" },
        },
      }],
    },
    primitive: { topology: "triangle-list" },
  });

  const fadePipeline = device.createRenderPipeline({
    label: "evo-1 trail fade",
    layout: "auto",
    vertex: { module: postModule, entryPoint: "vs_full" },
    fragment: {
      module: postModule,
      entryPoint: "fs_fade",
      targets: [{ format: TRAIL_FORMAT }],
    },
    primitive: { topology: "triangle-list" },
  });

  const compositePipeline = device.createRenderPipeline({
    label: "evo-1 trail composite",
    layout: "auto",
    vertex: { module: postModule, entryPoint: "vs_full" },
    fragment: {
      module: postModule,
      entryPoint: "fs_composite",
      targets: [{
        format,
        blend: {
          color: { srcFactor: "one", dstFactor: "one", operation: "add" },
          alpha: { srcFactor: "zero", dstFactor: "one", operation: "add" },
        },
      }],
    },
    primitive: { topology: "triangle-list" },
  });

  // Probe WebGPU swapchain health on a disposable canvas so the primary canvas
  // remains untouched for WebGL/Canvas2D fallback if swapchain allocation fails.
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
    const probeEncoder = device.createCommandEncoder({ label: "evo-1 swapchain probe" });
    const probePass = probeEncoder.beginRenderPass({
      colorAttachments: [{
        view: probeContext.getCurrentTexture().createView(),
        clearValue: { r: 0.009, g: 0.015, b: 0.032, a: 1 },
        loadOp: "clear",
        storeOp: "store",
      }],
    });
    probePass.end();
    device.queue.submit([probeEncoder.finish()]);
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

  const fieldBuffer = device.createBuffer({
    size: BYTES_PER_INSTANCE,
    usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST,
  });
  device.queue.writeBuffer(fieldBuffer, 0, FIELD_INSTANCE);

  const selectionBuffer = device.createBuffer({
    size: BYTES_PER_INSTANCE,
    usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST,
  });

  const fadeUniformBuffer = device.createBuffer({
    size: 16,
    usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
  });

  const trailSampler = device.createSampler({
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
    pipeline,
    wakePipeline,
    fadePipeline,
    compositePipeline,
    fieldBuffer,
    selectionBuffer,
    fadeUniformBuffer,
    trailSampler,
    trailTextures: null,
    trailViews: null,
    fadeBindGroups: null,
    compositeBindGroups: null,
    trailIndex: 0,
    trailWidth: 0,
    trailHeight: 0,
    lastCameraKey: "",
  };
  renderer.fieldUniform = createUniform(device, pipeline);
  renderer.resourceUniform = createUniform(device, pipeline);
  renderer.agentUniform = createUniform(device, pipeline);
  renderer.wakeUniform = createUniform(device, wakePipeline);
  renderer.pulseUniform = createUniform(device, pipeline);
  renderer.selectionUniform = createUniform(device, pipeline);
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
  clearTrails,
) {
  const { canvas, context, device, pipeline, wakePipeline, fadePipeline, compositePipeline, fieldBuffer } = renderer;
  const width = canvas.width;
  const height = canvas.height;
  if (width === 0 || height === 0) return;

  const trailsEnabled = trailPersistence > 0.01;
  const cameraKey = `${scale.toFixed(4)}:${centerWorldX.toFixed(2)}:${centerWorldY.toFixed(2)}:${colorMode}`;
  const cameraMoved = renderer.lastCameraKey !== cameraKey;
  renderer.lastCameraKey = cameraKey;

  const writeUniform = (slot, kind, extra = 0) => {
    const data = new Float32Array([
      worldWidth,
      worldHeight,
      width,
      height,
      scale,
      centerWorldX,
      centerWorldY,
      time,
      kind,
      colorMode,
      extra,
      0,
    ]);
    device.queue.writeBuffer(slot.buffer, 0, data);
  };

  writeUniform(renderer.fieldUniform, 2);
  writeUniform(renderer.resourceUniform, 0);
  writeUniform(renderer.agentUniform, 1);
  writeUniform(renderer.wakeUniform, 3, Math.min(Math.max(trailPersistence, 0), 0.95));
  writeUniform(renderer.pulseUniform, 5);
  if (hasSelection) {
    writeUniform(renderer.selectionUniform, 4);
    device.queue.writeBuffer(renderer.selectionBuffer, 0, selection);
  }

  const resourceBuffer = ensureInstanceBuffer(renderer, "resourceBuffer", resourceCount);
  const agentBuffer = ensureInstanceBuffer(renderer, "agentBuffer", agentCount);
  const pulseBuffer = ensureInstanceBuffer(renderer, "pulseBuffer", pulseCount);
  if (resourceCount > 0) {
    device.queue.writeBuffer(resourceBuffer, 0, resources);
  }
  if (agentCount > 0) {
    device.queue.writeBuffer(agentBuffer, 0, agents);
  }
  if (pulseCount > 0) {
    device.queue.writeBuffer(pulseBuffer, 0, pulses);
  }

  const encoder = device.createCommandEncoder({ label: "evo-1 frame" });

  let compositeGroup = null;
  if (trailsEnabled) {
    const resized = ensureTrailTextures(renderer, width, height);
    const shouldResetTrails = resized || clearTrails || cameraMoved;
    const srcIdx = renderer.trailIndex;
    const dstIdx = 1 - srcIdx;

    device.queue.writeBuffer(
      renderer.fadeUniformBuffer,
      0,
      new Float32Array([Math.min(Math.max(trailPersistence, 0), 0.95), 0.0018, 0, 0]),
    );

    const trailPass = encoder.beginRenderPass({
      colorAttachments: [{
        view: renderer.trailViews[dstIdx],
        clearValue: { r: 0, g: 0, b: 0, a: 1 },
        loadOp: "clear",
        storeOp: "store",
      }],
    });

    if (!shouldResetTrails) {
      trailPass.setPipeline(fadePipeline);
      trailPass.setBindGroup(0, renderer.fadeBindGroups[srcIdx]);
      trailPass.draw(3, 1);
    }

    if (agentCount > 0) {
      trailPass.setPipeline(wakePipeline);
      trailPass.setBindGroup(0, renderer.wakeUniform.bindGroup);
      trailPass.setVertexBuffer(0, agentBuffer);
      trailPass.draw(6, agentCount);
    }

    trailPass.end();
    renderer.trailIndex = dstIdx;
    compositeGroup = renderer.compositeBindGroups[dstIdx];
  }

  const view = context.getCurrentTexture().createView();
  const pass = encoder.beginRenderPass({
    colorAttachments: [{
      view,
      clearValue: { r: 0.009, g: 0.015, b: 0.032, a: 1 },
      loadOp: "clear",
      storeOp: "store",
    }],
  });

  pass.setPipeline(pipeline);
  pass.setBindGroup(0, renderer.fieldUniform.bindGroup);
  pass.setVertexBuffer(0, fieldBuffer);
  pass.draw(6, 1);

  if (compositeGroup) {
    pass.setPipeline(compositePipeline);
    pass.setBindGroup(0, compositeGroup);
    pass.draw(3, 1);
    pass.setPipeline(pipeline);
  }

  if (resourceCount > 0) {
    pass.setBindGroup(0, renderer.resourceUniform.bindGroup);
    pass.setVertexBuffer(0, resourceBuffer);
    pass.draw(6, resourceCount);
  }
  if (agentCount > 0) {
    pass.setBindGroup(0, renderer.agentUniform.bindGroup);
    pass.setVertexBuffer(0, agentBuffer);
    pass.draw(6, agentCount);
  }
  if (pulseCount > 0) {
    pass.setBindGroup(0, renderer.pulseUniform.bindGroup);
    pass.setVertexBuffer(0, pulseBuffer);
    pass.draw(6, pulseCount);
  }
  if (hasSelection) {
    pass.setBindGroup(0, renderer.selectionUniform.bindGroup);
    pass.setVertexBuffer(0, renderer.selectionBuffer);
    pass.draw(6, 1);
  }
  pass.end();
  device.queue.submit([encoder.finish()]);
}
