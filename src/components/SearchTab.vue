<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { api, errMsg, type AiModelInfo } from "../api";
import { extractAiSearchBody } from "../dsl";
import { store } from "../store";
import JsonTree from "./JsonTree.vue";
import UiSelect from "./UiSelect.vue";
import ConfirmDialog from "./ConfirmDialog.vue";

const props = defineProps<{ clusterId: string }>();

const methods = ["POST", "GET", "PUT", "DELETE", "PATCH", "HEAD", "OPTIONS"];
const methodOptions = methods.map((m) => ({ label: m, value: m }));
const defaultBody = '{\n  "query": {\n    "match_all": {}\n  }\n}';
const method = ref("POST");
const path = ref("");
const bodyText = ref(defaultBody);
const resp = ref<any>(null);
const status = ref<number | null>(null);
const tookMs = ref<number | null>(null);
const error = ref("");
const formatError = ref("");
const loading = ref(false);
const respView = ref<"json" | "table">(localStorage.getItem("esh.respView") === "table" ? "table" : "json");
const respCopied = ref(false);

async function copyRespJson() {
  if (resp.value === null) return;
  try {
    await api.copyText(JSON.stringify(resp.value, null, 2));
    respCopied.value = true;
    window.setTimeout(() => {
      respCopied.value = false;
    }, 1500);
  } catch (e) {
    error.value = errMsg(e);
  }
}

function setRespView(v: "json" | "table") {
  respView.value = v;
  localStorage.setItem("esh.respView", v);
}

function respCellText(v: any): string {
  if (v === undefined || v === null) return "";
  if (typeof v === "string") return v;
  if (typeof v === "number" || typeof v === "boolean") return String(v);
  return JSON.stringify(v);
}

interface RespTableData {
  kind: "hits" | "rows" | "kv";
  columns: string[];
  rows: Record<string, any>[];
}
const respTable = computed<RespTableData>(() => {
  const v = resp.value;
  if (v === null || v === undefined) return { kind: "kv", columns: [], rows: [] };
  if (v && typeof v === "object" && !Array.isArray(v) && Array.isArray((v as any).hits?.hits)) {
    const hits = (v as any).hits.hits as any[];
    const keys: string[] = [];
    const seen = new Set<string>();
    for (const h of hits.slice(0, 50)) {
      const src = h?._source;
      if (src && typeof src === "object" && !Array.isArray(src)) {
        for (const k of Object.keys(src)) {
          if (!seen.has(k) && keys.length < 40) {
            seen.add(k);
            keys.push(k);
          }
        }
      }
    }
    const columns = ["_id", ...keys];
    const rows = hits.map((h) => {
      const r: Record<string, any> = { _id: h?._id };
      for (const k of keys) r[k] = h?._source ? h._source[k] : undefined;
      return r;
    });
    if (!hits.length) {
      const aggs = (v as any).aggregations;
      if (aggs && typeof aggs === "object" && Object.keys(aggs).length) {
        const entries = Object.entries(aggs as Record<string, any>);
        const bucket = entries.find(([, a]) => a && Array.isArray(a.buckets));
        if (bucket) {
          const a = bucket[1] as any;
          const rows = (a.buckets as any[]).map((b) => {
            const r: Record<string, any> = {};
            for (const [k, val] of Object.entries(b)) {
              if (val && typeof val === "object" && !Array.isArray(val)) {
                if (Array.isArray((val as any).buckets)) r[k] = `${(val as any).buckets.length} buckets`;
                else if ("value" in (val as any)) r[k] = (val as any).value;
                else r[k] = JSON.stringify(val);
              } else r[k] = val;
            }
            return r;
          });
          const columns: string[] = [];
          const seen2 = new Set<string>();
          for (const row of rows.slice(0, 50)) {
            for (const k of Object.keys(row)) {
              if (!seen2.has(k)) {
                seen2.add(k);
                columns.push(k);
              }
            }
          }
          return { kind: "rows", columns, rows };
        }
        return {
          kind: "kv",
          columns: ["聚合", "值"],
          rows: entries.map(([k, val]) => ({ 聚合: k, 值: val })),
        };
      }
    }
    return { kind: "hits", columns, rows };
  }
  if (Array.isArray(v)) {
    const keys: string[] = [];
    const seen = new Set<string>();
    for (const item of v.slice(0, 50)) {
      if (item && typeof item === "object" && !Array.isArray(item)) {
        for (const k of Object.keys(item)) {
          if (!seen.has(k) && keys.length < 40) {
            seen.add(k);
            keys.push(k);
          }
        }
      }
    }
    if (keys.length) {
      const rows = v.map((item: any) => {
        const r: Record<string, any> = {};
        for (const k of keys) r[k] = item && typeof item === "object" ? item[k] : undefined;
        return r;
      });
      return { kind: "rows", columns: keys, rows };
    }
    return {
      kind: "kv",
      columns: ["#", "值"],
      rows: v.map((x, i) => ({ "#": i, 值: x })),
    };
  }
  if (typeof v === "object") {
    return {
      kind: "kv",
      columns: ["字段", "值"],
      rows: Object.entries(v as Record<string, any>).map(([k, val]) => ({ 字段: k, 值: val })),
    };
  }
  return { kind: "kv", columns: ["值"], rows: [{ 值: v }] };
});
const respTableWidth = computed(() => {
  const t = respTable.value;
  if (!t.columns.length) return 0;
  if (t.kind === "kv" && t.columns.length === 1) return 520;
  return t.columns.reduce((sum, _c, i) => sum + (t.kind === "kv" ? (i === 0 ? 200 : 440) : 160), 0);
});

