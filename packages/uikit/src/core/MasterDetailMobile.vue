<script setup lang="ts">
import IconButton from './IconButton.vue'
import PageLayout from './PageLayout.vue'

defineProps<{ title: string; detailTitle?: string; description?: string; selected: boolean; backLabel: string }>()
const emit = defineEmits<{ back: [] }>()
</script>

<template>
  <PageLayout :title="selected ? detailTitle || title : title" :description="selected ? undefined : description">
    <template v-if="selected" #leading><IconButton icon="lu:arrow-left" size="xl" :aria-label="backLabel" @click="emit('back')" /></template>
    <template v-if="selected && $slots['detail-actions']" #actions><slot name="detail-actions" /></template>
    <slot v-if="selected" name="detail" />
    <slot v-else name="list" />
    <template v-if="selected && $slots['detail-footer']" #footer><slot name="detail-footer" /></template>
  </PageLayout>
</template>
