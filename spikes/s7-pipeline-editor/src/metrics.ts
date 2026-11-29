// Latency from the input event to the frame after Vue has applied the DOM update.
type Sample = { op: string; ms: number };
declare global {
  interface Window {
    __metrics: { samples: Sample[]; render?: number };
  }
}
window.__metrics = { samples: [] };

const afterPaint = () => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r())));

export function measure(op: string, eventTime: number, nextTick: () => Promise<void>) {
  void nextTick().then(afterPaint).then(() => {
    window.__metrics.samples.push({ op, ms: performance.now() - eventTime });
  });
}

export async function measureRender(start: number) {
  await afterPaint();
  window.__metrics.render = performance.now() - start;
}
