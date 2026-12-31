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
  { key: "name", label: "名称", w: 120 },
  { key: "ip", label: "IP", w: 120 },
  { key: "heap.percent", label: "Heap%", w: 70 },
  { key: "ram.percent", label: "RAM%", w: 70 },
  { key: "cpu", label: "CPU%", w: 66 },
  { key: "load_1m", label: "Load 1m", w: 80 },
  { key: "role", label: "角色", w: 80 },
  { key: "master", label: "主节点", w: 80 },
];
const widths = ref<number[]>(cols.map((c) => c.w));
const { start: startResize } = useColResize(widths, "esh.cols.nodes");
const tableWidth = computed(() => sumWidths(widths.value));

async function load() {
  loading.value = true;
  try {
    rows.value = await api.nodes(props.clusterId);
    error.value = "";
    const key = selected.value?.name;
    selected.value = key ? rows.value.find((r) => r.name === key) || null : null;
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
    const name = String(r.name || "").toLowerCase();
    const ip = String(r.ip || "").toLowerCase();
    return name.includes(f) || ip.includes(f);
  });
});

const current = computed(() => selected.value);

function select(r: any) {
  selected.value = r;
}

const viewNode = ref<any>(null);
const toast = ref("");
async function copyNodeJson() {
  if (!viewNode.value) return;
  await api.copyText(JSON.stringify(viewNode.value, null, 2));
  toast.value = "已复制 JSON";
  window.setTimeout(() => {
    if (toast.value === "已复制 JSON") toast.value = "";
  }, 2000);
}
function cellClass(col: any, r: any) {
  if (col.key === "name") return "idc";
  if (col.key === "ip") return "dt";
  if (col.key === "master") return r.master === "*" ? "kw" : "dt";
  if (["heap.percent", "ram.percent", "cpu", "load_1m"].includes(col.key)) return "num";
  return "";
}
</script>

<template>
  <div class="page flush">
    <div class="masterdetail">
      <div class="md-left" style="flex: 1">
        <div class="md-toolbar">
          <div class="inp"><input v-model="filter" placeholder="过滤：名称 / IP…" /></div>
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
              :key="r.name + i"
              :class="{ rs: current && r.name === current.name }"
              @click="select(r)"
              @dblclick="viewNode = r"
            >
              <td v-for="(c, ci) in cols" :key="c.key" :class="cellClass(c, r)" :title="String(r[c.key] ?? '')">
                {{ r[c.key] }}
              </td>
            </tr>
          </tbody>
        </table>
        <div v-if="error" class="warnbox" style="margin: 8px">{{ error }}</div>
      </div>
    </div>

    <!-- 双击节点弹窗 -->
    <div v-if="viewNode" class="modal-mask" @click.self="viewNode = null">
      <div class="modal wide">
        <div class="mh">
          节点详情
          <span class="ms">{{ viewNode.name }} · {{ viewNode.ip }} · ES {{ viewNode.version }}</span>
        </div>
        <div class="mb">
          <div class="jtree-editor jtree">
            <JsonTree :value="viewNode" root />
          </div>
        </div>
        <div class="mf">
          <button class="btn" @click="copyNodeJson">复制 JSON</button>
          <button class="btn primary" @click="viewNode = null">关闭</button>
        </div>
      </div>
    </div>

    <div v-if="toast" class="toast">{{ toast }}</div>
  </div>
</template>
