<script setup lang="ts">
import { computed, onMounted, reactive, ref } from "vue";
import { api, errMsg } from "../api";
import {
  buildQuery,
  buildSearchBody,
  FILTER_CONNS,
  FILTER_OPS,
  opNeedsValue,
  type FilterOp,
  type FilterRow,
} from "../dsl";
import { store } from "../store";
import JsonTree from "./JsonTree.vue";
import ConfirmDialog from "./ConfirmDialog.vue";
import ExportDialog from "./ExportDialog.vue";
import UiSelect from "./UiSelect.vue";

const props = defineProps<{ clusterId: string; index: string }>();
const emit = defineEmits<{ (e: "goSearch"): void }>();

const fields = ref<string[]>([]);
const fieldTypes = ref<Record<string, string>>({});
const filters = ref<FilterRow[]>([]);
const sortField = ref("");
const sortDir = ref<"asc" | "desc">("desc");
const pageSize = ref(20);
const pageSizes = [10, 20, 50, 100, 200, 500, 1000, 10000];
const page = ref(0);
const hits = ref<any[]>([]);
const total = ref(0);
const took = ref(0);
const loading = ref(false);
const error = ref("");
const selected = ref<number>(-1);
const menuOpen = ref(false);
const toast = ref("");
const aggsText = ref("");
const aggModalOpen = ref(false);
const aggDraft = ref("");
const aggErr = ref("");
const aggBuildField = ref("");
const aggBuildType = ref("terms");
const aggResult = ref<any>(null);
const aggResultOpen = ref(true);
const AGG_TYPES = ["terms", "avg", "sum", "min", "max", "stats", "cardinality", "date_histogram"];
const connOptions = FILTER_CONNS.map((c) => ({ label: c, value: c }));
const opOptionsList = FILTER_OPS.map((o) => ({ label: o, value: o }));
const fieldOptions = computed(() => fields.value.map((f) => ({ label: f, value: f })));
const sortFieldOptions = computed(() => [
  { label: "请选择", value: "" },
  ...fields.value.map((f) => ({ label: f, value: f })),
]);
const sortDirOptions = [
  { label: "desc", value: "desc" },
  { label: "asc", value: "asc" },
];
const pageSizeOptions = pageSizes.map((s) => ({ label: String(s), value: s }));
const aggTypeOptions = AGG_TYPES.map((t) => ({ label: t, value: t }));

const aggsObj = computed(() => {
  const t = aggsText.value.trim();
  if (!t) return undefined;
  try {
    const v = JSON.parse(t);
    if (v && typeof v === "object" && !Array.isArray(v)) return v;
  } catch {
    // ignore invalid stored value
  }
  return undefined;
});
const aggCount = computed(() => (aggsObj.value ? Object.keys(aggsObj.value).length : 0));

function showToast(msg: string) {
  toast.value = msg;
  window.setTimeout(() => {
    if (toast.value === msg) toast.value = "";
  }, 2500);
}

async function loadMapping() {
  try {
    const detail = await api.indexDetail(props.clusterId, props.index);
    const props_ = detail?.mappings?.properties || {};
    fields.value = Object.keys(props_);
    const types: Record<string, string> = {};
    for (const k of Object.keys(props_)) types[k] = props_[k]?.type || "";
    fieldTypes.value = types;
  } catch (e) {
    error.value = errMsg(e);
  }
}

const columns = computed(() => {
  if (fields.value.length) return fields.value;
  const seen: string[] = [];
  for (const h of hits.value.slice(0, 30)) {
    const src = h._source || {};
    for (const k of Object.keys(src)) {
      if (!seen.includes(k)) seen.push(k);
      if (seen.length >= 12) return seen;
    }
  }
  return seen;
});

function fieldHasData(hit: any, field: string): boolean {
  const v = getVal(hit?._source, field);
  if (v === undefined || v === null) return false;
  if (typeof v === "string") return v.trim() !== "";
  return true;
}

// 当前页中真正有数据的字段（按 mapping 顺序）
const dataCols = computed(() => {
  const sample = hits.value.slice(0, 20);
  if (!sample.length) return [] as string[];
  const set = new Set<string>();
  for (const c of columns.value) {
    if (sample.some((h) => fieldHasData(h, c))) set.add(c);
  }
  return columns.value.filter((c) => set.has(c));
});

