<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, errMsg } from "./api";
import { openIndexTab, resetIndexTabs, store, type TabKey } from "./store";
import Welcome from "./components/Welcome.vue";
import SettingsTab from "./components/SettingsTab.vue";
import OverviewTab from "./components/OverviewTab.vue";
import NodesTab from "./components/NodesTab.vue";
import ShardsTab from "./components/ShardsTab.vue";
import IndicesTab from "./components/IndicesTab.vue";
import DataBrowseTab from "./components/DataBrowseTab.vue";
import SearchTab from "./components/SearchTab.vue";
import UiSelect from "./components/UiSelect.vue";

const clusters = ref<any[]>([]);
const loadError = ref("");

const tabs: { key: TabKey; label: string; ic: string }[] = [
  { key: "overview", label: "概览", ic: "ic-overview" },
  { key: "nodes", label: "节点", ic: "ic-node" },
  { key: "shards", label: "分片", ic: "ic-shard" },
  { key: "indices", label: "索引", ic: "ic-index" },
  { key: "data", label: "数据", ic: "ic-data" },
  { key: "search", label: "搜索", ic: "ic-search" },
];

const activeCluster = computed(() => clusters.value.find((c) => c.id === store.activeId) || null);
const clusterOptions = computed(() => clusters.value.map((c) => ({ label: c.name, value: c.id })));

async function reloadClusters() {
  try {
    clusters.value = await api.listClusters();
    store.clusters = clusters.value;
    if (!clusters.value.some((c) => c.id === store.activeId)) {
      store.activeId = clusters.value[0]?.id || "";
      resetIndexTabs();
    }
    store.clustersLoaded = true;
  } catch (e) {
    loadError.value = errMsg(e);
  }
}

onMounted(reloadClusters);

watch(
  () => store.activeId,
  (nid, oid) => {
    if (nid !== oid) {
      resetIndexTabs();
      store.searchRequest = null;
    }
  }
);

function goSettings() {
  store.tab = "settings";
}

function onAddFromWelcome() {
  store.tab = "settings";
  store.pendingAddCluster = true;
}

function onGoData(name: string) {
  openIndexTab(name);
  store.tab = "data";
}

function onGoSearch() {
  store.tab = "search";
}

const tabComponent = computed(() => {
  switch (store.tab) {
    case "overview":
      return OverviewTab;
    case "nodes":
      return NodesTab;
    case "shards":
      return ShardsTab;
    case "indices":
      return IndicesTab;
    case "data":
      return DataBrowseTab;
    case "search":
      return SearchTab;
    default:
      return null;
  }
});

const win = getCurrentWindow();
async function winMinimize() {
  try {
    await win.minimize();
  } catch {
    /* ignore */
  }
}
async function winMaximize() {
  try {
    await win.toggleMaximize();
  } catch {
    /* ignore */
  }
}
async function winClose() {
  try {
    await win.close();
  } catch {
    /* ignore */
  }
}
function onTitleDblClick(e: MouseEvent) {
  if ((e.target as HTMLElement).hasAttribute("data-tauri-drag-region")) winMaximize();
}
</script>

<template>
  <div class="topnav" data-tauri-drag-region @dblclick="onTitleDblClick">
    <img class="titlelogo" src="/logo.png" data-tauri-drag-region draggable="false" alt="" />
    <div class="clusterbox">
      <UiSelect
        :model-value="store.activeId"
        :options="clusterOptions"
        :disabled="!clusters.length"
        :placeholder="clusters.length ? '选择集群…' : '未配置集群'"
        :title="activeCluster?.hosts.join(',')"
        @update:model-value="(v) => (store.activeId = String(v))"
      />
      <span class="arrow"></span>
    </div>
    <button class="navset" :class="{ on: store.tab === 'settings' }" @click="goSettings">
      <span class="ic-gear"></span>设置
    </button>
    <div class="navtabs">
      <button
        v-for="t in tabs"
        :key="t.key"
        class="navtab"
        :class="{ on: store.tab === t.key }"
        :disabled="!activeCluster"
        @click="store.tab = t.key"
      >
        <span :class="t.ic"></span>{{ t.label }}
      </button>
    </div>
    <div class="winbtns">
      <button class="winbtn" title="最小化" @click="winMinimize">
        <svg viewBox="0 0 10 10" width="10" height="10"><path d="M0.5 5h9" stroke="currentColor" stroke-width="1.1" /></svg>
      </button>
      <button class="winbtn" title="最大化 / 还原" @click="winMaximize">
        <svg viewBox="0 0 10 10" width="10" height="10"><rect x="0.7" y="0.7" width="8.6" height="8.6" fill="none" stroke="currentColor" stroke-width="1.1" /></svg>
      </button>
      <button class="winbtn close" title="关闭" @click="winClose">
        <svg viewBox="0 0 10 10" width="10" height="10"><path d="M1 1l8 8M9 1 1 9" stroke="currentColor" stroke-width="1.1" /></svg>
      </button>
    </div>
  </div>

  <div class="content">
    <div v-if="loadError" class="warnbox" style="margin: 12px">{{ loadError }}</div>
    <SettingsTab v-if="store.tab === 'settings'" :clusters="clusters" @changed="reloadClusters" />
    <Welcome v-else-if="!clusters.length || !activeCluster" @add="onAddFromWelcome" />
    <template v-else>
      <KeepAlive>
        <component
          :is="tabComponent"
          :key="store.activeId + ':' + store.tab"
          :cluster-id="store.activeId"
          @go-data="onGoData"
          @go-search="onGoSearch"
        />
      </KeepAlive>
    </template>
  </div>

</template>
