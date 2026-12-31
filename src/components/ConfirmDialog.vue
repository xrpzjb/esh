<script setup lang="ts">
defineProps<{ open: boolean; title: string; danger?: boolean; confirmText?: string }>();
const emit = defineEmits<{ (e: "confirm"): void; (e: "cancel"): void }>();
</script>

<template>
  <div v-if="open" class="modal-mask" @click.self="emit('cancel')">
    <div class="modal">
      <div class="mh">{{ title }}</div>
      <div class="mb">
        <slot />
      </div>
      <div class="mf">
        <button class="btn" @click="emit('cancel')">取消</button>
        <button :class="danger ? 'btn danger-solid' : 'btn primary'" @click="emit('confirm')">
          {{ confirmText || "确认" }}
        </button>
      </div>
    </div>
  </div>
</template>
