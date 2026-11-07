<script setup lang="ts">
import { Badge, Button, modals, PageLayout, Row, Switch } from '@arxhub/uikit/core'
import { useShellFrame } from '@arxhub/uikit/hooks'
import { computed, reactive, ref } from 'vue'
import { t } from '../i18n/messages'
import { pluginDescription, pluginLabel } from '../plugin-label'
import { usePluginsSettings } from './plugins-settings-context'

const context = usePluginsSettings()
const { policy, plugins } = context
const mobile = useShellFrame() === 'mobile'

// The policy is plain storage, so the switches keep their own reactive mirror of it.
const enabled = reactive<Record<string, boolean>>(Object.fromEntries(plugins.map((it) => [it.name, !policy.isDisabled(it.name)])))

// A switch takes effect on the next boot: create()/configure() have already run and there is no
// plugin-unload model, so the honest thing is to ask for a restart rather than fake a live reload.
const pending = ref(false)
const anyDisabled = computed(() => plugins.some((it) => !it.essential && !enabled[it.name]))

function toggle(name: string, value: boolean): void {
  enabled[name] = value
  policy.setEnabled(name, value)
  pending.value = true
}

function restart(): void {
  context.restart()
}

function setMaintenance(on: boolean): void {
  policy.setMaintenance(on)
  restart()
}

function confirmMaintenance(): void {
  modals.openConfirmModal({
    title: t('page.confirmTitle'),
    content: t('page.confirmText'),
    labels: { confirm: t('page.confirm'), cancel: t('page.cancel') },
    onConfirm: () => setMaintenance(true),
  })
}

function reset(): void {
  policy.clear()
  context.restart()
}
</script>

<template>
  <PageLayout :title="t('page.title')" :description="t('page.description')">
    <div class="plugins-body" :class="{ touch: mobile }">
      <section v-if="context.maintenance" class="banner">
        <div>
          <p class="banner-title">{{ t('page.bannerTitle') }}</p>
          <p class="hint">{{ t('page.bannerHint') }}</p>
        </div>
        <Button @click="setMaintenance(false)">{{ t('page.leave') }}</Button>
      </section>

      <section class="block">
        <h3 class="block-title">{{ t('page.installed') }}</h3>
        <p class="hint">{{ t('page.installedHint') }}</p>

        <ul class="list">
          <li v-for="plugin in plugins" :key="plugin.name" class="plugin-item">
            <Row plain :wrap="!!pluginDescription(plugin)">
              <div class="row-text">
                <p class="row-title">
                  <span class="name">{{ pluginLabel(plugin.name) }}</span>
                  <span class="version">{{ plugin.version }}</span>
                  <Badge v-if="plugin.essential">{{ t('page.essential') }}</Badge>
                  <Badge v-else-if="!plugin.enabled && enabled[plugin.name]" variant="warning">{{ t('page.notRunning') }}</Badge>
                </p>
                <p v-if="pluginDescription(plugin)" class="hint">{{ pluginDescription(plugin) }}</p>
              </div>
              <template #trailing>
                <Switch
                  :model-value="plugin.essential || enabled[plugin.name]"
                  :disabled="plugin.essential"
                  :aria-label="t('page.enable', { name: pluginLabel(plugin.name) })"
                  :data-testid="`plugin-switch-${plugin.name}`"
                  @update:model-value="toggle(plugin.name, $event)"
                />
              </template>
            </Row>
          </li>
        </ul>

        <div v-if="pending" class="pending" role="status">
          <span class="hint">{{ t('page.pending') }}</span>
          <Button @click="restart">{{ t('page.restartNow') }}</Button>
        </div>
      </section>

      <section class="block">
        <h3 class="block-title">{{ t('page.recovery') }}</h3>
        <p class="hint">{{ t('page.recoveryHint') }}</p>
        <div class="row-actions">
          <Button v-if="!context.maintenance" variant="secondary" @click="confirmMaintenance">
            {{ t('page.enterMaintenance') }}
          </Button>
          <Button v-if="anyDisabled || context.maintenance" variant="secondary" @click="reset">
            {{ t('page.reset') }}
          </Button>
        </div>
      </section>
    </div>
  </PageLayout>
</template>

<style scoped>
.banner + .block,
.block + .block {
  margin-top: 24px;
}

.block {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.block-title {
  margin: 0;
  font-size: var(--font-size-sm);
  font-weight: var(--font-weight-medium);
  color: var(--gray-12);
}

.hint {
  margin: 0;
  font-size: var(--font-size-xs);
  color: var(--gray-11);
}

.plugins-body.touch .hint {
  font-size: var(--font-size-sm);
}

.plugins-body.touch .block-title {
  font-size: var(--font-size-md);
}

.banner {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 12px;
  border: 1px solid var(--warning-6);
  border-radius: var(--radius-sm);
  background: var(--warning-2);
}

.banner-title {
  margin: 0;
  font-size: var(--font-size-sm);
  font-weight: var(--font-weight-medium);
  color: var(--warning-11);
}

.list {
  display: flex;
  flex-direction: column;
  margin: 0;
  padding: 0;
  list-style: none;
}

.plugin-item + .plugin-item {
  border-top: 1px solid var(--gray-4);
}

.row-text {
  flex: 1;
  min-width: 0;
}

.row-title {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  margin: 0;
  font-size: var(--font-size-sm);
  color: var(--gray-12);
}

.version {
  font-size: var(--font-size-xs);
  color: var(--gray-11);
}

.pending {
  display: flex;
  align-items: center;
  gap: 12px;
  padding-top: 8px;
}

.row-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: 4px;
}
</style>