// 可见列：未自定义时自动选择当前页有数据的字段（最多 10 列）；自定义后按用户选择
const visibleCols = ref<string[]>([]);
const colsCustomized = ref(false);
const shownCols = computed(() => {
  const cols = columns.value;
  if (colsCustomized.value && visibleCols.value.length) {
    const picked = cols.filter((c) => visibleCols.value.includes(c));
    if (picked.length) return picked;
  }
  if (dataCols.value.length) return dataCols.value.slice(0, 10);
  return cols.slice(0, 10);
});
const tableWidth = computed(() => 160 + shownCols.value.length * 160 + 88);

const colDialogOpen = ref(false);
const colDraft = ref<string[]>([]);
// 列设置中：有数据的字段排前面
const dialogFields = computed(() => {
  const withData = dataCols.value;
  const set = new Set(withData);
  return [...withData, ...columns.value.filter((c) => !set.has(c))];
});
function openColumns() {
  colDraft.value = [...shownCols.value];
  colDialogOpen.value = true;
}
function selectAllCols() {
  colDraft.value = [...columns.value];
}
function clearCols() {
  colDraft.value = [];
}
function resetColumns() {
  colDraft.value = dataCols.value.length ? [...dataCols.value] : columns.value.slice(0, Math.min(10, columns.value.length));
}
function applyColumns() {
  const picked = columns.value.filter((c) => colDraft.value.includes(c));
  if (!picked.length) return;
  visibleCols.value = picked;
  colsCustomized.value = true;
  colDialogOpen.value = false;
}
function autoColumns() {
  colsCustomized.value = false;
  visibleCols.value = [];
  colDialogOpen.value = false;
}

function currentBody() {
  return buildSearchBody(
    filters.value,
    fieldTypes.value,
    sortField.value,
    sortDir.value,
    page.value * pageSize.value,
    pageSize.value,
    aggsObj.value
  );
}

function defaultAggTemplate() {
  const field =
    fields.value.find((f) => fieldTypes.value[f] === "keyword") ||
    fields.value.find((f) => fieldTypes.value[f] === "long" || fieldTypes.value[f] === "integer") ||
    fields.value[0] ||
    "field";
  return JSON.stringify({ [`by_${field}`]: { terms: { field, size: 10 } } }, null, 2);
}

function openAggModal() {
  aggErr.value = "";
  aggDraft.value = aggsText.value || defaultAggTemplate();
  if (!aggBuildField.value || !fields.value.includes(aggBuildField.value)) {
    aggBuildField.value =
      fields.value.find((f) => fieldTypes.value[f] === "keyword") || fields.value[0] || "";
  }
  aggModalOpen.value = true;
}

function formatAggDraft() {
  const t = aggDraft.value.trim();
  if (!t) {
    aggErr.value = "";
    return;
  }
  try {
    const v = JSON.parse(t);
    if (!v || typeof v !== "object" || Array.isArray(v)) throw new Error("聚合必须是 JSON 对象");
    aggDraft.value = JSON.stringify(v, null, 2);
    aggErr.value = "";
  } catch (e) {
    aggErr.value = errMsg(e);
  }
}

function addAggTemplate() {
  const fld = aggBuildField.value || fields.value[0] || "";
  if (!fld) {
    aggErr.value = "没有可用字段";
    return;
  }
  let obj: Record<string, any> = {};
  const cur = aggDraft.value.trim();
  if (cur) {
    try {
      const parsed = JSON.parse(cur);
      if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) throw new Error("聚合必须是 JSON 对象");
      obj = parsed;
    } catch (e) {
      aggErr.value = `当前 JSON 无效: ${errMsg(e)}`;
      return;
    }
  }
  const t = aggBuildType.value;
  const prefix = t === "date_histogram" ? "hist" : t === "cardinality" ? "card" : t;
  let name = `${prefix}_${fld}`;
  let n = 2;
  while (name in obj) name = `${prefix}_${fld}_${n++}`;
  if (t === "terms") obj[name] = { terms: { field: fld, size: 10 } };
  else if (t === "stats") obj[name] = { stats: { field: fld } };
  else if (t === "cardinality") obj[name] = { cardinality: { field: fld } };
  else if (t === "date_histogram") obj[name] = { date_histogram: { field: fld, calendar_interval: "day" } };
  else obj[name] = { [t]: { field: fld } };
  aggDraft.value = JSON.stringify(obj, null, 2);
  aggErr.value = "";
}

