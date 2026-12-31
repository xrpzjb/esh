<script setup lang="ts">
import { computed, ref } from "vue";

const props = defineProps<{
  value: any;
  name?: string;
  comma?: boolean;
  initialOpen?: boolean;
  root?: boolean;
  expandAll?: boolean;
}>();
const open = ref(!!props.initialOpen || !!props.root);

const isArray = computed(() => Array.isArray(props.value));
const isObject = computed(() => props.value !== null && typeof props.value === "object" && !Array.isArray(props.value));
const isContainer = computed(() => isArray.value || isObject.value);
const entries = computed<[string, any][]>(() => {
  if (isArray.value) return (props.value as any[]).map((v, i) => [String(i), v]);
  if (isObject.value) return Object.entries(props.value);
  return [];
});
const isEmpty = computed(() => entries.value.length === 0);

const leafText = computed(() => {
  const v = props.value;
  if (v === null || v === undefined) return "null";
  if (typeof v === "string") return JSON.stringify(v);
  if (typeof v === "number" || typeof v === "boolean") return String(v);
  return String(v);
});
const leafClass = computed(() => {
  const v = props.value;
  if (typeof v === "string") return "str";
  if (typeof v === "number") return "number";
  return "lit";
});
function onToggle(e: Event) {
  open.value = (e.target as HTMLDetailsElement).open;
}
</script>

<template>
  <details v-if="isContainer && !isEmpty" class="jn" :open="open" @toggle="onToggle">
    <summary>
      <template v-if="name !== undefined"><span class="key">"{{ name }}"</span>: </template>
      {{ isArray ? "[" : "{" }}<span class="jo">{{ ` … ${isArray ? "]" : "}"}${comma && !root ? "," : ""}` }}</span>
    </summary>
    <div class="jch">
      <JsonTree
        v-for="([k, v], idx) in entries"
        :key="k"
        :value="v"
        :name="isArray ? undefined : k"
        :comma="idx < entries.length - 1"
        :initial-open="expandAll"
        :expand-all="expandAll"
      />
    </div>
    <div class="jc">{{ isArray ? "]" : "}" }}<template v-if="comma && !root">,</template></div>
  </details>
  <div v-else-if="isContainer" class="jr">
    <template v-if="name !== undefined"><span class="key">"{{ name }}"</span>: </template>
    {{ isArray ? "[]" : "{}" }}<template v-if="comma">,</template>
  </div>
  <div v-else class="jr">
    <template v-if="name !== undefined"><span class="key">"{{ name }}"</span>: </template>
    <span :class="leafClass">{{ leafText }}</span><template v-if="comma">,</template>
  </div>
</template>
