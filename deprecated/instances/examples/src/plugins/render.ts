import type { Component } from 'vue'
import ExampleFrame from '../ExampleFrame.vue'

export function renderPlugin(frame: 'desktop' | 'mobile', component: Component, fixture: Record<string, unknown> = {}) {
  return () => ({
    components: { ExampleFrame, Surface: component },
    setup: () => ({ frame, fixture }),
    template: '<ExampleFrame :frame="frame"><Surface v-bind="fixture" /></ExampleFrame>',
  })
}
