<script setup lang="ts">
import { useTemplateRef } from 'vue'
import { useShellFrame } from '../hooks/useShellFrame'
import IconButton from './IconButton.vue'
import ScrollArea from './ScrollArea.vue'

defineProps<{
  floatingAction?: { label: string; icon: string; disabled?: boolean }
  title?: string
  description?: string
  // Mono facts about where the page comes from — a file name, a field count. Joined with a rule.
  meta?: string[]
}>()

defineEmits<{ action: [] }>()
const body = useTemplateRef('body')
defineExpose({
  get viewport() {
    return body.value?.viewport
  },
})
const touch = useShellFrame() === 'mobile'
</script>

<template>
  <div class="page" :class="{ touch, 'has-fab': floatingAction }">
    <header v-if="title || $slots.title || description || meta?.length || $slots.leading || $slots.actions" class="header" :class="{ 'with-leading': $slots.leading, 'with-actions': $slots.actions }">
      <div class="title-row" :class="{ 'with-leading': $slots.leading }">
        <slot name="leading" />
        <slot name="title"><h1 v-if="title" class="title">{{ title }}</h1></slot>
        <div v-if="$slots.actions" class="actions">
          <slot name="actions" />
        </div>
      </div>
      <p v-if="description" class="description">{{ description }}</p>
      <div v-if="meta?.length" class="meta">
        <template v-for="(entry, index) in meta" :key="entry">
          <span v-if="index > 0" class="sep">|</span>
          <span>{{ entry }}</span>
        </template>
      </div>
    </header>

    <ScrollArea ref="body" class="body" content-class="body-content">
      <slot />
    </ScrollArea>

    <IconButton v-if="floatingAction" class="fab" size="fab" :icon="floatingAction.icon" :aria-label="floatingAction.label"
      :disabled="floatingAction.disabled" @click="$emit('action')" />
    <footer v-if="$slots.footer" class="footer">
      <slot name="footer" />
    </footer>
  </div>
</template>

<style scoped>
/* One frame for every full-height page — settings sections, mini-app screens — so padding and heading
   weight cannot drift page by page. No measure: a page fills the width it is given, and the pages that
   are lists or tables were the ones a prose column starved. */
.page {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  font-family: var(--font-sans);
}

.header {
  flex-shrink: 0;
  padding: 24px 24px 20px;
}

.page.touch .header {
  padding: var(--space-2) var(--size-xs-half);
}

.page.touch .title-row {
  min-height: var(--size-xl);
  align-items: center;
}

.page.touch .header.with-actions { padding-inline-end: 0; }
.page.touch .with-actions .title-row { flex-wrap: nowrap; column-gap: var(--space-2); }
.page.touch .with-actions .actions { min-width: 0; gap: 0; }
.page.touch .title { overflow-wrap: anywhere; }

/* Icon targets supply their own optical inset; horizontal header padding would double it. */
.page.touch .header.with-leading {
  padding: var(--space-2) var(--size-xs-half) var(--space-2) 0;
}

.title-row {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: 16px;
}

.title {
  margin: 0;
  font-size: var(--font-size-xl);
  font-weight: var(--font-weight-semibold);
  letter-spacing: var(--letter-spacing-tight);
  color: var(--gray-12);
}

.title-row.with-leading {
  flex-wrap: nowrap;
  align-items: center;
  gap: 8px;
}

.with-leading .title {
  flex: 1;
  min-width: 0;
}

.actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.description {
  margin: 8px 0 0;
  max-width: 62ch;
  font-size: var(--font-size-sm);
  line-height: var(--line-height-relaxed);
  color: var(--gray-11);
}

.page.touch .description {
  font-size: var(--font-size-md);
}

.meta {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 12px;
  font-family: var(--font-mono);
  font-size: var(--font-size-xs);
  color: var(--gray-9);
}

.sep {
  color: var(--gray-6);
}

.body {
  flex: 1;
}

.body :deep(.body-content) {
  padding: 0 24px 32px;
}

.page.touch .body :deep(.body-content) {
  padding: 0 16px 24px;
}

.page.has-fab { position: relative; }
.fab { position: absolute; inset-inline-end: var(--size-xs-half); inset-block-end: var(--size-xs-half); }
.page.touch.has-fab .body :deep(.body-content) { padding-bottom: calc(var(--size-xl-plus) + 2 * var(--size-xs-half)); }

/* Pinned, so a long page never hides its own actions below the fold. */
.footer {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-shrink: 0;
  padding: 12px 24px;
  border-top: 1px solid var(--gray-6);
  background: var(--gray-2);
}

.page.touch .footer {
  padding: 12px 16px;
}
</style>
