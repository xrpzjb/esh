<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { api, errMsg } from "../api";
import { sumWidths, useColResize } from "../colresize";
import JsonTree from "./JsonTree.vue";

const props = defineProps<{ clusterId: string }>();

const rows = ref<any[]>([]);
const filter = ref("");
const selected = ref<any>(null);
const loading = ref(false);
const error = ref("");

const cols = [
  { key: "index", label: "索引", w: 200 },
  { key: "shard", label: "分片", w: 52 },
  { key: "prirep", label: "p/r", w: 46 },
  { key: "state", label: "状态", w: 112 },
  { key: "docs", label: "文档数", w: 84 },
  { key: "store", label: "大小", w: 80 },
  { key: "node", label: "节点", w: 120 },
  { key: "ip", label: "IP", w: 120 },
];
const widths = ref<number[]>(cols.map((c) => c.w));
const { start: startResize } = useColResize(widths, "esh.cols.shards");
const tableWidth = computed(() => sumWidths(widths.value));

function rowKey(r: any) {
  return `${r.index}|${r.shard}|${r.prirep}`;
}

async function load() {
  loading.value = true;
  try {
    rows.value = await api.shards(props.clusterId);
    error.value = "";
    const k = selected.value ? rowKey(selected.value) : "";
    selected.value = k ? rows.value.find((r) => rowKey(r) === k) || null : null;
  } catch (e) {
    error.value = errMsg(e);
  } finally {
    loading.value = false;
  }
}
onMounted(load);

const filtered = computed(() => {
  const f = filter.value.trim().toLowerCase();
  if (!f) return rows.value;
  return rows.value.filter((r) => {
    const hay = `${r.index || ""} ${r.node || ""} ${r.state || ""}`.toLowerCase();
    return hay.includes(f);
  });
});
const current = computed(() => selected.value);

function select(r: any) {
  selected.value = r;
}

const viewShard = ref<any>(null);
const toast = ref("");
async function copyShardJson() {
  if (!viewShard.value) return;
  await api.copyText(JSON.stringify(viewShard.value, null, 2));
  toast.value = "已复制 JSON";
  window.setTimeout(() => {
    if (toast.value === "已复制 JSON") toast.value = "";
  }, 2000);
}

function cellClass(col: any, r: any) {
  switch (col.key) {
    case "index":
      return "idc";
    case "shard":
    case "prirep":
    case "docs":
    case "store":
      return "num";
    case "state":
      return r.state === "UNASSIGNED" ? "num" : "kw";
    case "ip":
      return "dt";
    default:
      return "";
  }
}
</script>

<template>
  <div class="page flush">
    <div class="masterdetail">
      <div class="md-left" style="flex: 1">
        <div class="md-toolbar">
          <div class="inp"><input v-model="filter" placeholder="过滤：索引 / 节点 / 状态…" /></div>
          <button class="btn" :disabled="loading" @click="load">刷新</button>
        </div>
        <table class="table" :style="{ width: tableWidth + 'px', minWidth: '100%' }">
          <thead>
            <tr>
              <th v-for="(c, i) in cols" :key="c.key" :style="{ width: widths[i] + 'px' }" :title="c.label">
                {{ c.label }}
                <span class="col-resizer" @mousedown.prevent="startResize(i, $event)"></span>
              </th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="(r, i) in filtered"
              :key="rowKey(r) + i"
              :class="{ rs: current && rowKey(r) === rowKey(current) }"
              @click="select(r)"
              @dblclick="viewShard = r"
            >
              <td
                v-for="c in cols"
                :key="c.key"
                :class="cellClass(c, r)"
                :title="c.key === 'state' && r['unassigned.reason'] ? `${r.state} (${r['unassigned.reason']})` : String(r[c.key] ?? '')"
              >
                {{ c.key === "node" || c.key === "ip" ? r[c.key] || "—" : r[c.key] }}
              </td>
            </tr>
          </tbody>
        </table>
        <div v-if="error" class="warnbox" style="margin: 8px">{{ error }}</div>
      </div>
    </div>

    <!-- 双击分片弹窗 -->
    <div v-if="viewShard" class="modal-mask" @click.self="viewShard = null">
      <div class="modal wide">
        <div class="mh">
          分片详情
          <span class="ms">
            {{ viewShard.index }} [{{ viewShard.shard }}][{{ viewShard.prirep }}] · {{ viewShard.state }}
          </span>
        </div>
        <div class="mb">
          <div class="jtree-editor jtree">
            <JsonTree :value="viewShard" root />
          </div>
        </div>
        <div class="mf">
          <button class="btn" @click="copyShardJson">复制 JSON</button>
          <button class="btn primary" @click="viewShard = null">关闭</button>
        </div>
      </div>
    </div>

    <div v-if="toast" class="toast">{{ toast }}</div>
  </div>
</template>