// ---------- 搜索历史 / 上次请求 ----------
interface SearchHistEntry {
  method: string;
  path: string;
  body: string;
  at: number;
}
interface SearchStore {
  last?: { method: string; path: string; body: string };
  history?: SearchHistEntry[];
}
const history = ref<SearchHistEntry[]>([]);
const historyOpen = ref(false);
const histKey = computed(() => `esh.search.${props.clusterId}.v1`);

function readSearchStore(): SearchStore {
  try {
    const raw = localStorage.getItem(histKey.value);
    if (!raw) return {};
    const v = JSON.parse(raw);
    return v && typeof v === "object" ? v : {};
  } catch {
    return {};
  }
}
function writeSearchStore(st: SearchStore) {
  try {
    localStorage.setItem(histKey.value, JSON.stringify(st));
  } catch {
    // ignore quota errors
  }
}
function saveDraft() {
  const st = readSearchStore();
  st.last = { method: method.value, path: path.value, body: bodyText.value.slice(0, 200000) };
  writeSearchStore(st);
}
function recordHistory() {
  const p = path.value.trim();
  if (!p) return;
  const st = readSearchStore();
  st.last = { method: method.value, path: path.value, body: bodyText.value.slice(0, 200000) };
  const entry: SearchHistEntry = {
    method: method.value,
    path: p,
    body: bodyText.value.slice(0, 200000),
    at: Date.now(),
  };
  const prev = Array.isArray(st.history) ? st.history : [];
  st.history = [
    entry,
    ...prev.filter((h) => !(h.method === entry.method && h.path === entry.path && h.body === entry.body)),
  ].slice(0, 30);
  writeSearchStore(st);
  history.value = st.history;
}
function loadHistEntry(h: SearchHistEntry) {
  method.value = h.method;
  path.value = h.path;
  bodyText.value = h.body;
  formatError.value = "";
  historyOpen.value = false;
}
function clearHistory() {
  const st = readSearchStore();
  st.history = [];
  writeSearchStore(st);
  history.value = [];
}
function formatHistTime(at: number) {
  const d = new Date(at);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}
let draftTimer: number | undefined;
function flushDraft() {
  if (draftTimer) {
    clearTimeout(draftTimer);
    draftTimer = undefined;
    saveDraft();
  }
}
watch([method, path, bodyText], () => {
  if (draftTimer) clearTimeout(draftTimer);
  draftTimer = window.setTimeout(() => {
    draftTimer = undefined;
    saveDraft();
  }, 400);
});

function onEditorKey(e: KeyboardEvent) {
  if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "f") {
    e.preventDefault();
    formatJson();
  }
}

function formatJson() {
  const text = bodyText.value.trim();
  if (!text) {
    formatError.value = "";
    return;
  }
  try {
    const parsed = JSON.parse(text);
    bodyText.value = JSON.stringify(parsed, null, 2);
    formatError.value = "";
  } catch (e) {
    formatError.value = `JSON 语法错误: ${errMsg(e)}`;
  }
}

