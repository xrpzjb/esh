<script setup lang="ts">
import { computed, onMounted, reactive, ref, watch } from "vue";
import { api, errMsg } from "../api";
import { sumWidths, useColResize } from "../colresize";
import JsonTree from "./JsonTree.vue";
import ConfirmDialog from "./ConfirmDialog.vue";

const props = defineProps<{ clusterId: string }>();
const emit = defineEmits<{ (e: "goData", index: string): void }>();

const rows = ref<any[]>([]);
const filterName = ref("");
const filterAlias = ref("");
const selectedName = ref("");
const detail = ref<any>(null);
const detailTab = ref<"mappings" | "settings" | "aliases">("mappings");
const detailModalOpen = ref(false);
const loading = ref(false);
const error = ref("");
const menuOpen = ref(false);
const toast = ref("");

const idxCols = [
  { key: "name", label: "名称", w: 190, cls: "idc" },
  { key: "health", label: "健康", w: 74, cls: "" },
  { key: "status", label: "状态", w: 60, cls: "" },
  { key: "pri", label: "主分片", w: 62, cls: "num" },
  { key: "rep", label: "副本", w: 50, cls: "num" },
  { key: "docs", label: "文档数", w: 92, cls: "num" },
  { key: "size", label: "大小", w: 76, cls: "num" },
  { key: "created", label: "创建时间", w: 104, cls: "dt" },
];
const idxWidths = ref<number[]>(idxCols.map((c) => c.w));
const { start: startIdxResize } = useColResize(idxWidths, "esh.cols.indices");
const idxTableWidth = computed(() => sumWidths(idxWidths.value));

function showToast(msg: string) {
  toast.value = msg;
  window.setTimeout(() => {
    if (toast.value === msg) toast.value = "";
  }, 2500);
}

async function load() {
  loading.value = true;
  try {
    rows.value = await api.indices(props.clusterId);
    error.value = "";
    if (selectedName.value && !rows.value.some((r) => r.name === selectedName.value)) {
      selectedName.value = "";
      detail.value = null;
      detailModalOpen.value = false;
    } else if (detailModalOpen.value && selectedName.value) {
      await loadDetail(selectedName.value);
    }
  } catch (e) {
    error.value = errMsg(e);
  } finally {
    loading.value = false;
  }
}
onMounted(load);

function select(row: any) {
  selectedName.value = row.name;
}

async function openModal(row: any) {
  selectedName.value = row.name;
  detailTab.value = "mappings";
  detailModalOpen.value = true;
  menuOpen.value = false;
  await loadDetail(row.name);
}

async function loadDetail(name: string) {
  try {
    detail.value = await api.indexDetail(props.clusterId, name);
  } catch (e) {
    error.value = errMsg(e);
  }
}

const filtered = computed(() => {
  const n = filterName.value.trim().toLowerCase();
  const a = filterAlias.value.trim().toLowerCase();
  return rows.value.filter((r) => {
    if (n && !String(r.name).toLowerCase().includes(n)) return false;
    if (a) {
      const aliases = (r.aliases || []).join(",").toLowerCase();
      if (!aliases.includes(a)) return false;
    }
    return true;
  });
});

const current = computed(() => rows.value.find((r) => r.name === selectedName.value) || null);

const aliasesEmpty = computed(() => {
  const a = detail.value?.aliases;
  return !a || Object.keys(a).length === 0;
});

function viewData() {
  if (!current.value) return;
  detailModalOpen.value = false;
  emit("goData", current.value.name);
}

// 行右键菜单
const ctx = ref<{ open: boolean; x: number; y: number }>({ open: false, x: 0, y: 0 });
function openCtx(row: any, e: MouseEvent) {
  selectedName.value = row.name;
  const menuW = 170;
  const menuH = 300;
  const x = Math.min(e.clientX, window.innerWidth - menuW - 8);
  const y = Math.min(e.clientY, window.innerHeight - menuH - 8);
  ctx.value = { open: true, x: Math.max(4, x), y: Math.max(4, y) };
}
function ctxRun(fn: () => any) {
  ctx.value.open = false;
  fn();
}
function ctxViewDetail() {
  ctx.value.open = false;
  if (current.value) openModal(current.value);
}
function ctxViewData() {
  ctx.value.open = false;
  viewData();
}
function ctxDelete() {
  ctx.value.open = false;
  deleteTarget.value = current.value;
}
function ctxClear() {
  ctx.value.open = false;
  clearTarget.value = current.value;
}

