<script setup lang="ts">
import { computed, onMounted, reactive, ref, watch } from "vue";
import { api, errMsg } from "../api";
import { applyFontSize, applyTheme, store } from "../store";
import ConfirmDialog from "./ConfirmDialog.vue";
import UiSelect from "./UiSelect.vue";

const props = defineProps<{ clusters: any[] }>();
const emit = defineEmits<{ (e: "changed"): void }>();

const tab = ref<"clusters" | "appearance" | "ai" | "about">("clusters");

const testState = reactive<Record<string, { state: "idle" | "busy" | "ok" | "fail"; text: string; detail: string }>>({});

function ts(id: string) {
  if (!testState[id]) testState[id] = { state: "idle", text: "测试", detail: "" };
  return testState[id];
}

const themes = [
  { key: "default", label: "默认" },
  { key: "dark", label: "暗色" },
  { key: "ocean", label: "海洋蓝" },
  { key: "forest", label: "森林绿" },
  { key: "purple", label: "优雅紫" },
];

const fontSizes = [
  { key: "12", label: "小 (12px)" },
  { key: "14", label: "默认 (14px)" },
  { key: "16", label: "大 (16px)" },
  { key: "18", label: "特大 (18px)" },
];
const themeOptions = themes.map((t) => ({ label: t.label, value: t.key }));
const fontSizeOptions = fontSizes.map((f) => ({ label: f.label, value: f.key }));
const authOptions = [
  { label: "NONE", value: "NONE" },
  { label: "BASIC", value: "BASIC" },
  { label: "API_KEY", value: "API_KEY" },
];

const AI_PRESETS = [
  { key: "openai", label: "OpenAI", baseUrl: "https://api.openai.com/v1", models: ["gpt-4o-mini", "gpt-4o", "gpt-4.1-mini"] },
  {
    key: "commandcode",
    label: "Command Code",
    baseUrl: "https://api.commandcode.ai/provider/v1",
    models: [
      "z-ai/glm-5.3-flash",
      "stealth/crux-alpha:free",
      "recursive/flint-v1.1:free",
      "reflection/beam-contributor:free",
      "stealth/glyph-cluster:free",
    ],
  },
  { key: "deepseek", label: "DeepSeek", baseUrl: "https://api.deepseek.com/v1", models: ["deepseek-chat", "deepseek-reasoner"] },
  {
    key: "qwen",
    label: "通义千问 (百炼)",
    baseUrl: "https://dashscope.aliyuncs.com/compatible-mode/v1",
    models: ["qwen-plus", "qwen-max", "qwen-turbo"],
  },
  {
    key: "kimi",
    label: "Kimi (Moonshot)",
    baseUrl: "https://api.moonshot.cn/v1",
    models: ["moonshot-v1-8k", "moonshot-v1-32k", "kimi-latest"],
  },
  {
    key: "glm",
    label: "智谱 GLM",
    baseUrl: "https://open.bigmodel.cn/api/paas/v4",
    models: ["glm-4-flash", "glm-4-plus", "glm-4-air"],
  },
  {
    key: "ollama",
    label: "Ollama 本地",
    baseUrl: "http://127.0.0.1:11434/v1",
    models: ["qwen2.5:7b", "llama3.1", "deepseek-r1:7b"],
  },
  { key: "custom", label: "自定义 (OpenAI 兼容)", baseUrl: "", models: [] },
];

const aiModels = ref<any[]>([]);
const aiActiveId = ref("");
const aiDelTarget = ref<any>(null);
const aiDialogOpen = ref(false);
const aiEditing = ref<any>(null);
const aiForm = reactive({ name: "", provider: "openai", baseUrl: "", model: "", apiKey: "" });
const aiFormErr = ref<Record<string, string>>({});
const aiDialogTest = ref<{ state: "idle" | "busy" | "ok" | "fail"; text: string }>({ state: "idle", text: "" });
const aiSaving = ref(false);
const aiPresetModels = computed(() => AI_PRESETS.find((p) => p.key === aiForm.provider)?.models || []);
const aiProviderOptions = computed(() => AI_PRESETS.map((p) => ({ label: p.label, value: p.key })));

