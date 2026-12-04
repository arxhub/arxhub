<script setup lang="ts">
import { actionMenu, ActionMenuHost, modals, ModalsProvider, Toaster } from '@arxhub/uikit/core'
import { onBeforeUnmount } from 'vue'

// Mount below the fixture's providers so surfaces opened imperatively receive its local ports.
onBeforeUnmount(() => {
  modals.closeAll()
  actionMenu.close()
})
</script>

<template>
  <ModalsProvider />
  <ActionMenuHost />
  <Toaster />
</template>
