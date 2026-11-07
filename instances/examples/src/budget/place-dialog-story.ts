import ExampleFrame from '../ExampleFrame.vue'
import PlaceDialogExample from './PlaceDialogExample.vue'

export function renderPlaceDialog(
  frame: 'desktop' | 'mobile',
  fixture: { editing?: boolean; noCategories?: boolean; saveDelay?: number; failFirst?: boolean } = {},
) {
  return () => ({
    components: { ExampleFrame, PlaceDialogExample },
    setup: () => ({ frame, fixture }),
    template: '<ExampleFrame :frame="frame"><PlaceDialogExample v-bind="fixture" /></ExampleFrame>',
  })
}