async function copyName() {
  if (!current.value) return;
  menuOpen.value = false;
  await api.copyText(current.value.name);
  showToast(`已复制索引名: ${current.value.name}`);
}

async function toggleOpen() {
  if (!current.value) return;
  const name = current.value.name;
  const wasOpen = current.value.status === "open";
  menuOpen.value = false;
  try {
    if (wasOpen) await api.closeIndex(props.clusterId, name);
    else await api.openIndex(props.clusterId, name);
    showToast(wasOpen ? `已关闭索引 ${name}` : `已打开索引 ${name}`);
    await load();
  } catch (e) {
    showToast(errMsg(e));
  }
}

async function refreshDetail() {
  menuOpen.value = false;
  if (selectedName.value) await loadDetail(selectedName.value);
  showToast("已刷新");
}

async function flushIdx() {
  if (!current.value) return;
  const name = current.value.name;
  menuOpen.value = false;
  try {
    await api.flushIndex(props.clusterId, name);
    showToast(`已 Flush ${name}`);
  } catch (e) {
    showToast(errMsg(e));
  }
}

async function forcemergeIdx() {
  if (!current.value) return;
  const name = current.value.name;
  menuOpen.value = false;
  try {
    await api.forcemergeIndex(props.clusterId, name);
    showToast(`已 Force Merge ${name}`);
    await load();
  } catch (e) {
    showToast(errMsg(e));
  }
}

const detailTreeEl = ref<HTMLElement | null>(null);
function setAllDetails(open: boolean) {
  const el = detailTreeEl.value;
  if (!el) return;
  el.querySelectorAll("details").forEach((d) => {
    (d as HTMLDetailsElement).open = open;
  });
}

const clearTarget = ref<any>(null);
async function confirmClear() {
  if (!clearTarget.value) return;
  const name = clearTarget.value.name;
  clearTarget.value = null;
  try {
    const res = await api.clearIndex(props.clusterId, name);
    showToast(`已清空 ${name}：${res?.deleted ?? 0} 条文档`);
    await load();
  } catch (e) {
    showToast(errMsg(e));
  }
}

const deleteTarget = ref<any>(null);
async function confirmDelete() {
  if (!deleteTarget.value) return;
  const name = deleteTarget.value.name;
  deleteTarget.value = null;
  try {
    await api.deleteIndex(props.clusterId, name);
    showToast(`已删除索引 ${name}`);
    selectedName.value = "";
    detail.value = null;
    detailModalOpen.value = false;
    await load();
  } catch (e) {
    showToast(errMsg(e));
  }
}

// create index dialog
const createOpen = ref(false);
const createForm = reactive({ name: "", settings: "", mappings: "" });
const createErr = ref("");
async function openCreate() {
  createForm.name = "";
  createForm.settings = '{\n  "number_of_shards": 1,\n  "number_of_replicas": 0\n}';
  createForm.mappings = "";
  createErr.value = "";
  createOpen.value = true;
}
async function submitCreate() {
  const name = createForm.name.trim();
  if (!/^[a-z0-9._-]+$/.test(name)) {
    createErr.value = "索引名仅允许小写字母、数字、点、下划线、短横线";
    return;
  }
  let settings: any = null;
  let mappings: any = null;
  try {
    if (createForm.settings.trim()) settings = JSON.parse(createForm.settings);
  } catch (e) {
    createErr.value = `Settings 不是合法 JSON: ${errMsg(e)}`;
    return;
  }
  try {
    if (createForm.mappings.trim()) mappings = JSON.parse(createForm.mappings);
  } catch (e) {
    createErr.value = `Mappings 不是合法 JSON: ${errMsg(e)}`;
    return;
  }
  try {
    await api.createIndex(props.clusterId, name, settings, mappings);
    createOpen.value = false;
    emit("goData", name);
  } catch (e) {
    createErr.value = errMsg(e);
  }
}

watch(
  () => props.clusterId,
  () => {
    selectedName.value = "";
    detail.value = null;
    detailModalOpen.value = false;
    load();
  }
);

function healthClass(h: string) {
  const x = String(h).toLowerCase();
  return x === "green" ? "pill g" : x === "yellow" ? "pill y" : x === "red" ? "pill r" : "pill";
}
</script>

