<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { api, errMsg } from "../api";
import { store } from "../store";

const props = defineProps<{ clusterId: string }>();

const health = ref<any>(null);
const ov = ref<any>(null);
const error = ref("");
const loading = ref(false);
const updatedAt = ref("");
const autoRefresh = ref(true);
let timer: number | undefined;

async function load() {
  loading.value = true;
  try {
    const [h, o] = await Promise.all([api.clusterHealth(props.clusterId), api.overview(props.clusterId)]);
    health.value = h;
    ov.value = o;
    error.value = "";
    updatedAt.value = new Date().toLocaleTimeString("zh-CN", { hour12: false });
  } catch (e) {
    error.value = errMsg(e);
  } finally {
    loading.value = false;
  }
}

function schedule() {
  if (timer) window.clearInterval(timer);
  timer = window.setInterval(() => {
    if (autoRefresh.value) load();
  }, 30000);
}

onMounted(() => {
  load();
  schedule();
});
onBeforeUnmount(() => {
  if (timer) window.clearInterval(timer);
});

const status = computed(() => String(health.value?.status || "").toLowerCase());
const statusLabel = computed(() => (health.value?.status || "UNKNOWN").toUpperCase());
const statusCn = computed(() => {
  switch (status.value) {
    case "green":
      return "绿色";
    case "yellow":
      return "黄色";
    case "red":
      return "红色";
    default:
      return statusLabel.value;
  }
});
const statusPill = computed(() => {
  switch (status.value) {
    case "green":
      return "pill g";
    case "yellow":
      return "pill y";
    case "red":
      return "pill r";
    default:
      return "pill";
  }
});
const statusExp = computed(() => {
  switch (status.value) {
    case "green":
      return "集群健康 · 全部主分片和副本已分配";
    case "yellow":
      return "部分副本未分配（数据可读写）";
    case "red":
      return "存在未分配的主分片（数据不完整）";
    default:
      return "";
  }
});

const profileName = computed(() => store.clusters.find((c: any) => c.id === props.clusterId)?.name || "");

function fmt(n: any): string {
  const v = Number(n || 0);
  return v.toLocaleString("en-US");
}
function gib(bytes: any, digits = 1): string {
  const v = Number(bytes || 0) / 1024 / 1024 / 1024;
  return `${v.toFixed(digits)} GiB`;
}
function pct(v: any): string {
  return `${Math.round(Number(v || 0))}%`;
}

const metrics = computed(() => {
  const h = health.value || {};
  return [
    { label: "节点数", value: h.number_of_nodes ?? "—" },
    { label: "数据节点", value: h.number_of_data_nodes ?? "—" },
    { label: "活跃分片", value: h.active_shards ?? "—" },
    { label: "主分片", value: h.active_primary_shards ?? "—" },
    { label: "迁移中", value: h.relocating_shards ?? "—" },
    { label: "初始化中", value: h.initializing_shards ?? "—" },
    { label: "未分配", value: h.unassigned_shards ?? "—", warn: (h.unassigned_shards || 0) > 0 },
    { label: "延迟未分配", value: h.delayed_unassigned_shards ?? "—", warn: (h.delayed_unassigned_shards || 0) > 0 },
    { label: "待处理任务", value: h.number_of_pending_tasks ?? "—" },
    { label: "在途抓取", value: h.number_of_in_flight_fetch ?? "—" },
    { label: "活跃分片百分比", value: h.active_shards_percent_as_number != null ? `${Number(h.active_shards_percent_as_number).toFixed(1)}%` : "—" },
  ];
});
</script>

<template>
  <div class="page" style="overflow: auto">
    <div v-if="error && !health" class="statuscard red">
      <div class="big">连接失败</div>
      <div class="exp">{{ error }}</div>
    </div>
    <template v-else-if="health && ov">
      <div class="statuscard" :class="{ yellow: status === 'yellow', red: status === 'red' }">
        <div class="big">{{ statusLabel }}</div>
        <div class="exp">{{ statusExp }}</div>
        <div class="upd">
          <label style="margin-right: 8px"><input v-model="autoRefresh" type="checkbox" /> 每 30s 自动刷新</label>
          上次更新 {{ updatedAt }}
        </div>
      </div>

      <!-- 集群信息总览 -->
      <div class="ov-panel">
        <div class="ov-head">
          <div class="ov-ident">
            <div class="ov-name">{{ profileName || ov.clusterName }}</div>
            <div class="ov-sub">{{ ov.clusterName }} · Elasticsearch {{ ov.version }}</div>
            <div class="ov-uuid">{{ ov.uuid }}</div>
          </div>
          <div class="ov-status">
            <span :class="statusPill">{{ statusCn }}</span>
            <span class="ms">{{ fmt(ov.unassignedShards) }} 个未分配分片</span>
          </div>
        </div>
        <div class="ov-stats">
          <div class="ov-stat">
            <div class="ov-v">{{ fmt(ov.nodes.total) }} 个节点</div>
            <div class="ov-l">{{ fmt(ov.nodes.data) }} 个数据节点 · {{ fmt(ov.nodes.masterEligible) }} 个可选主节点</div>
          </div>
          <div class="ov-stat">
            <div class="ov-v">{{ fmt(ov.indices.count) }} 个索引</div>
            <div class="ov-l">{{ fmt(ov.indices.docs) }} 个文档 · 磁盘占用 {{ gib(ov.indices.storeBytes) }}</div>
          </div>
          <div class="ov-stat">
            <div class="ov-v">{{ fmt(ov.activePrimaryShards) }} 个主分片</div>
            <div class="ov-l">共 {{ fmt(ov.totalShards) }} 个</div>
          </div>
        </div>
        <div class="ov-gauges">
          <div class="ov-gauge">
            <div class="ov-gh">CPU</div>
            <div class="ov-gv">{{ pct(ov.cpu.percent) }}</div>
            <div class="ov-gl">最高节点 <b>{{ ov.cpu.node || "—" }}</b></div>
          </div>
          <div class="ov-gauge">
            <div class="ov-gh">磁盘</div>
            <div class="ov-gv">{{ pct(ov.disk.percent) }}</div>
            <div class="ov-gl">最高节点 <b>{{ ov.disk.node || "—" }}</b></div>
            <div class="ov-gl">水位线 {{ ov.disk.watermarkLow }}% / {{ ov.disk.watermarkHigh }}% / {{ ov.disk.watermarkFlood }}%</div>
          </div>
          <div class="ov-gauge">
            <div class="ov-gh">JVM 堆</div>
            <div class="ov-gv">{{ pct(ov.heap.percent) }}</div>
            <div class="ov-gl">最高节点 <b>{{ ov.heap.node || "—" }}</b></div>
            <div class="ov-gl">{{ gib(ov.heap.usedBytes, 2) }} / {{ gib(ov.heap.maxBytes, 2) }}</div>
          </div>
        </div>
      </div>

      <div class="gridmetrics">
        <div v-for="m in metrics" :key="m.label" class="mcard" :class="{ warn: m.warn }">
          <div class="mv">{{ m.value }}</div>
          <div class="ml">{{ m.label }}</div>
        </div>
      </div>
      <div v-if="error" class="statuscard red" style="margin-top: 10px; padding: 6px 12px">
        <div class="exp" style="color: var(--red)">{{ error }}</div>
      </div>
    </template>
    <div v-else class="loading-line">加载中…</div>
  </div>
</template>
