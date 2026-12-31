<script setup lang="ts">
import { closeIndexTab, store } from "../store";
import IndexData from "./IndexData.vue";

const props = defineProps<{ clusterId: string }>();
const emit = defineEmits<{ (e: "goSearch"): void }>();

function activate(name: string) {
  store.activeIndex = name;
}
</script>

<template>
  <div class="page flush">
    <div class="subtabbar">
      <div
        v-for="name in store.openTabs"
        :key="name"
        class="subtab"
        :class="{ on: name === store.activeIndex }"
        @click="activate(name)"
      >
        {{ name }}
        <span class="x" title="关闭" @click.stop="closeIndexTab(name)">✕</span>
      </div>
    </div>
    <div v-if="!store.openTabs.length" class="empty-state">
      <svg width="44" height="44" viewBox="0 0 24 24" fill="none" stroke="#a9a69b" stroke-width="1.4">
        <path d="M3 6.5A1.5 1.5 0 0 1 4.5 5h5l2 2h8A1.5 1.5 0 0 1 21 8.5v9A1.5 1.5 0 0 1 19.5 19h-15A1.5 1.5 0 0 1 3 17.5z" />
      </svg>
      <div class="tt">请从「索引」列表双击打开</div>
      <div class="ms">打开后会在上方生成该索引的子标签页</div>
    </div>
    <template v-else>
      <IndexData
        v-for="name in store.openTabs"
        v-show="name === store.activeIndex"
        :key="name"
        :cluster-id="props.clusterId"
        :index="name"
        @go-search="emit('goSearch')"
      />
    </template>
  </div>
</template>
