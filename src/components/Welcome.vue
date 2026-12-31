<script setup lang="ts">
const emit = defineEmits<{ (e: "add"): void }>();
</script>

<template>
  <div class="welcome">
    <div class="biglogo"></div>
    <h2>连接你的 ES 集群</h2>
    <p>还没有配置集群</p>
    <button class="btn primary" style="height: 34px; padding: 0 18px; font-size: var(--fs-base)" @click="emit('add')">
      ＋ 新增连接
    </button>
  </div>
</template>
