<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref } from "vue";

export interface UiOption {
  label: string;
  value: string | number;
  disabled?: boolean;
}

const props = defineProps<{
  modelValue: string | number | null | undefined;
  options: UiOption[];
  disabled?: boolean;
  title?: string;
  placeholder?: string;
}>();
const emit = defineEmits<{
  (e: "update:modelValue", value: any): void;
  (e: "change", value: any): void;
}>();

const open = ref(false);
const wrap = ref<HTMLElement | null>(null);
const menu = ref<HTMLElement | null>(null);
const pos = ref({ left: "0px", top: "0px", minWidth: "0px" });

const current = computed(() => props.options.find((o) => o.value === props.modelValue));
const label = computed(() => (current.value ? current.value.label : props.placeholder ?? ""));

function place() {
  const el = wrap.value;
  if (!el) return;
  const anchor =
    (el.closest(".sel, .fieldrow, .methodtag, .clusterbox") as HTMLElement | null) || el;
  const r = anchor.getBoundingClientRect();
  const menuEl = menu.value;
  const mh = menuEl ? menuEl.offsetHeight : 0;
  const mw = menuEl ? menuEl.offsetWidth : 0;
  const spaceBelow = window.innerHeight - r.bottom;
  const openAbove = mh > 0 ? spaceBelow < mh + 8 && r.top > mh + 8 : spaceBelow < 180;
  let top = openAbove ? r.top - 2 - mh : r.bottom + 2;
  top = Math.max(4, Math.min(top, window.innerHeight - 4 - (mh || 100)));
  const left = Math.max(4, Math.min(r.left, window.innerWidth - Math.max(mw, r.width, 120) - 4));
  pos.value = {
    left: `${left}px`,
    top: `${top}px`,
    minWidth: `${r.width}px`,
  };
}

function onDocDown(e: MouseEvent) {
  const t = e.target as Node;
  if (wrap.value?.contains(t) || menu.value?.contains(t)) return;
  close();
}
function onKey(e: KeyboardEvent) {
  if (e.key === "Escape") close();
}
function onScroll(e: Event) {
  const t = e.target as Node | null;
  if (t && menu.value?.contains(t)) return;
  if (t && wrap.value?.contains(t)) return;
  close();
}
function onResize() {
  place();
}

function attach() {
  document.addEventListener("mousedown", onDocDown, true);
  document.addEventListener("keydown", onKey);
  window.addEventListener("resize", onResize);
  window.addEventListener("scroll", onScroll, true);
}
function detach() {
  document.removeEventListener("mousedown", onDocDown, true);
  document.removeEventListener("keydown", onKey);
  window.removeEventListener("resize", onResize);
  window.removeEventListener("scroll", onScroll, true);
}
function close() {
  if (!open.value) return;
  open.value = false;
  detach();
}
function toggle() {
  if (props.disabled) return;
  if (open.value) {
    close();
    return;
  }
  open.value = true;
  place();
  nextTick(() => place());
  attach();
}
function pick(opt: UiOption) {
  if (opt.disabled) return;
  if (opt.value !== props.modelValue) {
    emit("update:modelValue", opt.value);
    emit("change", opt.value);
  }
  close();
}
onBeforeUnmount(detach);
</script>

<template>
  <span ref="wrap" class="uiselect" :class="{ disabled: !!props.disabled }" :title="props.title">
    <button type="button" class="uiselect-btn" :disabled="props.disabled" @click.stop="toggle">
      <span class="uiselect-label">{{ label }}</span>
    </button>
    <Teleport to="body">
      <div
        v-if="open"
        ref="menu"
        class="uiselect-menu"
        :style="{ left: pos.left, top: pos.top, minWidth: pos.minWidth }"
        @click.stop
      >
        <button
          v-for="opt in props.options"
          :key="String(opt.value)"
          type="button"
          class="uiselect-item"
          :class="{ sel: opt.value === props.modelValue, dis: !!opt.disabled }"
          :disabled="!!opt.disabled"
          @click="pick(opt)"
        >
          {{ opt.label }}
        </button>
        <div v-if="!props.options.length" class="uiselect-empty">—</div>
      </div>
    </Teleport>
  </span>
</template>

<style scoped>
.uiselect {
  position: relative;
  flex: 1;
  min-width: 0;
  height: 100%;
  display: flex;
  align-items: center;
}
.uiselect-btn {
  width: 100%;
  height: 100%;
  min-width: 0;
  padding: 0;
  margin: 0;
  border: none;
  outline: none;
  background: transparent;
  color: inherit;
  font: inherit;
  display: flex;
  align-items: center;
  text-align: left;
  cursor: pointer;
  overflow: hidden;
}
.uiselect-btn:disabled,
.uiselect.disabled .uiselect-btn {
  cursor: default;
  color: var(--sub);
}
.uiselect-label {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.uiselect-menu {
  position: fixed;
  z-index: 300;
  display: flex;
  flex-direction: column;
  gap: 1px;
  width: max-content;
  max-width: 480px;
  max-height: 300px;
  overflow: auto;
  padding: 4px;
  background: var(--surface);
  border: 1px solid var(--line);
  border-radius: 8px;
  box-shadow: 0 8px 24px rgba(17, 24, 39, 0.16), 0 1px 3px rgba(17, 24, 39, 0.08);
}
.uiselect-item {
  display: flex;
  align-items: center;
  align-self: stretch;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: var(--text);
  font-size: var(--fs-base);
  font-family: inherit;
  text-align: left;
  padding: 6px 10px;
  cursor: pointer;
  white-space: nowrap;
}
.uiselect-item:hover {
  background: rgba(127, 134, 148, 0.12);
}
.uiselect-item.sel {
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 600;
}
.uiselect-item.dis {
  opacity: 0.5;
  cursor: default;
}
.uiselect-empty {
  padding: 6px 10px;
  color: var(--sub);
}
</style>
