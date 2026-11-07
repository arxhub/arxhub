<script setup lang="ts">
import { useShellFrame } from '../hooks/useShellFrame'
import MasterDetailDesktop from './MasterDetailDesktop.vue'
import MasterDetailMobile from './MasterDetailMobile.vue'

defineProps<{ title: string; detailTitle?: string; description?: string; selected: boolean; backLabel: string }>()
const emit = defineEmits<{ back: [] }>()
const surface = useShellFrame() === 'mobile' ? MasterDetailMobile : MasterDetailDesktop
</script>

<template>
  <component :is="surface" :title="title" :detail-title="detailTitle" :description="description" :selected="selected" :back-label="backLabel" @back="emit('back')">
    <template v-for="(_, name) in $slots" #[name]="slotProps"><slot :name="name" v-bind="slotProps" /></template>
  </component>
</template>
