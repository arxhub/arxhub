<script setup lang="ts">
import { useShellFrame } from '@arxhub/uikit/hooks'
import { createPrototype } from './controller'
import DesktopPrototype from './DesktopPrototype.vue'
import MobilePrototype from './MobilePrototype.vue'

const props = defineProps<{ empty: boolean }>()
const prototype = createPrototype(props.empty)
const surface = useShellFrame() === 'mobile' ? MobilePrototype : DesktopPrototype
</script>

<template><component :is="surface" :c="prototype" /></template>