<template>
  <div class="page flush">
    <div class="toolbar-band">
      <div class="inp" style="flex: 1; min-width: 0"><input v-model="filterName" placeholder="按名称过滤…" /></div>
      <div class="inp" style="flex: 1; min-width: 0"><input v-model="filterAlias" placeholder="按别名过滤…" /></div>
      <span class="ms">{{ filtered.length }} / {{ rows.length }}</span>
      <button class="btn" :disabled="loading" @click="load">刷新</button>
      <button class="btn" @click="openCreate">＋ 新建</button>
    </div>
    <div class="masterdetail">
      <div class="md-left" style="flex: 1">
        <table class="table" :style="{ width: idxTableWidth + 'px', minWidth: '100%' }">
          <thead>
            <tr>
              <th v-for="(c, ci) in idxCols" :key="c.key" :style="{ width: idxWidths[ci] + 'px' }" :title="c.label">
                {{ c.label }}
                <span class="col-resizer" @mousedown.prevent="startIdxResize(ci, $event)"></span>
              </th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="r in filtered"
              :key="r.name"
              class="dbl"
              :class="{ rs: r.name === selectedName }"
              @click="select(r)"
              @dblclick="select(r); viewData()"
              @contextmenu.prevent="openCtx(r, $event)"
            >
              <td
                v-for="c in idxCols"
                :key="c.key"
                :class="c.cls"
                :title="c.key === 'name' ? r.name : String(r[c.key] ?? '')"
              >
                <template v-if="c.key === 'health'">
                  <span :class="healthClass(r.health)">{{ String(r.health || "").toUpperCase() }}</span>
                </template>
                <template v-else>{{ r[c.key] }}</template>
              </td>
            </tr>
          </tbody>
        </table>
        <div v-if="error" class="warnbox" style="margin: 8px">{{ error }}</div>
      </div>
    </div>

    <!-- 索引详情弹窗 -->
    <div v-if="detailModalOpen && current" class="modal-mask" @click.self="detailModalOpen = false">
      <div class="modal wide" style="height: 600px; max-height: 90vh">
        <div class="mh" style="position: relative">
          索引详情
          <span class="ms">{{ current.name }} · {{ current.status }} · {{ current.docs }} docs</span>
          <span style="margin-left: auto; display: flex; gap: 4px; align-items: center">
            <div class="menu-wrap">
              <button class="iconbtn" title="更多" @click.stop="menuOpen = !menuOpen"><span class="ic-more"></span></button>
              <div v-if="menuOpen" class="menu" @click.stop>
                <button class="mi" @click="refreshDetail"><span class="ic-refresh"></span>刷新</button>
                <button class="mi" @click="copyName"><span class="ic-copy"></span>复制名称</button>
                <button class="mi" @click="toggleOpen">
                  <span class="ic-power"></span>{{ current.status === "open" ? "关闭索引" : "打开索引" }}
                </button>
                <button class="mi" @click="flushIdx"><span class="ic-flush"></span>Flush</button>
                <button class="mi" @click="forcemergeIdx"><span class="ic-merge"></span>Force Merge</button>
                <button class="mi danger" @click="menuOpen = false; clearTarget = current"><span class="ic-del"></span>清空数据</button>
                <button class="mi danger" @click="menuOpen = false; deleteTarget = current"><span class="ic-del"></span>删除索引</button>
              </div>
            </div>
          </span>
        </div>
        <div class="mb" style="display: flex; flex-direction: column; min-height: 0; overflow: hidden">
          <div class="detailtabs" style="margin-bottom: 8px; align-items: center; flex: none">
            <button class="dtab" :class="{ on: detailTab === 'mappings' }" @click="detailTab = 'mappings'">Mappings</button>
            <button class="dtab" :class="{ on: detailTab === 'settings' }" @click="detailTab = 'settings'">Settings</button>
            <button class="dtab" :class="{ on: detailTab === 'aliases' }" @click="detailTab = 'aliases'">Aliases</button>
            <span style="margin-left: auto; display: flex; gap: 4px; padding-right: 4px">
              <button class="btn mini" @click="setAllDetails(true)">全部展开</button>
              <button class="btn mini" @click="setAllDetails(false)">全部关闭</button>
            </span>
          </div>
          <div ref="detailTreeEl" class="jtree-editor jtree" style="flex: 1; min-height: 0; max-height: none">
            <template v-if="detailTab === 'mappings'">
              <JsonTree v-if="detail && detail.mappings" :value="detail.mappings" root expand-all />
            </template>
            <template v-else-if="detailTab === 'settings'">
              <JsonTree v-if="detail && detail.settings" :value="detail.settings" root expand-all />
            </template>
            <template v-else>
              <JsonTree v-if="detail && !aliasesEmpty" :value="detail.aliases" root expand-all />
              <div v-else class="ms" style="padding: 8px">（该索引无别名）</div>
            </template>
          </div>
          <div class="ms" style="margin-top: 8px">
            {{ current.status }} · {{ current.docs }} docs · {{ current.pri }}p/{{ current.rep }}r · {{ current.size }}
            <template v-if="current.aliases && current.aliases.length"> · alias: {{ current.aliases.join(", ") }}</template>
          </div>
        </div>
        <div class="mf">
          <button class="btn primary" @click="viewData">查看数据</button>
          <button class="btn" @click="detailModalOpen = false">关闭</button>
        </div>
      </div>
    </div>

    <!-- 新建索引 -->
    <div v-if="createOpen" class="modal-mask" @click.self="createOpen = false">
      <div class="modal">
        <div class="mh">＋ 新建索引</div>
        <div class="mb">
          <div class="fieldrow">
            <label>索引名 *</label>
            <input v-model="createForm.name" placeholder="orders-2026.13" />
          </div>
          <div class="fieldrow">
            <label>Settings JSON（可选）</label>
            <textarea v-model="createForm.settings" spellcheck="false"></textarea>
          </div>
          <div class="fieldrow">
            <label>Mappings JSON（可选）</label>
            <textarea v-model="createForm.mappings" spellcheck="false" placeholder='{"properties": {"status": {"type": "keyword"}}}'></textarea>
          </div>
          <div v-if="createErr" class="warnbox" style="margin: 4px 0 0">{{ createErr }}</div>
          <div class="ms" style="margin-top: 6px">留空则使用 ES 默认设置 · 创建后自动跳转到「数据」</div>
        </div>
        <div class="mf">
          <button class="btn" @click="createOpen = false">取消</button>
          <button class="btn primary" @click="submitCreate">创建</button>
        </div>
      </div>
    </div>

    <ConfirmDialog
      :open="!!clearTarget"
      title="清空索引数据"
      danger
      confirm-text="确认清空"
      @cancel="clearTarget = null"
      @confirm="confirmClear"
    >
      <div class="warnbox">将删除索引 <b>{{ clearTarget?.name }}</b> 的全部文档（delete_by_query match_all），不可恢复！</div>
      <div class="ms">索引结构与映射保留；写入审计日志</div>
    </ConfirmDialog>

    <ConfirmDialog
      :open="!!deleteTarget"
      title="删除索引"
      danger
      confirm-text="确认删除"
      @cancel="deleteTarget = null"
      @confirm="confirmDelete"
    >
      <div class="warnbox">此操作将永久删除索引 <b>{{ deleteTarget?.name }}</b> 及其全部 <b>{{ deleteTarget?.docs }}</b> 条文档，不可恢复！</div>
      <div class="ms">确认后调用 DELETE /{{ deleteTarget?.name }} 并写入审计日志</div>
    </ConfirmDialog>

    <!-- 行右键菜单 -->
    <div
      v-if="ctx.open"
      style="position: fixed; inset: 0; z-index: 55"
      @click="ctx.open = false"
      @contextmenu.prevent="ctx.open = false"
    ></div>
    <div v-if="ctx.open && current" class="ctx-menu" :style="{ left: ctx.x + 'px', top: ctx.y + 'px' }">
      <button class="mi" @click="ctxViewDetail"><span class="ic-index"></span>查看详情</button>
      <button class="mi" @click="ctxViewData"><span class="ic-data"></span>查看数据</button>
      <button class="mi" @click="ctxRun(copyName)"><span class="ic-copy"></span>复制名称</button>
      <button class="mi" @click="ctxRun(toggleOpen)">
        <span class="ic-power"></span>{{ current.status === "open" ? "关闭索引" : "打开索引" }}
      </button>
      <button class="mi" @click="ctxRun(flushIdx)"><span class="ic-flush"></span>Flush</button>
      <button class="mi" @click="ctxRun(forcemergeIdx)"><span class="ic-merge"></span>Force Merge</button>
      <button class="mi danger" @click="ctxClear"><span class="ic-del"></span>清空数据</button>
      <button class="mi danger" @click="ctxDelete"><span class="ic-del"></span>删除索引</button>
    </div>

    <!-- click outside closes the more menu -->
    <div v-if="menuOpen" style="position: fixed; inset: 0; z-index: 15" @click="menuOpen = false"></div>
    <div v-if="toast" class="toast">{{ toast }}</div>
  </div>
</template>