function applyAiList(res: { models: any[]; activeId: string }) {
  aiModels.value = res.models;
  aiActiveId.value = res.activeId;
}

async function loadAiModels() {
  try {
    applyAiList(await api.aiModels());
  } catch (e) {
    alert(errMsg(e));
  }
}

function onAiProviderChange() {
  const p = AI_PRESETS.find((x) => x.key === aiForm.provider);
  if (!p) return;
  aiForm.baseUrl = p.baseUrl;
  aiForm.model = p.models.length ? p.models[0] : "";
  if (!aiEditing.value) aiForm.name = p.label;
}

function openAiAdd() {
  aiEditing.value = null;
  const p = AI_PRESETS[0];
  Object.assign(aiForm, {
    name: p.label,
    provider: p.key,
    baseUrl: p.baseUrl,
    model: p.models[0],
    apiKey: "",
  });
  aiFormErr.value = {};
  aiDialogTest.value = { state: "idle", text: "" };
  aiDialogOpen.value = true;
}

function openAiEdit(m: any) {
  aiEditing.value = m;
  Object.assign(aiForm, {
    name: m.name,
    provider: m.provider || "custom",
    baseUrl: m.baseUrl || "",
    model: m.model || "",
    apiKey: "",
  });
  aiFormErr.value = {};
  aiDialogTest.value = { state: "idle", text: "" };
  aiDialogOpen.value = true;
}

function aiPayload() {
  return {
    id: aiEditing.value ? aiEditing.value.id : "",
    name: aiForm.name,
    provider: aiForm.provider,
    baseUrl: aiForm.baseUrl,
    model: aiForm.model,
    apiKey: aiForm.apiKey,
  };
}

async function runAiDialogTest() {
  aiDialogTest.value = { state: "busy", text: "测试中…" };
  try {
    const res = await api.testAiModel(aiPayload());
    aiDialogTest.value = { state: "ok", text: `✓ 连接正常${res.reply ? " · " + res.reply : ""}` };
  } catch (e) {
    aiDialogTest.value = { state: "fail", text: `✗ ${errMsg(e)}` };
  }
}

async function saveAiModel() {
  const errs: Record<string, string> = {};
  if (!aiForm.name.trim()) errs.name = "名称不能为空";
  if (!aiForm.baseUrl.trim()) errs.baseUrl = "Base URL 不能为空";
  if (!aiForm.model.trim()) errs.model = "模型不能为空";
  aiFormErr.value = errs;
  if (Object.keys(errs).length) return;
  aiSaving.value = true;
  try {
    applyAiList(await api.saveAiModel(aiPayload()));
    aiDialogOpen.value = false;
  } catch (e) {
    aiFormErr.value = { name: errMsg(e) };
  } finally {
    aiSaving.value = false;
  }
}

async function testAiRow(m: any) {
  const s = ts(m.id);
  s.state = "busy";
  s.text = "测试中…";
  try {
    const res = await api.testAiModel({
      id: m.id,
      name: m.name,
      provider: m.provider,
      baseUrl: m.baseUrl,
      model: m.model,
      apiKey: "",
    });
    s.state = "ok";
    s.text = "✓ 连通";
    s.detail = res.reply || "";
  } catch (e) {
    s.state = "fail";
    s.text = "✗ 失败";
    s.detail = errMsg(e);
  }
}

async function setAiActive(id: string) {
  try {
    applyAiList(await api.setActiveAiModel(id));
  } catch (e) {
    alert(errMsg(e));
  }
}

async function confirmAiDelete() {
  if (!aiDelTarget.value) return;
  try {
    applyAiList(await api.deleteAiModel(aiDelTarget.value.id));
    aiDelTarget.value = null;
  } catch (e) {
    alert(errMsg(e));
  }
}

async function testRow(c: any) {
  const s = ts(c.id);
  s.state = "busy";
  s.text = "测试中…";
  const res = await api.testCluster({ id: c.id, name: c.name, hosts: c.hosts.join(","), auth: c.auth, username: c.username });
  if (res.ok) {
    s.state = "ok";
    s.text = `✓ 连通 · ES ${res.version}`;
    s.detail = "";
  } else {
    s.state = "fail";
    s.text = "✗ 不可达";
    s.detail = res.message || "";
  }
}