interface ExampleItem {
  title: string;
  method: string;
  path: string;
  body?: string;
  danger?: boolean;
}
interface ExampleGroup {
  label: string;
  items: ExampleItem[];
}
const exampleGroups: ExampleGroup[] = [
  {
    label: "集群",
    items: [
      { title: "集群健康", method: "GET", path: "_cluster/health", body: "" },
      { title: "分片分配级别健康", method: "GET", path: "_cluster/health?level=indices", body: "" },
      { title: "集群状态统计", method: "GET", path: "_cluster/stats", body: "" },
      { title: "节点概览", method: "GET", path: "_cat/nodes?format=json&h=name,ip,heap.percent,ram.percent,cpu,role,master", body: "" },
      { title: "节点统计", method: "GET", path: "_nodes/stats", body: "" },
      { title: "主节点", method: "GET", path: "_cat/master", body: "" },
    ],
  },
  {
    label: "索引",
    items: [
      { title: "索引列表", method: "GET", path: "_cat/indices?format=json&h=index,health,status,pri,rep,docs.count,store.size", body: "" },
      { title: "创建索引", method: "PUT", path: "my-index", body: JSON.stringify({
          settings: { number_of_shards: 1, number_of_replicas: 1 },
          mappings: { properties: { name: { type: "keyword" }, amount: { type: "double" }, created_at: { type: "date" } } },
        }, null, 2) },
      { title: "索引映射", method: "GET", path: "my-index/_mapping", body: "" },
      { title: "索引设置", method: "GET", path: "my-index/_settings", body: "" },
      { title: "索引别名", method: "GET", path: "_cat/aliases?format=json", body: "" },
      { title: "关闭索引", method: "POST", path: "my-index/_close", body: "" },
      { title: "打开索引", method: "POST", path: "my-index/_open", body: "" },
      { title: "刷新索引", method: "POST", path: "my-index/_flush", body: "" },
      { title: "强制合并", method: "POST", path: "my-index/_forcemerge", body: "" },
      { title: "删除索引", method: "DELETE", path: "my-index", body: "", danger: true },
    ],
  },
  {
    label: "搜索",
    items: [
      { title: "match_all 全量", method: "POST", path: "my-index/_search", body: JSON.stringify({ query: { match_all: {} }, from: 0, size: 20 }, null, 2) },
      { title: "term 精确匹配", method: "POST", path: "my-index/_search", body: JSON.stringify({ query: { term: { status: "paid" } }, size: 20 }, null, 2) },
      { title: "terms 多值匹配", method: "POST", path: "my-index/_search", body: JSON.stringify({ query: { terms: { status: ["paid", "open"] } }, size: 20 }, null, 2) },
      { title: "match 全文匹配", method: "POST", path: "my-index/_search", body: JSON.stringify({ query: { match: { name: "张三" } }, size: 20 }, null, 2) },
      { title: "multi_match 多字段", method: "POST", path: "my-index/_search", body: JSON.stringify({ query: { multi_match: { query: "张三", fields: ["name", "remark"] } }, size: 20 }, null, 2) },
      { title: "wildcard 通配", method: "POST", path: "my-index/_search", body: JSON.stringify({ query: { wildcard: { order_no: { value: "SO-2026*" } } }, size: 20 }, null, 2) },
      { title: "prefix 前缀", method: "POST", path: "my-index/_search", body: JSON.stringify({ query: { prefix: { order_no: "SO-" } }, size: 20 }, null, 2) },
      { title: "range 时间范围", method: "POST", path: "my-index/_search", body: JSON.stringify({ query: { range: { created_at: { gte: "now-7d", lt: "now" } } }, size: 20 }, null, 2) },
      { title: "exists 字段存在", method: "POST", path: "my-index/_search", body: JSON.stringify({ query: { exists: { field: "remark" } }, size: 20 }, null, 2) },
      { title: "ids 按文档ID", method: "POST", path: "my-index/_search", body: JSON.stringify({ query: { ids: { values: ["1", "2"] } }, size: 20 }, null, 2) },
      { title: "bool 组合条件", method: "POST", path: "my-index/_search", body: JSON.stringify({
          query: {
            bool: {
              must: [{ term: { status: "paid" } }],
              must_not: [{ term: { deleted: true } }],
              should: [{ match: { remark: "退款" } }],
            },
          },
          size: 20,
        }, null, 2) },
      { title: "分页 + 排序", method: "POST", path: "my-index/_search", body: JSON.stringify({ query: { match_all: {} }, from: 0, size: 20, sort: [{ created_at: { order: "desc" } }] }, null, 2) },
      { title: "_source 字段过滤", method: "POST", path: "my-index/_search", body: JSON.stringify({ query: { match_all: {} }, _source: ["name", "status"], size: 20 }, null, 2) },
      { title: "count 计数", method: "POST", path: "my-index/_count", body: JSON.stringify({ query: { match_all: {} } }, null, 2) },
    ],
  },
  {
    label: "聚合",
    items: [
      { title: "terms 分组计数", method: "POST", path: "my-index/_search", body: JSON.stringify({ query: { match_all: {} }, size: 0, aggs: { by_status: { terms: { field: "status", size: 10 } } } }, null, 2) },
      { title: "stats 数值统计", method: "POST", path: "my-index/_search", body: JSON.stringify({ query: { match_all: {} }, size: 0, aggs: { amount_stats: { stats: { field: "amount" } } } }, null, 2) },
      { title: "日期直方图 + 平均值", method: "POST", path: "my-index/_search", body: JSON.stringify({
          query: { match_all: {} },
          size: 0,
          aggs: { by_day: { date_histogram: { field: "created_at", calendar_interval: "day" }, aggs: { avg_amount: { avg: { field: "amount" } } } } },
        }, null, 2) },
      { title: "cardinality 去重计数", method: "POST", path: "my-index/_search", body: JSON.stringify({ query: { match_all: {} }, size: 0, aggs: { unique_users: { cardinality: { field: "user_id" } } } }, null, 2) },
      { title: "top 分组求和排序", method: "POST", path: "my-index/_search", body: JSON.stringify({
          query: { match_all: {} },
          size: 0,
          aggs: { top_users: { terms: { field: "user_id", size: 5, order: { total_amount: "desc" } }, aggs: { total_amount: { sum: { field: "amount" } } } } },
        }, null, 2) },
    ],
  },
  {
    label: "文档",
    items: [
      { title: "按 ID 取文档", method: "GET", path: "my-index/_doc/1", body: "" },
      { title: "批量 mget", method: "POST", path: "_mget", body: JSON.stringify({ docs: [{ _index: "my-index", _id: "1" }, { _index: "my-index", _id: "2" }] }, null, 2) },
      { title: "新增/覆盖文档", method: "PUT", path: "my-index/_doc/1", body: JSON.stringify({ name: "张三", status: "paid" }, null, 2) },
      { title: "部分更新", method: "POST", path: "my-index/_update/1", body: JSON.stringify({ doc: { status: "paid" } }, null, 2) },
      { title: "bulk 批量写入", method: "POST", path: "_bulk", body: '{"index":{"_index":"my-index","_id":"1"}}\n{"name":"张三","status":"paid"}\n{"delete":{"_index":"my-index","_id":"2"}}\n' },
      { title: "delete_by_query", method: "POST", path: "my-index/_delete_by_query", body: JSON.stringify({ query: { match_all: {} } }, null, 2), danger: true },
      { title: "删除文档", method: "DELETE", path: "my-index/_doc/1", body: "", danger: true },
    ],
  },
];
const examplesOpen = ref(false);
function useExample(e: ExampleItem) {
  method.value = e.method;
  path.value = e.path;
  bodyText.value = e.body ?? "";
  formatError.value = "";
  examplesOpen.value = false;
}

function noBody() {
  const m = method.value.toUpperCase();
  return m === "GET" || m === "HEAD" || m === "OPTIONS";
}

