<script setup lang="ts">
import { BottomSheet, IconButton } from '@arxhub/uikit/core'
import type { Prototype } from './controller'
import { t } from './messages'
import OverlayActions from './OverlayActions.vue'
import OverlayContent from './OverlayContent.vue'
import PageContent from './PageContent.vue'

defineProps<{ c: Prototype }>()
</script>

<template>
  <main class="mobile-prototype" data-testid="mobile-prototype">
    <PageContent :c="c" />
    <BottomSheet :open="!!c.state.overlay" :title="c.title()" :variant="['choose','more','delete','discard'].includes(c.state.overlay) ? 'auto' : 'full'" footer-inset @close="c.back()">
      <template v-if="c.state.overlay !== 'choose'" #leading><IconButton icon="lu:chevron-left" size="xl" :aria-label="t('back')" @click="c.back()" /></template>
      <OverlayContent :c="c" />
      <template #footer><OverlayActions :c="c" /></template>
    </BottomSheet>
  </main>
</template>

<style scoped>
.mobile-prototype { height: 100dvh; width: 100%; min-width: 0; background: var(--gray-1); color: var(--gray-12); font-family: var(--font-sans); }
</style>