const delTarget = ref<any>(null);
async function confirmDelete() {
  if (!delTarget.value) return;
  try {
    await api.deleteCluster(delTarget.value.id);
    delTarget.value = null;
    emit("changed");
  } catch (e) {
    alert(errMsg(e));
  }
}

// add / edit dialog
const dialogOpen = ref(false);
const editing = ref<any>(null);
const form = reactive({
  name: "",
  hosts: "",
  auth: "NONE",
  username: "",
  password: "",
  apiKey: "",
  skipTlsVerify: false,
});
const formErr = ref<{ [k: string]: string }>({});
const dialogTest = ref<{ state: "idle" | "busy" | "ok" | "fail"; text: string }>({ state: "idle", text: "" });
const saving = ref(false);

function openAdd() {
  editing.value = null;
  Object.assign(form, {
    name: "",
    hosts: "",
    auth: "NONE",
    username: "",
    password: "",
    apiKey: "",
    skipTlsVerify: false,
  });
  formErr.value = {};
  dialogTest.value = { state: "idle", text: "" };
  dialogOpen.value = true;
}

function openEdit(c: any) {
  editing.value = c;
  Object.assign(form, {
    name: c.name,
    hosts: c.hosts.join(","),
    auth: c.auth || "NONE",
    username: c.username || "",
    password: "",
    apiKey: "",
    skipTlsVerify: !!c.skipTlsVerify,
  });
  formErr.value = {};
  dialogTest.value = { state: "idle", text: "" };
  dialogOpen.value = true;
}

function payload() {
  return {
    id: editing.value ? editing.value.id : "",
    name: form.name,
    hosts: form.hosts,
    auth: form.auth,
    username: form.username,
    password: form.password,
    apiKey: form.apiKey,
    skipTlsVerify: form.skipTlsVerify,
  };
}

async function runDialogTest() {
  dialogTest.value = { state: "busy", text: "测试中…" };
  const res = await api.testCluster(payload());
  if (res.ok) dialogTest.value = { state: "ok", text: `✓ 连通 · ES ${res.version} · ${res.clusterName}` };
  else dialogTest.value = { state: "fail", text: `✗ ${res.message || "连接失败"}` };
}

async function save() {
  const errs: Record<string, string> = {};
  if (!form.name.trim()) errs.name = "集群名不能为空";
  if (!form.hosts.trim()) errs.hosts = "ES 地址不能为空";
  formErr.value = errs;
  if (Object.keys(errs).length) return;
  saving.value = true;
  try {
    await api.saveCluster(payload());
    dialogOpen.value = false;
    emit("changed");
  } catch (e) {
    formErr.value = { name: errMsg(e) };
  } finally {
    saving.value = false;
  }
}

watch(
  () => store.pendingAddCluster,
  (v) => {
    if (v) {
      store.pendingAddCluster = false;
      tab.value = "clusters";
      openAdd();
    }
  }
);
onMounted(() => {
  if (store.pendingAddCluster) {
    store.pendingAddCluster = false;
    tab.value = "clusters";
    openAdd();
  }
  loadAiModels();
});
</script>