async function execute() {
  const p = path.value.trim();
  if (!p) {
    error.value = "路径不能为空";
    return;
  }
  recordHistory();
  loading.value = true;
  error.value = "";
  try {
    const bodyArg = noBody() ? null : bodyText.value;
    const r = await api.rawRequest(props.clusterId, method.value, p, bodyArg);
    resp.value = r.body;
    status.value = r.status;
    tookMs.value = r.tookMs;
  } catch (e) {
    error.value = errMsg(e);
    resp.value = null;
    status.value = null;
    tookMs.value = null;
  } finally {
    loading.value = false;
  }
}

function clearAll() {
  method.value = "POST";
  path.value = "";
  bodyText.value = defaultBody;
  formatError.value = "";
  resp.value = null;
  status.value = null;
  tookMs.value = null;
  error.value = "";
}

function useChip(c: { m: string; p: string }) {
  method.value = c.m;
  path.value = c.p;
  execute();
}

// ---------- AI 查询助手 ----------
interface AiMsg {
  role: "user" | "assistant";
  content: string;
  index?: string;
}
interface AiSession {
  id: string;
  title: string;
  createdAt: number;
  updatedAt: number;
  messages: AiMsg[];
}
const aiOpen = ref(localStorage.getItem("esh.aiOpen") !== "0");
const aiSessions = ref<AiSession[]>([]);
const aiSessionId = ref("");
const activeSession = computed(() => aiSessions.value.find((s) => s.id === aiSessionId.value) || null);
const aiMessages = computed<AiMsg[]>(() => activeSession.value?.messages || []);
const aiSessionOptions = computed(() =>
  aiSessions.value.map((s) => ({ label: s.title || "新会话", value: s.id }))
);
const aiRenameOpen = ref(false);
const aiRenameText = ref("");
const aiRenameErr = ref("");
const aiDelSession = ref<AiSession | null>(null);
const aiInput = ref("");
const aiBusy = ref(false);
const aiError = ref("");
const aiNotice = ref("");
const aiMessagesEl = ref<HTMLElement | null>(null);
watch(aiOpen, (v) => localStorage.setItem("esh.aiOpen", v ? "1" : "0"));
const respCollapsed = ref(false);
const aiCollapsed = ref(false);
const aiModels = ref<AiModelInfo[]>([]);
const aiActiveId = ref("");
const aiModelId = ref(localStorage.getItem("esh.aiModelId") || "");
const selectedAiName = computed(() => {
  const id = aiModelId.value || aiActiveId.value;
  return aiModels.value.find((x) => x.id === id)?.name || "";
});
const aiModelOptions = computed(() => aiModels.value.map((m) => ({ label: m.name, value: m.id })));
const aiThink = ref(localStorage.getItem("esh.aiThink") || "default");
const aiThinkOptions = [
  { label: "思考: 默认", value: "default" },
  { label: "思考: low", value: "low" },
  { label: "思考: medium", value: "medium" },
  { label: "思考: high", value: "high" },
];

function onAiThinkPick(v: any) {
  aiThink.value = String(v);
  if (aiThink.value === "default") localStorage.removeItem("esh.aiThink");
  else localStorage.setItem("esh.aiThink", aiThink.value);
}

function onAiModelPick(v: any) {
  aiModelId.value = String(v);
  localStorage.setItem("esh.aiModelId", aiModelId.value);
}

async function loadAiModels() {
  try {
    const r = await api.aiModels();
    aiModels.value = r.models;
    aiActiveId.value = r.activeId;
    if (aiModelId.value && !aiModels.value.some((m) => m.id === aiModelId.value)) {
      aiModelId.value = "";
      localStorage.removeItem("esh.aiModelId");
    }
  } catch {
    // settings load error will surface on send
  }
}

function toggleAi() {
  aiOpen.value = !aiOpen.value;
  if (aiOpen.value) {
    aiCollapsed.value = false;
    loadAiModels();
  }
}

let sessionsSaveTimer: number | undefined;
function snapshotSessions() {
  return { sessions: aiSessions.value, activeId: aiSessionId.value };
}
function persistSessions(immediate = false) {
  if (immediate) {
    if (sessionsSaveTimer) {
      clearTimeout(sessionsSaveTimer);
      sessionsSaveTimer = undefined;
    }
    void api.saveAiSessions(snapshotSessions()).catch(() => {});
    return;
  }
  if (sessionsSaveTimer) clearTimeout(sessionsSaveTimer);
  sessionsSaveTimer = window.setTimeout(() => {
    sessionsSaveTimer = undefined;
    void api.saveAiSessions(snapshotSessions()).catch(() => {});
  }, 200);
}
function flushSessions() {
  if (!aiSessions.value.length) return;
  persistSessions(true);
}

function newSessionObject(): AiSession {
  return {
    id: `s${Date.now()}${Math.floor(Math.random() * 1000)}`,
    title: "新会话",
    createdAt: Date.now(),
    updatedAt: Date.now(),
    messages: [],
  };
}

function createAiSession() {
  const cur = activeSession.value;
  if (cur && cur.messages.length === 0 && !aiBusy.value) {
    aiSessionId.value = cur.id;
    return;
  }
  const s = newSessionObject();
  aiSessions.value.unshift(s);
  aiSessionId.value = s.id;
  aiError.value = "";
  aiNotice.value = "";
  aiInput.value = "";
  persistSessions(true);
  scrollAi();
}

