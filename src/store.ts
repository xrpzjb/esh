import { reactive } from "vue";

export type TabKey = "overview" | "nodes" | "shards" | "indices" | "data" | "search" | "settings";

export const store = reactive({
  clusters: [] as any[],
  activeId: "" as string,
  tab: "overview" as TabKey,
  theme: localStorage.getItem("esh.theme") || "default",
  fontSize: localStorage.getItem("esh.fontSize") || "14",
  // data browse sub-tabs
  openTabs: [] as string[],
  activeIndex: "" as string,
  // one-shot request to prefill search tab
  searchRequest: null as null | { path: string; body: string },
  aboutOpen: false,
  pendingAddCluster: false,
  clustersLoaded: false,
});

export function applyTheme(theme: string) {
  store.theme = theme;
  localStorage.setItem("esh.theme", theme);
  document.documentElement.dataset.theme = theme;
}

export function applyFontSize(size: string) {
  store.fontSize = size;
  localStorage.setItem("esh.fontSize", size);
  document.documentElement.dataset.fontsize = size;
}

export function openIndexTab(name: string) {
  if (!store.openTabs.includes(name)) store.openTabs.push(name);
  store.activeIndex = name;
}

export function closeIndexTab(name: string) {
  const i = store.openTabs.indexOf(name);
  if (i >= 0) store.openTabs.splice(i, 1);
  if (store.activeIndex === name) {
    store.activeIndex = store.openTabs[Math.min(i, store.openTabs.length - 1)] || "";
  }
}

export function resetIndexTabs() {
  store.openTabs = [];
  store.activeIndex = "";
}
