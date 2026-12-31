import { onBeforeUnmount, ref, type Ref } from "vue";

/** Draggable master-detail splitter: drag the vertical separator to change ratio (%). */
export function useSplit(storageKey?: string, defaultRatio = 53, min = 20, max = 80) {
  const ratio = ref(defaultRatio);
  if (storageKey) {
    const saved = Number(localStorage.getItem(storageKey));
    if (Number.isFinite(saved) && saved >= min && saved <= max) ratio.value = saved;
  }
  function start(e: MouseEvent) {
    const sep = e.currentTarget as HTMLElement;
    const container = sep.parentElement as HTMLElement;
    if (!container) return;
    const rect = container.getBoundingClientRect();
    document.body.style.cursor = "col-resize";
    document.body.style.userSelect = "none";
    const move = (ev: MouseEvent) => {
      const pct = ((ev.clientX - rect.left) / rect.width) * 100;
      ratio.value = Math.round(Math.min(max, Math.max(min, pct)) * 10) / 10;
    };
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      document.body.style.cursor = "";
      document.body.style.userSelect = "";
      if (storageKey) {
        try {
          localStorage.setItem(storageKey, String(ratio.value));
        } catch {
          /* ignore */
        }
      }
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  }
  return { ratio, start };
}

/** Column resizing for a fixed-layout table. Drag the right edge of a header cell. */
export function useColResize(widths: Ref<number[]>, storageKey?: string) {
  if (storageKey) {
    try {
      const saved = JSON.parse(localStorage.getItem(storageKey) || "null");
      if (Array.isArray(saved) && saved.length === widths.value.length && saved.every((n) => typeof n === "number" && n >= 40)) {
        widths.value = saved;
      }
    } catch {
      /* ignore */
    }
  }
  let idx = -1;
  let startX = 0;
  let startW = 0;
  function onMove(e: MouseEvent) {
    if (idx < 0) return;
    widths.value[idx] = Math.max(40, Math.round(startW + (e.clientX - startX)));
  }
  function onUp() {
    window.removeEventListener("mousemove", onMove);
    window.removeEventListener("mouseup", onUp);
    if (storageKey && idx >= 0) {
      try {
        localStorage.setItem(storageKey, JSON.stringify(widths.value));
      } catch {
        /* ignore */
      }
    }
    idx = -1;
  }
  function start(i: number, e: MouseEvent) {
    idx = i;
    startX = e.clientX;
    startW = widths.value[i];
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  }
  onBeforeUnmount(() => {
    window.removeEventListener("mousemove", onMove);
    window.removeEventListener("mouseup", onUp);
  });
  return { start };
}

export function sumWidths(w: number[]): number {
  return w.reduce((a, b) => a + b, 0);
}