function loadAiSessions() {
  return api
    .aiSessions()
    .then((r) => {
      const list = Array.isArray(r?.sessions) ? r.sessions : [];
      let upgraded = false;
      aiSessions.value = list
        .filter((s: any) => s && typeof s.id === "string")
        .map((s: any) => {
          const msgs = Array.isArray(s.messages)
            ? s.messages
                .filter((m: any) => m && (m.role === "user" || m.role === "assistant") && typeof m.content === "string")
                .map((m: any) => ({ role: m.role, content: m.content }))
            : [];
          let title = typeof s.title === "string" && s.title ? s.title : "新会话";
          const firstUser = msgs.find((m: any) => m.role === "user")?.content || "";
          if (firstUser && (title === "新会话" || title === legacyAutoTitle24(firstUser))) {
            title = autoTitle(firstUser);
            upgraded = true;
          }
          return {
            id: s.id,
            title,
            createdAt: Number(s.createdAt || Date.now()),
            updatedAt: Number(s.updatedAt || s.createdAt || Date.now()),
            messages: msgs,
          };
        })
        .sort((a, b) => b.updatedAt - a.updatedAt);
      aiSessionId.value = typeof r?.activeId === "string" ? r.activeId : "";
      if (!aiSessions.value.some((s) => s.id === aiSessionId.value)) {
        aiSessionId.value = aiSessions.value[0]?.id || "";
      }
      if (!aiSessions.value.length) createAiSession();
      else if (upgraded) persistSessions(true);
    })
    .catch(() => {
      if (!aiSessions.value.length) createAiSession();
    });
}

function onAiSessionPick(v: any) {
  if (!v) return;
  aiSessionId.value = String(v);
  aiError.value = "";
  aiNotice.value = "";
  persistSessions(true);
  scrollAi();
}

function autoTitle(text: string) {
  const t = text.replace(/\s+/g, " ").trim();
  return t.length > 36 ? `${t.slice(0, 36)}…` : t;
}

function legacyAutoTitle24(text: string) {
  const t = text.replace(/\s+/g, " ").trim();
  return t.length > 24 ? `${t.slice(0, 24)}…` : t;
}

function openAiRename() {
  const s = activeSession.value;
  if (!s) return;
  aiRenameText.value = s.title;
  aiRenameErr.value = "";
  aiRenameOpen.value = true;
}

function saveAiRename() {
  const s = activeSession.value;
  if (!s) return;
  const t = aiRenameText.value.trim();
  if (!t) {
    aiRenameErr.value = "标题不能为空";
    return;
  }
  s.title = t.slice(0, 60);
  s.updatedAt = Date.now();
  aiRenameOpen.value = false;
  persistSessions(true);
}

function confirmAiSessionDelete() {
  const id = aiDelSession.value?.id;
  aiDelSession.value = null;
  if (!id) return;
  aiSessions.value = aiSessions.value.filter((s) => s.id !== id);
  if (aiSessionId.value === id) {
    aiSessionId.value = aiSessions.value[0]?.id || "";
    if (!aiSessions.value.length) createAiSession();
  }
  aiError.value = "";
  aiNotice.value = "";
  persistSessions(true);
}

onMounted(() => {
  const st = readSearchStore();
  history.value = Array.isArray(st.history) ? st.history : [];
  if (st.last && !store.searchRequest) {
    if (typeof st.last.method === "string" && st.last.method) method.value = st.last.method;
    if (typeof st.last.path === "string") path.value = st.last.path;
    if (typeof st.last.body === "string") bodyText.value = st.last.body;
  }
  loadAiModels();
  loadAiSessions();
});
onBeforeUnmount(() => {
  flushSessions();
  flushDraft();
});

async function scrollAi() {
  await nextTick();
  const el = aiMessagesEl.value;
  if (el) el.scrollTop = el.scrollHeight;
}

function currentIndexFromPath(): string {
  const p = path.value.trim().replace(/^\/+/, "");
  if (!p || p.startsWith("_")) return store.activeIndex || "";
  const seg = p.split(/[/?]/)[0];
  return seg || store.activeIndex || "";
}

const knownIndices = ref<string[]>([]);
async function ensureKnownIndices(): Promise<string[]> {
  if (knownIndices.value.length) return knownIndices.value;
  let names: string[] = [];
  try {
    const list = await api.indices(props.clusterId);
    names = (list || [])
      .map((r: any) => String(r.name || r.index || ""))
      .filter(Boolean);
  } catch {
    names = [];
  }
  if (names.length) knownIndices.value = names;
  return names;
}

async function findIndexInText(text: string): Promise<string> {
  if (!text) return "";
  const names = await ensureKnownIndices();
  const matches = names.filter((n) => text.includes(n)).sort((a, b) => b.length - a.length);
  return matches[0] || "";
}

async function buildAiContext(promptText = "") {
  let idx = promptText ? await findIndexInText(promptText) : "";
  if (!idx) idx = currentIndexFromPath();
  if (!idx) idx = store.activeIndex || "";
  const ctx: any = { path: path.value.trim(), method: method.value, index: idx };
  const cur = bodyText.value.trim();
  if (cur) ctx.currentBody = cur.length > 4000 ? cur.slice(0, 4000) : cur;
  if (idx) {
    try {
      const detail = await api.indexDetail(props.clusterId, idx);
      const propsMap = detail?.mappings?.properties || {};
      const fields: Record<string, string> = {};
      let count = 0;
      for (const k of Object.keys(propsMap)) {
        if (count++ >= 120) break;
        fields[k] = propsMap[k]?.type || "";
      }
      if (Object.keys(fields).length) ctx.fields = fields;
    } catch {
      // mapping fetch is best-effort context only
    }
  }
  return ctx;
}

