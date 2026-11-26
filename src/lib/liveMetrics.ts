export interface LiveGameTelemetry {
  fps: number | null;
  frameMs: number | null;
  gpuMs: number | null;
  copyBackMs: number | null;
  draws: number | null;
  droppedPipeline: number | null;
  freeRamMb: number | null;
  vramUsedMb: number | null;
  memoryPressure: boolean;
}

export function extractLiveGameTelemetry(lines: string[]): LiveGameTelemetry | null {
  let fps: number | null = null;
  let frameMs: number | null = null;
  let gpuMs: number | null = null;
  let copyBackMs: number | null = null;
  let draws: number | null = null;
  let droppedPipeline: number | null = null;
  let freeRamMb: number | null = null;
  let vramUsedMb: number | null = null;
  let memoryPressure = false;

  for (let i = lines.length - 1; i >= 0; i--) {
    const line = lines[i];

    if (fps === null && line.includes("preparing: copies")) {
      const m = line.match(
        /(\d+(?:\.\d+)?)\s+fps,\s+(\d+(?:\.\d+)?)\s+ms\/frame.*?;\s*(\d+(?:\.\d+)?)\s+on the GPU;\s*(\d+(?:\.\d+)?)\s+copying back.*?(\d+)\s+draws\/frame,\s+dropped\s+(\d+)/,
      );
      if (m) {
        fps = Number.parseFloat(m[1]);
        frameMs = Number.parseFloat(m[2]);
        gpuMs = Number.parseFloat(m[3]);
        copyBackMs = Number.parseFloat(m[4]);
        draws = Number.parseInt(m[5], 10);
        droppedPipeline = Number.parseInt(m[6], 10);
      }
    }

    if (freeRamMb === null && line.includes("MB free")) {
      const m = line.match(/the PC has\s+(\d+)\s+MB free/);
      if (m) freeRamMb = Number.parseInt(m[1], 10);
    }

    if (freeRamMb === null && line.includes("physical_free_mib=")) {
      const m = line.match(/physical_free_mib=(\d+)/);
      if (m) {
        freeRamMb = Number.parseInt(m[1], 10);
        memoryPressure = true;
      }
    }

    if (!memoryPressure && line.includes("host memory pressure")) {
      memoryPressure = true;
    }

    if (vramUsedMb === null && line.includes("the card's own:")) {
      const m = line.match(/the card's own:\s+budget\s+\d+\s+MB,\s+in use\s+(\d+)\s+MB/);
      if (m) vramUsedMb = Number.parseInt(m[1], 10);
    }

    if (fps !== null && freeRamMb !== null && vramUsedMb !== null) break;
  }

  if (fps === null && freeRamMb === null && vramUsedMb === null && !memoryPressure) return null;
  return {
    fps,
    frameMs,
    gpuMs,
    copyBackMs,
    draws,
    droppedPipeline,
    freeRamMb,
    vramUsedMb,
    memoryPressure,
  };
}
