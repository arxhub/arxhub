<script setup lang="ts">
import PageLayout from './PageLayout.vue'

defineProps<{ title: string; detailTitle?: string; description?: string; selected: boolean; backLabel: string }>()
</script>

<template>
  <PageLayout :title="title" :description="description">
    <div class="master-detail">
      <slot name="list" />
      <div class="inspector">
        <slot v-if="selected" name="detail" />
        <slot v-else name="empty" />
      </div>
    </div>
  </PageLayout>
</template>

<style scoped>
.master-detail { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 32px; }
.inspector { border-left: 1px solid var(--gray-6); padding-left: 32px; min-width: 0; }
@media (max-width: 640px) {
  .master-detail { grid-template-columns: minmax(0, 1fr); }
  .inspector { border-left: 0; border-top: 1px solid var(--gray-6); padding: 24px 0 0; }
}
</style>