async function sendAi() {
  const q = aiInput.value.trim();
  if (!q || aiBusy.value) return;
  if (!activeSession.value) createAiSession();
  const session = activeSession.value;
  if (!session) return;
  aiError.value = "";
  aiNotice.value = "";
  session.messages.push({ role: "user", content: q });
  if (!session.title || session.title === "新会话") session.title = autoTitle(q);
  session.updatedAt = Date.now();
  aiInput.value = "";
  aiBusy.value = true;
  persistSessions(true);
  await scrollAi();
  try {
    const ctx = await buildAiContext(q);
    const res = await api.aiChat(
      session.messages.map((m) => ({ role: m.role, content: m.content })),
      ctx,
      aiModelId.value || null,
      aiThink.value === "default" ? null : aiThink.value
    );
    session.messages.push({ role: "assistant", content: res.content, index: ctx.index });
    session.updatedAt = Date.now();
    persistSessions(true);
  } catch (e) {
    aiError.value = errMsg(e);
    persistSessions(true);
  } finally {
    aiBusy.value = false;
    await scrollAi();
  }
}

function aiBody(m: AiMsg): any | null {
  return m.role === "assistant" ? extractAiSearchBody(m.content) : null;
}

async function applyAi(m: AiMsg) {
  const body = aiBody(m);
  if (!body) return;
  bodyText.value = JSON.stringify(body, null, 2);
  formatError.value = "";
  aiError.value = "";
  let notice = "已应用到 DSL";
  let promptText = "";
  const msgIdx = aiMessages.value.indexOf(m);
  for (let i = msgIdx - 1; i >= 0; i--) {
    if (aiMessages.value[i].role === "user") {
      promptText = aiMessages.value[i].content;
      break;
    }
  }
  if (!promptText) {
    const lastUser = [...aiMessages.value].reverse().find((x) => x.role === "user");
    promptText = lastUser?.content || "";
  }
  let target = m.index || (await findIndexInText(promptText));
  let endpoint = "_search";
  const mm = m.content.match(/\/?([a-zA-Z0-9._-]+)\/(_search|_count)/);
  if (mm) {
    if (!target) target = mm[1];
    endpoint = mm[2];
  }
  const curPath = path.value.trim();
  if (target) {
    const newPath = `${target}/${endpoint}`;
    path.value = newPath;
    method.value = "POST";
    notice = curPath === newPath ? `已应用到 DSL，路径 ${newPath}` : `已应用到 DSL 并填入路径 ${newPath}`;
  } else if (curPath) {
    notice = `已应用到 DSL，路径 ${curPath}`;
  } else if (store.activeIndex) {
    path.value = `${store.activeIndex}/${endpoint}`;
    method.value = "POST";
    notice = `已应用到 DSL 并填入路径 ${store.activeIndex}/${endpoint}`;
  } else {
    notice = "已应用到 DSL（未识别索引，请填写路径）";
  }
  aiNotice.value = notice;
  window.setTimeout(() => {
    if (aiNotice.value === notice) aiNotice.value = "";
  }, 2600);
}

async function copyAi(m: AiMsg) {
  const body = aiBody(m);
  try {
    await api.copyText(body ? JSON.stringify(body, null, 2) : m.content);
    aiNotice.value = "已复制";
    window.setTimeout(() => {
      if (aiNotice.value === "已复制") aiNotice.value = "";
    }, 1500);
  } catch (e) {
    aiError.value = errMsg(e);
  }
}

function clearAi() {
  const s = activeSession.value;
  if (s) {
    s.messages = [];
    s.title = "新会话";
    s.updatedAt = Date.now();
  }
  aiError.value = "";
  aiNotice.value = "";
  persistSessions(true);
}

watch(
  () => store.searchRequest,
  (req) => {
    if (!req) return;
    store.searchRequest = null;
    method.value = "POST";
    path.value = req.path;
    bodyText.value = req.body;
    resp.value = null;
    status.value = null;
    tookMs.value = null;
    execute();
  }
);
</script>

