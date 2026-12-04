<script setup lang="ts">
import { BottomSheet, Button, Dropdown, Field, Icon, MenuItem, Row } from '@arxhub/uikit/core'
import { useShellFrame } from '@arxhub/uikit/hooks'
import { ref } from 'vue'

defineProps<{ rowIcon?: string; title: string; label: string; options: { id: string; name: string }[]; value: string; disabled: boolean }>()
const emit = defineEmits<{ select: [id: string] }>()
const mobile = useShellFrame() === 'mobile'
const open = ref(false)
function select(id: string) {
  emit('select', id)
  open.value = false
}
</script>
<template>
  <component :is="rowIcon ? 'div' : Field" v-bind="rowIcon ? { role: 'group', 'aria-label': title } : { label: title }">
    <template v-if="mobile">
      <Row v-if="rowIcon" as="button" type="button" :icon="rowIcon" :label="title" next :disabled="disabled" aria-haspopup="dialog" :aria-expanded="open" @click="open = true"><span class="value">{{ label }}</span></Row>
      <Button v-else variant="secondary" :disabled="disabled" aria-haspopup="dialog" :aria-expanded="open" @click="open = true">{{ label }}<Icon name="lu:chevron-down" /></Button>
      <BottomSheet :open="open" :title="title" @close="open = false">
        <Row v-for="option in options" :key="option.id" as="button" type="button" list :label="option.name" :checked="value === option.id"
          :aria-current="value === option.id ? 'true' : undefined" @click="select(option.id)" />
      </BottomSheet>
    </template>
    <Dropdown v-else>
      <template #trigger><Button variant="secondary" :disabled="disabled">{{ label }}<Icon name="lu:chevron-down" /></Button></template>
      <MenuItem v-for="option in options" :key="option.id" :value="option.id || 'none'" @select="select(option.id)">{{ option.name }}</MenuItem>
    </Dropdown>
    <slot />
  </component>
</template>

<style scoped>
.value { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--gray-11); }
</style>
