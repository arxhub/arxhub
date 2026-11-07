<script setup lang="ts">
import { Button, Dialog } from '@arxhub/uikit/core'
import type { Prototype } from './controller'
import DesktopOverlayContent from './DesktopOverlayContent.vue'
import DesktopPage from './DesktopPage.vue'
import { t } from './messages'
import OverlayActions from './OverlayActions.vue'

defineProps<{ c: Prototype }>()
</script>

<template>
  <main class="desktop-prototype" data-testid="desktop-prototype">
    <DesktopPage :c="c" />
    <Dialog :open="!!c.state.overlay" :title="c.title()" @update:open="!$event && c.back()">
      <DesktopOverlayContent :c="c" />
      <template #footer>
        <Button v-if="c.state.overlay !== 'edit' || !c.existing()" variant="secondary" @click="c.back()">{{ t('back') }}</Button>
        <OverlayActions :c="c" />
      </template>
    </Dialog>
  </main>
</template>

<style scoped>
.desktop-prototype { height: 100dvh; width: 100%; min-width: 0; background: var(--gray-1); color: var(--gray-12); font-family: var(--font-sans); }
</style>