<template>
  <div class="page console flush">
    <div class="toolbar-band">
      <div class="methodtag">
        <UiSelect v-model="method" :options="methodOptions" />
      </div>
      <div class="pathinput">
        <input
          v-model="path"
          placeholder="输入路径，如 my-index/_search、my-index/_count、_cluster/health"
          @keydown.ctrl.enter.prevent="execute"
        />
      </div>
      <button class="btn primary seg" :disabled="loading" @click="execute">{{ loading ? "请求中…" : "搜索" }}</button>
      <button class="btn" @click="clearAll">清空</button>
      <button class="btn ai-toggle" :class="{ on: aiOpen }" title="显示 / 隐藏 AI 助手" @click="toggleAi">
        <span class="ic-ai"></span>AI
      </button>
    </div>
    <div class="cols2" style="flex: 1; min-height: 0">
      <div class="pane">
        <div class="pane-h">
          Query DSL
          <span class="ms">{{ noBody() ? `${method} 不发送请求体` : `${method} 时作为请求体` }}</span>
        </div>
        <textarea
          v-model="bodyText"
          class="pane-body"
          spellcheck="false"
          placeholder='{"query":{"match_all":{}}}'
          @input="formatError = ''"
          @keydown="onEditorKey"
          @keydown.ctrl.enter.prevent="execute"
        ></textarea>
        <div v-if="formatError" class="dsl-err">
          <span class="errpill">JSON</span><span>{{ formatError }}</span>
        </div>
        <div class="pane-foot">
          <button class="btn mini" @click="examplesOpen = true">示例库</button>
          <button class="btn mini" @click="historyOpen = true">历史{{ history.length ? ` (${history.length})` : "" }}</button>
          <button class="btn mini" title="格式化 JSON（Ctrl+Shift+F）" @click="formatJson">格式化</button>
          <span style="flex: 1"></span>
          <span class="ms">{{ exampleGroups.reduce((n, g) => n + g.items.length, 0) }} 个示例</span>
        </div>
      </div>
      <div class="pane" :class="{ collapsed: respCollapsed }">
        <div v-if="respCollapsed" class="pane-rail" title="展开 Response" @click="respCollapsed = false">
          <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <path d="M15 6l-6 6 6 6" />
          </svg>
          <span class="rail-label">Response</span>
        </div>
        <template v-else>
          <div class="pane-h">
            <span class="ph-title">Response</span>
            <span v-if="status !== null" :class="status < 400 ? 'okpill' : 'errpill'">HTTP {{ status }}</span>
            <span v-if="tookMs !== null" class="ms">{{ tookMs }} ms</span>
            <span v-if="respCopied" class="ms" style="color: var(--green)">已复制</span>
            <span class="ph-controls">
              <button v-if="resp !== null" class="iconbtn" title="复制 JSON" @click="copyRespJson">
                <span class="ic-copy"></span>
              </button>
              <span class="resp-mode" title="响应展示方式">
                <button :class="{ on: respView === 'json' }" @click="setRespView('json')">JSON</button>
                <button :class="{ on: respView === 'table' }" @click="setRespView('table')">表格</button>
              </span>
              <button class="iconbtn" title="收起" @click="respCollapsed = true">
                <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                  <path d="M9 6l6 6-6 6" />
                </svg>
              </button>
            </span>
          </div>
          <template v-if="resp !== null">
            <div v-if="respView === 'json'" class="json jtree">
              <JsonTree :value="resp" root />
            </div>
            <div v-else class="tbl-wrap">
              <div v-if="!respTable.rows.length && !respTable.columns.length" class="empty-state" style="height: 100%">
                <div class="ms">暂无表格数据</div>
              </div>
              <table
                v-else
                class="table"
                :style="{ width: Math.max(respTableWidth, 200) + 'px', minWidth: '100%' }"
              >
                <thead>
                  <tr>
                    <th
                      v-for="(c, ci) in respTable.columns"
                      :key="c"
                      :title="c"
                      :style="{
                        width:
                          respTable.kind === 'kv'
                            ? respTable.columns.length === 1
                              ? '520px'
                              : ci === 0
                                ? '200px'
                                : '440px'
                            : '160px',
                      }"
                    >
                      {{ c }}
                    </th>
                  </tr>
                </thead>
                <tbody>
                  <tr v-for="(row, ri) in respTable.rows" :key="ri">
                    <td
                      v-for="c in respTable.columns"
                      :key="c"
                      :title="respCellText(row[c])"
                      class="resp-cell"
                    >
                      {{ respCellText(row[c]) }}
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
          </template>
          <div v-else class="empty-state">
            <svg width="38" height="38" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.4">
              <path d="M4 5.5A1.5 1.5 0 0 1 5.5 4h13A1.5 1.5 0 0 1 20 5.5v13a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 18.5z" />
              <path d="M8 10h8M8 13.5h5" />
            </svg>
            <div class="tt">还没有响应</div>
            <div class="ms">按 Ctrl+Enter 或点「搜索」发送请求</div>
          </div>
          <div v-if="error" class="dsl-err">
            <span class="errpill">ERROR</span><span>{{ error }}</span>
          </div>
        </template>
      </div>
      <div v-if="aiOpen" class="pane ai-pane" :class="{ collapsed: aiCollapsed }">
        <div v-if="aiCollapsed" class="pane-rail" title="展开 AI 助手" @click="aiCollapsed = false">
          <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <path d="M15 6l-6 6 6 6" />
          </svg>
          <span class="rail-label">AI 助手</span>
        </div>
        <template v-else>
          <div class="pane-h">
            <span class="ic-ai ai-h-ic"></span>
            <span class="ph-title">AI 助手</span>
            <span v-if="aiNotice" class="ms">{{ aiNotice }}</span>
            <span class="ph-controls">
              <button class="btn mini" title="清空对话" @click="clearAi">清空</button>
              <button class="iconbtn" title="收起" @click="aiCollapsed = true">
                <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                  <path d="M9 6l6 6-6 6" />
                </svg>
              </button>
            </span>
          </div>
          <div class="ai-session-bar">
            <div class="sel ai-session-sel" title="会话列表">
              <UiSelect :model-value="aiSessionId" :options="aiSessionOptions" @update:model-value="onAiSessionPick" />
              <span class="arrow"></span>
            </div>
            <button class="iconbtn" title="新建会话" @click="createAiSession">＋</button>
            <button class="iconbtn" title="重命名会话" @click="openAiRename"><span class="ic-edit"></span></button>
            <button class="iconbtn danger" title="删除会话" @click="aiDelSession = activeSession">
              <span class="ic-del"></span>
            </button>
          </div>
          <div ref="aiMessagesEl" class="ai-messages">
            <div v-if="!aiMessages.length && !aiBusy" class="ai-empty">
              <div class="tt">描述你的查询条件</div>
              <div class="ms">例如：cityCode 为 330500 且 createTime 大于 2026-01-01，按 createTime 倒序取前 20 条</div>
            </div>
            <div v-for="(m, i) in aiMessages" :key="i" class="ai-msg" :class="m.role">
              <div class="ai-role">{{ m.role === "user" ? "你" : "AI" }}</div>
              <div class="ai-text">{{ m.content }}</div>
              <div v-if="m.role === 'assistant' && aiBody(m)" class="ai-actions">
                <button class="btn mini primary" @click="applyAi(m)">应用到 DSL</button>
                <button class="btn mini" @click="copyAi(m)">复制 JSON</button>
              </div>
            </div>
            <div v-if="aiBusy" class="ai-msg assistant">
              <div class="ai-role">AI</div>
              <div class="ai-text ms">思考中…</div>
            </div>
          </div>
          <div v-if="aiError" class="dsl-err">
            <span class="errpill">AI</span><span>{{ aiError }}</span>
          </div>
          <div class="ai-input">
            <div class="ai-input-bar">
              <div class="sel ai-model-sel" :title="selectedAiName || '选择 AI 模型'">
                <UiSelect
                  :model-value="aiModelId || aiActiveId"
                  :options="aiModelOptions"
                  :placeholder="aiModels.length ? '' : '未配置模型'"
                  @update:model-value="onAiModelPick"
                />
                <span class="arrow"></span>
              </div>
              <div class="sel ai-think-sel" title="思考等级（reasoning_effort）">
                <UiSelect :model-value="aiThink" :options="aiThinkOptions" @update:model-value="onAiThinkPick" />
                <span class="arrow"></span>
              </div>
            </div>
            <textarea
              v-model="aiInput"
              spellcheck="false"
              placeholder="描述你要查询的条件，例如：status 为 paid 且 amount 大于 100，按 created_at 倒序取前 20 条"
              @keydown.ctrl.enter.prevent="sendAi"
            ></textarea>
            <div class="ai-input-bar">
              <span class="ms">Ctrl+Enter 发送</span>
              <span style="flex: 1"></span>
              <button
                class="btn primary"
                :disabled="aiBusy || !aiInput.trim()"
                @click="sendAi"
              >
                发送
              </button>
            </div>
          </div>
        </template>
      </div>
    </div>

    <div v-if="examplesOpen" class="modal-mask" @click.self="examplesOpen = false">
      <div class="modal wide" style="width: 760px; height: 620px; max-height: 88vh">
        <div class="mh">
          示例库
          <span class="ms">点击示例填充 Method / 路径 / DSL</span>
        </div>
        <div class="mb" style="padding: 0; overflow: auto; flex: 1">
          <div v-for="g in exampleGroups" :key="g.label">
            <div class="seclbl">{{ g.label }}</div>
            <button v-for="e in g.items" :key="g.label + e.path + e.title" class="example-row" @click="useExample(e)">
              <span class="example-method" :class="e.method.toLowerCase()">{{ e.method }}</span>
              <span class="example-path">{{ e.path || "—" }}</span>
              <span class="example-title" :class="{ danger: e.danger }">{{ e.title }}</span>
            </button>
          </div>
        </div>
        <div class="mf">
          <span class="ms" style="margin-right: auto">危险类示例仅填充，不会自动执行</span>
          <button class="btn primary" @click="examplesOpen = false">关闭</button>
        </div>
      </div>
    </div>

    <div v-if="historyOpen" class="modal-mask" @click.self="historyOpen = false">
      <div class="modal wide" style="width: 720px; height: 560px; max-height: 85vh">
        <div class="mh">搜索历史 <span class="ms">{{ history.length }} 条</span></div>
        <div class="mb" style="padding: 0; overflow: auto; flex: 1; display: flex; flex-direction: column">
          <div v-if="!history.length" class="ms" style="padding: 16px">暂无历史记录</div>
          <button v-for="(h, i) in history" :key="i" class="hist-row" @click="loadHistEntry(h)">
            <span class="hist-method">{{ h.method }}</span>
            <span class="hist-path">{{ h.path || "/" }}</span>
            <span class="hist-time">{{ formatHistTime(h.at) }}</span>
          </button>
        </div>
        <div class="mf">
          <button class="btn" style="margin-right: auto" :disabled="!history.length" @click="clearHistory">清空历史</button>
          <button class="btn primary" @click="historyOpen = false">关闭</button>
        </div>
      </div>
    </div>

    <div v-if="aiRenameOpen" class="modal-mask" @click.self="aiRenameOpen = false">
      <div class="modal">
        <div class="mh">重命名会话</div>
        <div class="mb">
          <div class="fieldrow">
            <label>会话标题</label>
            <input v-model="aiRenameText" :class="{ bad: !!aiRenameErr }" @keydown.enter="saveAiRename" />
            <div v-if="aiRenameErr" class="err">{{ aiRenameErr }}</div>
          </div>
        </div>
        <div class="mf">
          <button class="btn" @click="aiRenameOpen = false">取消</button>
          <button class="btn primary" @click="saveAiRename">保存</button>
        </div>
      </div>
    </div>

    <ConfirmDialog
      :open="!!aiDelSession"
      title="删除会话"
      danger
      confirm-text="确认删除"
      @cancel="aiDelSession = null"
      @confirm="confirmAiSessionDelete"
    >
      <div class="warnbox">确认删除会话 <b>{{ aiDelSession?.title }}</b>？删除后不可恢复。</div>
      <div class="ms">仅删除本地 ~/.esh/ai_sessions.json 中的该会话记录</div>
    </ConfirmDialog>
  </div>
</template>