<template>
  <div class="page flush">
    <div class="set-wrap">
      <!-- 左侧竖向标签 -->
      <div class="set-nav">
        <button class="set-tab" :class="{ on: tab === 'clusters' }" @click="tab = 'clusters'">
          <span class="ic-node"></span>连接管理
        </button>
        <button class="set-tab" :class="{ on: tab === 'appearance' }" @click="tab = 'appearance'">
          <span class="ic-palette"></span>外观
        </button>
        <button class="set-tab" :class="{ on: tab === 'ai' }" @click="tab = 'ai'">
          <span class="ic-ai"></span>AI
        </button>
        <button class="set-tab" :class="{ on: tab === 'about' }" @click="tab = 'about'">
          <span class="ic-info"></span>关于
        </button>
      </div>

      <div class="set-pane">
        <!-- 连接管理 -->
        <template v-if="tab === 'clusters'">
          <div class="toolbar-band">
            <button class="btn primary" @click="openAdd()">＋ 新增</button>
            <span class="grow"></span>
            <span class="ms">{{ props.clusters.length }} 个集群</span>
          </div>
          <div class="tbl-wrap">
            <table class="table">
              <thead>
                <tr>
                  <th style="width: 150px">名称</th>
                  <th>地址</th>
                  <th style="width: 100px">用户</th>
                  <th style="width: 200px">操作</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="c in props.clusters" :key="c.id">
                  <td>{{ c.name }}</td>
                  <td class="dt">{{ c.hosts.join(",") }}</td>
                  <td>{{ c.username || "—" }}</td>
                  <td>
                    <span class="actions">
                      <button
                        class="btn mini"
                        :style="{
                          color:
                            ts(c.id).state === 'ok' ? 'var(--green)' : ts(c.id).state === 'fail' ? 'var(--red)' : 'undefined',
                        }"
                        :title="ts(c.id).detail"
                        @click="testRow(c)"
                      >
                        {{ ts(c.id).text }}
                      </button>
                      <button class="iconbtn" title="编辑" @click="openEdit(c)"><span class="ic-edit"></span></button>
                      <button class="iconbtn danger" title="删除" @click="delTarget = c"><span class="ic-del"></span></button>
                    </span>
                  </td>
                </tr>
                <tr v-if="props.clusters.length === 0">
                  <td colspan="4" style="text-align: center; color: var(--sub); padding: 18px">
                    还没有集群，点击左上角「＋ 新增」添加连接
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
          <div class="footerbar">
            <span class="stats">凭证 AES-256-GCM 加密落盘 ~/.esh/clusters.json · 主密钥 ~/.esh/key · 审计日志 ~/.esh/logs</span>
          </div>
        </template>

        <!-- 外观 -->
        <template v-else-if="tab === 'appearance'">
          <div class="set-section">
            <div class="set-row">
              <div class="set-label">主题</div>
              <div class="sel" style="width: 170px">
                <UiSelect :model-value="store.theme" :options="themeOptions" @change="applyTheme(String($event))" />
                <span class="arrow"></span>
              </div>
              <div class="set-desc">切换整体配色：默认 / 暗色 / 海洋蓝 / 森林绿 / 优雅紫</div>
            </div>
            <div class="set-row">
              <div class="set-label">字体大小</div>
              <div class="sel" style="width: 170px">
                <UiSelect
                  :model-value="store.fontSize"
                  :options="fontSizeOptions"
                  @change="applyFontSize(String($event))"
                />
                <span class="arrow"></span>
              </div>
              <div class="set-desc">默认 14px，最小 12px；作用于所有界面</div>
            </div>
            <div class="set-sample">
              <div class="set-sample-title">字体预览</div>
              <div>Elasticsearch 7.4.0 · 集群健康 yellow · total 30,601,033 docs</div>
              <div class="dt">2026-12-29T10:22:03+08:00 · wxtest-00001 · order_no SO-20261229-01</div>
            </div>
          </div>
        </template>

        <!-- AI -->
        <template v-else-if="tab === 'ai'">
          <div class="toolbar-band">
            <button class="btn primary" @click="openAiAdd()">＋ 新增模型</button>
            <span class="grow"></span>
            <span class="ms">{{ aiModels.length }} 个模型</span>
          </div>
          <div class="tbl-wrap">
            <table class="table">
              <thead>
                <tr>
                  <th style="width: 150px">名称</th>
                  <th style="width: 150px">模型</th>
                  <th>Base URL</th>
                  <th style="width: 56px">默认</th>
                  <th style="width: 200px">操作</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="m in aiModels" :key="m.id">
                  <td :title="m.provider">{{ m.name }}</td>
                  <td class="dt">{{ m.model }}</td>
                  <td class="dt" :title="m.baseUrl">{{ m.baseUrl }}</td>
                  <td>
                    <input
                      type="radio"
                      name="ai-default"
                      :checked="m.id === aiActiveId"
                      @change="setAiActive(m.id)"
                    />
                  </td>
                  <td>
                    <span class="actions">
                      <button
                        class="btn mini"
                        :style="{
                          color:
                            ts(m.id).state === 'ok' ? 'var(--green)' : ts(m.id).state === 'fail' ? 'var(--red)' : 'undefined',
                        }"
                        :title="ts(m.id).detail"
                        @click="testAiRow(m)"
                      >
                        {{ ts(m.id).text }}
                      </button>
                      <button class="iconbtn" title="编辑" @click="openAiEdit(m)"><span class="ic-edit"></span></button>
                      <button class="iconbtn danger" title="删除" @click="aiDelTarget = m"><span class="ic-del"></span></button>
                    </span>
                  </td>
                </tr>
                <tr v-if="aiModels.length === 0">
                  <td colspan="5" style="text-align: center; color: var(--sub); padding: 18px">
                    还没有 AI 模型，点击左上角「＋ 新增模型」添加
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
          <div class="footerbar">
            <span class="stats">
              {{ aiModels.length }} 个模型 · API Key AES-256-GCM 加密保存 ~/.esh/ai.json · 默认模型可在「搜索 → AI 助手」中切换
            </span>
          </div>
        </template>

        <!-- 关于 -->
        <template v-else>
          <div class="welcome" style="flex: 1">
            <div class="biglogo"></div>
            <h2>esh · Elasticsearch 桌面管理工具</h2>
            <p>v0.1.0 · Apache 2.0</p>
            <div class="set-about">
              Rust (Tauri 2) + Vue 3 + TypeScript<br />
              请求直连你的 ES 集群，数据不上云<br />
              本地配置：~/.esh · 主密钥：~/.esh/key · 日志：~/.esh/logs
            </div>
          </div>
        </template>
      </div>
    </div>

    <!-- 新增/编辑连接 -->
    <div v-if="dialogOpen" class="modal-mask" @click.self="dialogOpen = false">
      <div class="modal">
        <div class="mh">{{ editing ? `编辑连接 — ${editing.name}` : "新增集群连接" }}</div>
        <div class="mb">
          <div class="fieldrow">
            <label>集群名 *</label>
            <input v-model="form.name" :class="{ bad: !!formErr.name }" />
            <div v-if="formErr.name" class="err">{{ formErr.name }}</div>
          </div>
          <div class="fieldrow">
            <label>ES 地址 *（逗号分隔多节点）</label>
            <input v-model="form.hosts" :class="{ bad: !!formErr.hosts }" placeholder="http://es1:9200,http://es2:9200" />
            <div v-if="formErr.hosts" class="err">{{ formErr.hosts }}</div>
          </div>
          <div class="fieldrow">
            <label>鉴权方式</label>
            <UiSelect v-model="form.auth" :options="authOptions" />
          </div>
          <div v-if="form.auth === 'BASIC'" class="fieldrow">
            <label>用户名</label>
            <input v-model="form.username" placeholder="elastic" />
          </div>
          <div v-if="form.auth === 'BASIC'" class="fieldrow">
            <label>密码{{ editing && editing.hasPassword ? "（留空保持不变）" : "" }}</label>
            <input v-model="form.password" type="password" />
          </div>
          <div v-if="form.auth === 'API_KEY'" class="fieldrow">
            <label>API Key{{ editing && editing.hasApiKey ? "（留空保持不变）" : "" }}</label>
            <input v-model="form.apiKey" type="password" />
          </div>
          <div style="display: flex; gap: 8px; align-items: center; font-size: var(--fs-base); margin: 4px 0 10px">
            <input id="skip-tls" v-model="form.skipTlsVerify" type="checkbox" />
            <label for="skip-tls">跳过 TLS 证书校验（自签证书用）</label>
          </div>
          <div v-if="dialogTest.state === 'ok'" class="okbox">{{ dialogTest.text }}</div>
          <div v-if="dialogTest.state === 'fail'" class="warnbox" style="margin-bottom: 0">{{ dialogTest.text }}</div>
        </div>
        <div class="mf">
          <button
            class="btn"
            style="margin-right: auto; color: var(--green); font-weight: 600"
            :disabled="dialogTest.state === 'busy'"
            @click="runDialogTest"
          >
            测试连接
          </button>
          <button class="btn" @click="dialogOpen = false">取消</button>
          <button class="btn primary" :disabled="saving" @click="save">保存</button>
        </div>
      </div>
    </div>

    <!-- 新增/编辑 AI 模型 -->
    <div v-if="aiDialogOpen" class="modal-mask" @click.self="aiDialogOpen = false">
      <div class="modal">
        <div class="mh">{{ aiEditing ? `编辑模型 — ${aiEditing.name}` : "新增 AI 模型" }}</div>
        <div class="mb">
          <div class="fieldrow">
            <label>服务商预设</label>
            <UiSelect v-model="aiForm.provider" :options="aiProviderOptions" @change="onAiProviderChange" />
          </div>
          <div class="fieldrow">
            <label>名称 *</label>
            <input v-model="aiForm.name" :class="{ bad: !!aiFormErr.name }" placeholder="如 DeepSeek Chat" />
            <div v-if="aiFormErr.name" class="err">{{ aiFormErr.name }}</div>
          </div>
          <div class="fieldrow">
            <label>Base URL *（OpenAI 兼容接口地址）</label>
            <input
              v-model="aiForm.baseUrl"
              :class="{ bad: !!aiFormErr.baseUrl }"
              placeholder="https://api.openai.com/v1"
            />
            <div v-if="aiFormErr.baseUrl" class="err">{{ aiFormErr.baseUrl }}</div>
          </div>
          <div class="fieldrow">
            <label>模型 *</label>
            <input
              v-model="aiForm.model"
              list="ai-model-suggest"
              :class="{ bad: !!aiFormErr.model }"
              placeholder="gpt-4o-mini / deepseek-chat"
            />
            <datalist id="ai-model-suggest">
              <option v-for="mm in aiPresetModels" :key="mm" :value="mm" />
            </datalist>
            <div v-if="aiFormErr.model" class="err">{{ aiFormErr.model }}</div>
          </div>
          <div class="fieldrow">
            <label>API Key{{ aiEditing && aiEditing.hasApiKey ? "（留空保持不变）" : "" }}</label>
            <input v-model="aiForm.apiKey" type="password" placeholder="可留空（如 Ollama 本地）" />
          </div>
          <div v-if="aiDialogTest.state === 'ok'" class="okbox">{{ aiDialogTest.text }}</div>
          <div
            v-if="aiDialogTest.state === 'fail'"
            class="warnbox"
            style="margin-bottom: 0; word-break: break-word"
          >
            {{ aiDialogTest.text }}
          </div>
        </div>
        <div class="mf">
          <button
            class="btn"
            style="margin-right: auto; color: var(--green); font-weight: 600"
            :disabled="aiDialogTest.state === 'busy'"
            @click="runAiDialogTest"
          >
            {{ aiDialogTest.state === "busy" ? "测试中…" : "测试连接" }}
          </button>
          <button class="btn" @click="aiDialogOpen = false">取消</button>
          <button class="btn primary" :disabled="aiSaving" @click="saveAiModel">保存</button>
        </div>
      </div>
    </div>

    <ConfirmDialog
      :open="!!delTarget"
      title="删除集群连接"
      danger
      confirm-text="确认删除"
      @cancel="delTarget = null"
      @confirm="confirmDelete"
    >
      <div class="warnbox">确认删除集群 <b>{{ delTarget?.name }}</b> 的本地配置？不会影响远端 ES 集群数据。</div>
      <div class="ms">删除后注销连接池 + 写入审计日志 + 更新 ~/.esh/clusters.json</div>
    </ConfirmDialog>

    <ConfirmDialog
      :open="!!aiDelTarget"
      title="删除 AI 模型"
      danger
      confirm-text="确认删除"
      @cancel="aiDelTarget = null"
      @confirm="confirmAiDelete"
    >
      <div class="warnbox">确认删除 AI 模型 <b>{{ aiDelTarget?.name }}</b>（{{ aiDelTarget?.model }}）？</div>
      <div class="ms">仅删除本地 ~/.esh/ai.json 中的配置，不影响服务商账号</div>
    </ConfirmDialog>
  </div>
</template>