function applyAggs() {
  const text = aggDraft.value.trim();
  aggErr.value = "";
  if (!text) {
    aggsText.value = "";
    aggModalOpen.value = false;
    aggResult.value = null;
    search(true);
    return;
  }
  try {
    const v = JSON.parse(text);
    if (!v || typeof v !== "object" || Array.isArray(v)) throw new Error("聚合必须是 JSON 对象");
    aggsText.value = JSON.stringify(v, null, 2);
    aggModalOpen.value = false;
    aggResult.value = null;
    search(true);
  } catch (e) {
    aggErr.value = errMsg(e);
  }
}

async function search(resetPage = false) {
  if (resetPage) page.value = 0;
  loading.value = true;
  error.value = "";
  try {
    const res = await api.search(props.clusterId, props.index, currentBody());
    const b = res.body;
    const t = b?.hits?.total;
    total.value = typeof t === "number" ? t : Number(t?.value || 0);
    took.value = Number(b?.took ?? res.tookMs ?? 0);
    hits.value = b?.hits?.hits || [];
    aggResult.value = b?.aggregations ? { ...b.aggregations } : null;
    if (aggResult.value) aggResultOpen.value = true;
    selected.value = -1;
  } catch (e) {
    error.value = errMsg(e);
    hits.value = [];
    total.value = 0;
    aggResult.value = null;
  } finally {
    loading.value = false;
  }
}

onMounted(async () => {
  await loadMapping();
  await search();
});

const pages = computed(() => Math.max(1, Math.ceil(total.value / pageSize.value)));
function goPage(p: number) {
  const np = Math.min(Math.max(0, p), pages.value - 1);
  if (np === page.value) return;
  page.value = np;
  search();
}

function addFilter() {
  filters.value.push({ conn: "AND", field: fields.value[0] || "", op: "=", value: "" });
}
function removeFilter(i: number) {
  filters.value.splice(i, 1);
  search(true);
}
function onSizeChange() {
  search(true);
}
function onSizePick(v: any) {
  pageSize.value = Number(v);
  onSizeChange();
}

function getVal(src: any, field: string): any {
  if (src == null) return undefined;
  if (Object.prototype.hasOwnProperty.call(src, field)) return src[field];
  let cur = src;
  for (const p of field.split(".")) {
    if (cur && typeof cur === "object" && p in cur) cur = cur[p];
    else return undefined;
  }
  return cur;
}
function cellText(v: any): string {
  if (v === undefined || v === null) return "";
  if (typeof v === "string") return v;
  if (typeof v === "number" || typeof v === "boolean") return String(v);
  return JSON.stringify(v);
}
function displayCell(v: any): string {
  const s = cellText(v);
  if (s.length > 200) return `${s.slice(0, 200)}…(${s.length}字)`;
  return s;
}

// doc view
const viewDoc = ref<any>(null);
function openView(hit: any) {
  viewDoc.value = hit;
}
async function copyDocJson() {
  if (!viewDoc.value) return;
  await api.copyText(JSON.stringify(viewDoc.value._source, null, 2));
  showToast("已复制 JSON");
}

// doc edit
const editDoc = ref<{ id: string; text: string; err: string } | null>(null);
function openEdit(hit: any) {
  editDoc.value = { id: hit._id, text: JSON.stringify(hit._source, null, 2), err: "" };
}
function onEditInput() {
  if (!editDoc.value) return;
  try {
    JSON.parse(editDoc.value.text);
    editDoc.value.err = "";
  } catch (e) {
    editDoc.value.err = `JSON 语法错误: ${errMsg(e)}`;
  }
}
async function saveEdit() {
  if (!editDoc.value) return;
  let parsed: any;
  try {
    parsed = JSON.parse(editDoc.value.text);
  } catch (e) {
    editDoc.value.err = `JSON 语法错误: ${errMsg(e)}`;
    return;
  }
  try {
    await api.saveDoc(props.clusterId, props.index, editDoc.value.id, parsed);
    editDoc.value = null;
    showToast("已保存");
    await search();
  } catch (e) {
    if (editDoc.value) editDoc.value.err = errMsg(e);
  }
}

// doc delete
const delDoc = ref<any>(null);
async function confirmDeleteDoc() {
  if (!delDoc.value) return;
  const id = delDoc.value._id;
  delDoc.value = null;
  try {
    await api.deleteDoc(props.clusterId, props.index, id);
    showToast(`已删除文档 ${id}`);
    await search();
  } catch (e) {
    showToast(errMsg(e));
  }
}

