import { createStore } from '../ui/store';

export interface Gpu {
  adapter: GPUAdapter;
  device: GPUDevice;
  name: string;
  f16: boolean;
}

// undefined while asking, null when the browser has none
export const gpuState = createStore<Gpu | null | undefined>(undefined);

const LIMITS = [
  'maxBufferSize', 'maxStorageBufferBindingSize', 'maxStorageBuffersPerShaderStage', 'maxStorageTexturesPerShaderStage',
  'maxTextureDimension3D', 'maxComputeWorkgroupsPerDimension', 'maxComputeInvocationsPerWorkgroup',
] as const;

let asked: Promise<Gpu | null> | null = null;

// the one device of the page: the 3D view and the tunnel share it
export function getGpu(): Promise<Gpu | null> {
  asked ??= (async () => {
    const adapter = navigator.gpu ? await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' }) : null;
    if (!adapter) {
      gpuState.set(null);
      return null;
    }
    // tier1 lets the tunnel keep Q in one 16-bit channel
    const wanted = ['shader-f16', 'float32-filterable', 'timestamp-query', 'texture-formats-tier1'] as GPUFeatureName[];
    const device = await adapter.requestDevice({
      requiredFeatures: wanted.filter((f) => adapter.features.has(f)),
      requiredLimits: Object.fromEntries(LIMITS.map((k) => [k, adapter.limits[k]])),
    });
    const info = adapter.info;
    const name = info.description || [info.vendor, info.architecture].filter(Boolean).join(' ');
    const gpu: Gpu = { adapter, device, name: name ? `WebGPU \u00b7 ${name}` : 'WebGPU', f16: device.features.has('shader-f16') };
    device.lost.then(() => gpuState.set(null));
    gpuState.set(gpu);
    return gpu;
  })();
  return asked;
}
