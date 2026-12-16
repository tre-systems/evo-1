const FLOATS_PER_INSTANCE = 16;
const BYTES_PER_INSTANCE = FLOATS_PER_INSTANCE * 4;

const FIELD_INSTANCE = new Float32Array([
  0, 0, 0, 0,
  1, 0, 1, 0,
  1, 0, 0, 0,
  0, 0, 0, 0,
]);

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
  const format = navigator.gpu.getPreferredCanvasFormat();

  device.pushErrorScope("validation");
  const module = device.createShaderModule({ label: "evo-1 organisms", code: shaderSource });
  if (typeof module.getCompilationInfo === "function") {
    const info = await module.getCompilationInfo();
    const shaderErrors = info.messages.filter((m) => m.type === "error");
    if (shaderErrors.length > 0) {
      throw new Error(shaderErrors.map((m) => m.message).join("; "));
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
        clearValue: { r: 0.012, g: 0.018, b: 0.036, a: 1 },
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

  const renderer = { canvas, context, device, format, pipeline, fieldBuffer };
  renderer.fieldUniform = createUniform(device, pipeline);
  renderer.resourceUniform = createUniform(device, pipeline);
  renderer.agentUniform = createUniform(device, pipeline);
  return renderer;
}

export function renderWebGpu(
  renderer,
  agents,
  agentCount,
  resources,
  resourceCount,
  worldWidth,
  worldHeight,
  scale,
  centerWorldX,
  centerWorldY,
  time,
  colorMode,
) {
  const { canvas, context, device, pipeline, fieldBuffer } = renderer;
  const width = canvas.width;
  const height = canvas.height;
  if (width === 0 || height === 0) return;

  const writeUniform = (slot, kind) => {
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
      0,
      0,
    ]);
    device.queue.writeBuffer(slot.buffer, 0, data);
  };

  writeUniform(renderer.fieldUniform, 2);
  writeUniform(renderer.resourceUniform, 0);
  writeUniform(renderer.agentUniform, 1);

  const resourceBuffer = ensureInstanceBuffer(renderer, "resourceBuffer", resourceCount);
  const agentBuffer = ensureInstanceBuffer(renderer, "agentBuffer", agentCount);
  if (resourceCount > 0) {
    device.queue.writeBuffer(resourceBuffer, 0, resources);
  }
  if (agentCount > 0) {
    device.queue.writeBuffer(agentBuffer, 0, agents);
  }

  const encoder = device.createCommandEncoder({ label: "evo-1 frame" });
  const view = context.getCurrentTexture().createView();
  const pass = encoder.beginRenderPass({
    colorAttachments: [{
      view,
      clearValue: { r: 0.012, g: 0.018, b: 0.036, a: 1 },
      loadOp: "clear",
      storeOp: "store",
    }],
  });

  pass.setPipeline(pipeline);
  pass.setBindGroup(0, renderer.fieldUniform.bindGroup);
  pass.setVertexBuffer(0, fieldBuffer);
  pass.draw(6, 1);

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
  pass.end();
  device.queue.submit([encoder.finish()]);
}