// more menu
const exportOpen = ref(false);
async function copyConditions() {
  menuOpen.value = false;
  const body = buildSearchBody(filters.value, fieldTypes.value, sortField.value, sortDir.value, 0, pageSize.value, aggsObj.value);
  await api.copyText(
    JSON.stringify(
      { query: body.query, ...(body.sort ? { sort: body.sort } : {}), ...(body.aggs ? { aggs: body.aggs } : {}) },
      null,
      2
    )
  );
  showToast("已复制查询条件");
}
async function openInSearch() {
  menuOpen.value = false;
  const body = buildSearchBody(filters.value, fieldTypes.value, sortField.value, sortDir.value, 0, pageSize.value, aggsObj.value);
  store.searchRequest = { path: `${props.index}/_search`, body: JSON.stringify(body, null, 2) };
  emit("goSearch");
}

const exportFields = computed(() => ["_id", ...columns.value]);
const exportQueryBody = computed(() => {
  const body = buildSearchBody(filters.value, fieldTypes.value, sortField.value, sortDir.value, 0, pageSize.value);
  const q: any = { query: body.query };
  if (body.sort) q.sort = body.sort;
  return q;
});

</script>

<template>
  <div class="page flush">
    <div v-for="(f, i) in filters" :key="i" class="filterrow">
      <div class="sel" style="width: 86px" title="连接条件">
        <UiSelect v-model="f.conn" :options="connOptions" />
        <span class="arrow"></span>
      </div>
      <div class="sel" style="width: 150px">
        <UiSelect v-model="f.field" :options="fieldOptions" />
        <span class="arrow"></span>
      </div>
      <div class="sel" style="width: 124px">
        <UiSelect v-model="f.op" :options="opOptionsList" />
        <span class="arrow"></span>
      </div>
      <div class="inp" style="flex: 1">
        <input
          v-model="f.value"
          :disabled="!opNeedsValue(f.op)"
          :placeholder="opNeedsValue(f.op) ? '' : '(not required for exists / not exists)'"
          @keyup.enter="search(true)"
        />
      </div>
      <button class="rm" title="remove" @click="removeFilter(i)"><span class="ic-x"></span></button>
    </div>

    <div class="btnrow">
      <span style="flex: 1"></span>
      <div class="sel" style="width: 140px">
        <UiSelect v-model="sortField" :options="sortFieldOptions" @change="search(true)" />
        <span class="arrow"></span>
      </div>
      <div class="sel" style="width: 80px">
        <UiSelect v-model="sortDir" :options="sortDirOptions" @change="search(true)" />
        <span class="arrow"></span>
      </div>
      <button class="btn ghost aggbtn" :class="{ aggOn: aggCount > 0 }" @click="openAggModal">
        聚合{{ aggCount ? ` (${aggCount})` : "" }}
      </button>
      <button class="btn ghost" @click="addFilter">＋ 筛选</button>
      <button class="btn primary" :disabled="loading" @click="search(true)">{{ loading ? "查询中…" : "查询" }}</button>
      <div class="menu-wrap">
        <button class="iconbtn" title="更多" @click.stop="menuOpen = !menuOpen"><span class="ic-more"></span></button>
        <div v-if="menuOpen" class="menu" @click.stop>
          <button class="mi" @click="menuOpen = false; openColumns()"><span class="ic-columns"></span>列设置</button>
          <button class="mi" @click="menuOpen = false; exportOpen = true"><span class="ic-export"></span>导出 Excel…</button>
          <button class="mi" @click="copyConditions"><span class="ic-copy"></span>复制条件</button>
          <button class="mi" @click="openInSearch"><span class="ic-search"></span>在搜索中打开</button>
        </div>
      </div>
    </div>

    <div v-if="aggCount > 0 && aggResult" class="agg-box">
      <div class="agg-head" @click="aggResultOpen = !aggResultOpen">
        <span>{{ aggResultOpen ? "▾" : "▸" }}</span>
        <span>聚合结果</span>
        <span class="ms">{{ aggCount }} 个聚合</span>
        <button class="iconbtn" style="margin-left: auto" title="关闭聚合结果" @click.stop="aggResult = null">
          <span class="ic-x"></span>
        </button>
      </div>
      <div v-show="aggResultOpen" class="agg-body jtree">
        <JsonTree :value="aggResult" root expand-all />
      </div>
    </div>

    <div v-if="error" class="dsl-err"><span class="errpill">ERROR</span><span>{{ error }}</span></div>

    <div class="tbl-wrap">
      <div v-if="!hits.length && !loading" class="empty-state" style="height: 100%">
        <svg width="34" height="34" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.4">
          <path d="M4 5.5A1.5 1.5 0 0 1 5.5 4h13A1.5 1.5 0 0 1 20 5.5v13a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 18.5z" />
          <path d="M8 10h8M8 13.5h5" />
        </svg>
        <div class="tt">没有匹配的文档</div>
        <div class="ms">调整筛选条件后重新查询</div>
      </div>
      <table v-else class="table" :style="{ width: tableWidth + 'px', minWidth: '100%' }">
        <thead>
          <tr>
            <th style="width: 160px">_id</th>
            <th v-for="c in shownCols" :key="c" style="width: 160px" :title="c">{{ c }}</th>
            <th style="width: 88px">操作</th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="(h, i) in hits"
            :key="h._id + i"
            :class="{ rs: i === selected }"
            @click="selected = i"
            @dblclick="openView(h)"
          >
            <td class="idc" :title="h._id">{{ h._id }}</td>
            <td v-for="c in shownCols" :key="c" :title="cellText(getVal(h._source, c))">
              {{ displayCell(getVal(h._source, c)) }}
            </td>
            <td>
              <span class="actions">
                <button class="iconbtn" title="编辑" @click.stop="openEdit(h)"><span class="ic-edit"></span></button>
                <button class="iconbtn danger" title="删除" @click.stop="delDoc = h"><span class="ic-del"></span></button>
              </span>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <div class="footerbar">
      <span class="stats">
        total <b>{{ total }}</b> · took <b>{{ took }}ms</b> · 显示
        <b>{{ total === 0 ? "0" : `${page * pageSize + 1}-${page * pageSize + hits.length}` }}</b>（显示 {{ shownCols.length }} / {{ columns.length }} 列）
      </span>
      <span class="pager">
        每页
        <div class="sel" style="width: 78px">
          <UiSelect :model-value="pageSize" :options="pageSizeOptions" @update:model-value="onSizePick" />
          <span class="arrow"></span>
        </div>
        <span class="pg" :class="{ dis: page <= 0 }" @click="page > 0 && goPage(page - 1)">‹</span>
        <span>第 <b>{{ page + 1 }}</b> 页 / 共 <b>{{ pages }}</b> 页</span>
        <span class="pg" :class="{ dis: page >= pages - 1 }" @click="page < pages - 1 && goPage(page + 1)">›</span>
      </span>
    </div>

    <!-- 文档查看 -->
    <div v-if="viewDoc" class="modal-mask" @click.self="viewDoc = null">
      <div class="modal wide">
        <div class="mh">文档详情 <span class="ms">{{ index }} / {{ viewDoc._id }} · _score {{ viewDoc._score }}</span></div>
        <div class="mb">
          <div class="jtree-editor jtree">
            <JsonTree :value="viewDoc._source" root />
          </div>
        </div>
        <div class="mf">
          <button class="btn" @click="copyDocJson">复制 JSON</button>
          <button class="btn primary" @click="viewDoc = null">关闭</button>
        </div>
      </div>
    </div>

    <!-- 文档编辑 -->
    <div v-if="editDoc" class="modal-mask" @click.self="editDoc = null">
      <div class="modal wide">
        <div class="mh">编辑文档 <span class="ms">{{ index }} / {{ editDoc.id }}</span></div>
        <div class="mb">
          <textarea
            v-model="editDoc.text"
            class="edit-area"
            :style="{ borderColor: editDoc.err ? 'var(--red)' : 'var(--border)' }"
            spellcheck="false"
            @input="onEditInput"
          ></textarea>
          <div v-if="editDoc.err" class="err" style="font-size: var(--fs-base); color: var(--red); margin-top: 6px">{{ editDoc.err }}</div>
          <div class="ms" style="margin-top: 6px">保存时调用 PUT /{{ index }}/_doc/{{ editDoc.id }}，成功后刷新当前页</div>
        </div>
        <div class="mf">
          <button class="btn" @click="editDoc = null">取消</button>
          <button class="btn primary" :disabled="!!editDoc.err" @click="saveEdit">保存</button>
        </div>
      </div>
    </div>

    <ConfirmDialog
      :open="!!delDoc"
      title="删除文档"
      danger
      confirm-text="确认删除"
      @cancel="delDoc = null"
      @confirm="confirmDeleteDoc"
    >
      <div class="warnbox">确认删除文档 <b>{{ delDoc?._id }}</b>（{{ index }}）？删除后不可恢复。</div>
      <div class="ms">确认后调用 DELETE /{{ index }}/_doc/{{ delDoc?._id }} 并刷新当前页</div>
    </ConfirmDialog>

    <ExportDialog
      v-if="exportOpen"
      :cluster-id="clusterId"
      :index="index"
      :fields="exportFields"
      :query-body="exportQueryBody"
      :from="page * pageSize"
      :size="pageSize"
      :total="total"
      @close="exportOpen = false"
    />

    <!-- 聚合 -->
    <div v-if="aggModalOpen" class="modal-mask" @click.self="aggModalOpen = false">
      <div class="modal wide">
        <div class="mh">聚合 Aggregations <span class="ms">{{ index }} · {{ aggDraft.trim() ? "JSON" : "空" }}</span></div>
        <div class="mb">
          <div style="display: flex; gap: 6px; align-items: center; margin-bottom: 8px">
            <div class="sel" style="flex: 1">
              <UiSelect v-model="aggBuildField" :options="fieldOptions" />
              <span class="arrow"></span>
            </div>
            <div class="sel" style="width: 150px">
              <UiSelect v-model="aggBuildType" :options="aggTypeOptions" />
              <span class="arrow"></span>
            </div>
            <button class="btn" @click="addAggTemplate">＋ 添加聚合</button>
          </div>
          <textarea
            v-model="aggDraft"
            class="edit-area"
            style="height: 220px"
            spellcheck="false"
            placeholder='如：{"by_status":{"terms":{"field":"status","size":10}}}'
            @input="aggErr = ''"
          ></textarea>
          <div v-if="aggErr" class="err" style="font-size: var(--fs-base); color: var(--red); margin-top: 6px">{{ aggErr }}</div>
        </div>
        <div class="mf">
          <button class="btn" style="margin-right: auto" @click="aggDraft = ''; aggErr = ''">清空</button>
          <button class="btn" @click="formatAggDraft">格式化</button>
          <button class="btn" @click="aggModalOpen = false">取消</button>
          <button class="btn primary" @click="applyAggs">应用</button>
        </div>
      </div>
    </div>

    <!-- 列设置 -->
    <div v-if="colDialogOpen" class="modal-mask" @click.self="colDialogOpen = false">
      <div class="modal wide">
        <div class="mh">
          列设置
          <span class="ms">{{ index }} · 已选 {{ colDraft.length }} / {{ columns.length }}</span>
        </div>
        <div class="mb">
          <div class="fgrid" style="max-height: 260px">
            <label v-for="c in dialogFields" :key="c" class="fcheck" :title="c">
              <input v-model="colDraft" type="checkbox" :value="c" />
              <span>{{ c }}</span>
              <small v-if="!dataCols.includes(c)">空</small>
            </label>
          </div>
          <div class="ms" style="margin-top: 8px">
            自动模式仅显示当前页有数据的字段（最多 10 列，标「空」表示当前页无值）；每列固定宽度，超出可横向滚动
          </div>
        </div>
        <div class="mf">
          <span style="display: flex; gap: 8px; margin-right: auto; align-items: center; flex-wrap: wrap">
            <button class="btn" @click="selectAllCols">全选</button>
            <button class="btn" @click="clearCols">清空</button>
            <button class="btn" @click="resetColumns">有数据的列</button>
            <button class="btn ghost" @click="autoColumns">自动</button>
          </span>
          <button class="btn" @click="colDialogOpen = false">取消</button>
          <button class="btn primary" :disabled="!colDraft.length" @click="applyColumns">应用</button>
        </div>
      </div>
    </div>

    <div v-if="menuOpen" style="position: fixed; inset: 0; z-index: 15" @click="menuOpen = false"></div>
    <div v-if="toast" class="toast">{{ toast }}</div>
  </div>
</template>

<style scoped>
.edit-area {
  width: 100%;
  height: 260px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--panel);
  color: var(--text);
  font-family: Consolas, monospace;
  font-size: var(--fs-base);
  line-height: 1.5;
  padding: 8px 10px;
  resize: vertical;
  outline: none;
}
.aggbtn.aggOn {
  color: var(--accent);
  background: var(--accent-soft);
}
.agg-box {
  flex: none;
  border-bottom: 1px solid var(--line);
  background: var(--surface);
}
.agg-head {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding: 0 8px;
  background: var(--panel);
  border-bottom: 1px solid var(--line);
  font-size: var(--fs-base);
  font-weight: 600;
  cursor: pointer;
  user-select: none;
}
.agg-body {
  max-height: 220px;
  overflow: auto;
  padding: 6px 8px;
}
</style>
