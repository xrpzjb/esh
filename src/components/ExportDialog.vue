<script setup lang="ts">
import { computed, reactive, ref } from "vue";
import { api, errMsg } from "../api";
import UiSelect from "./UiSelect.vue";

const props = defineProps<{
  clusterId: string;
  index: string;
  fields: string[];
  queryBody: any;
  from: number;
  size: number;
  total: number;
}>()
const emit = defineEmits<{ (e: "close"): void }>();

const scopeOptions = computed(() => [
  { label: `全部结果（${props.total} 行）`, value: "all" },
  { label: `当前页（${props.size} 行）`, value: "page" },
]);
const formatOptions = [
  { label: "Excel (.xlsx)", value: "xlsx" },
  { label: "CSV (.csv)", value: "csv" },
  { label: "JSONL (.jsonl)", value: "jsonl" },
];

const today = new Date();
const dateStr = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, "0")}-${String(today.getDate()).padStart(2, "0")}`;

const state = reactive({
  selected: props.fields.map((f, i) => i < Math.min(props.fields.length, 6)),
  scope: "all" as "all" | "page",
  format: "xlsx" as "xlsx" | "csv" | "jsonl",
  fileName: `${props.index}_${dateStr}.${"xlsx"}`,
  busy: false,
  result: "",
  error: "",
});

function ext() {
  return state.format === "xlsx" ? "xlsx" : state.format === "csv" ? "csv" : "jsonl";
}
function onFormatChange() {
  const base = state.fileName.replace(/\.[^.]+$/, "");
  state.fileName = `${base}.${ext()}`;
}
function countSelected() {
  return state.selected.filter(Boolean).length;
}
async function doExport() {
  state.error = "";
  state.result = "";
  const fields = props.fields.filter((_, i) => state.selected[i]);
  if (!fields.length) {
    state.error = "至少选择一个导出字段";
    return;
  }
  let filePath = state.fileName.trim() || `${props.index}_${dateStr}.${ext()}`;
  try {
    const picked = await api.saveDialog(filePath, ext());
    if (!picked) return;
    filePath = picked;
    if (!filePath.toLowerCase().endsWith(`.${ext()}`)) filePath = `${filePath}.${ext()}`;
    state.busy = true;
    const res = await api.exportData({
      id: props.clusterId,
      index: props.index,
      queryBody: props.queryBody,
      fields,
      scope: state.scope,
      from: props.from,
      size: props.size,
      format: state.format,
      filePath,
    });
    state.result = `已导出 ${res.rows} 行 → ${res.path}`;
  } catch (e) {
    state.error = errMsg(e);
  } finally {
    state.busy = false;
  }
}
</script>

<template>
  <div class="modal-mask" @click.self="emit('close')">
    <div class="modal wide">
      <div class="mh">导出数据 <span class="ms">{{ props.index }} · 匹配 {{ props.total }} 条</span></div>
      <div class="mb">
        <div class="seclbl">
          选择导出字段
          <span class="ms" style="margin-left: auto; font-weight: 400">已选 {{ countSelected() }} / {{ props.fields.length }}</span>
        </div>
        <div class="fgrid">
          <label v-for="(f, i) in props.fields" :key="f" class="fcheck">
            <input v-model="state.selected[i]" type="checkbox" />
            <span>{{ f }}</span>
            <small v-if="f === '_id'">固定</small>
          </label>
        </div>
        <div style="display: flex; gap: 10px; margin-top: 12px; align-items: flex-end">
          <div style="flex: 1">
            <div class="seclbl">导出范围</div>
            <div class="sel">
              <UiSelect v-model="state.scope" :options="scopeOptions" />
              <span class="arrow"></span>
            </div>
          </div>
          <div style="width: 190px">
            <div class="seclbl">格式</div>
            <div class="sel">
              <UiSelect v-model="state.format" :options="formatOptions" @change="onFormatChange" />
              <span class="arrow"></span>
            </div>
          </div>
        </div>
        <div class="fieldrow" style="margin-top: 12px; margin-bottom: 0">
          <label>文件名</label>
          <input v-model="state.fileName" />
        </div>
        <div class="ms" style="margin-top: 8px">
          按所选字段生成列头，后台线程写入；嵌套字段 <span class="dt">user.name</span> 平铺为单列
        </div>
        <div v-if="state.result" class="okbox" style="margin-top: 10px">{{ state.result }}</div>
        <div v-if="state.error" class="warnbox" style="margin-top: 10px; margin-bottom: 0">{{ state.error }}</div>
      </div>
      <div class="mf">
        <button class="btn" @click="emit('close')">关闭</button>
        <button class="btn primary" :disabled="state.busy" @click="doExport">{{ state.busy ? "导出中…" : "导出" }}</button>
      </div>
    </div>
  </div>
</template>
