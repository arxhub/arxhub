import type { ReviewAnchor, ReviewDraft } from './contract'

export const REVIEW_PANEL_ID = 'arxhub/review/panel'

export const REVIEW_EVENTS = {
  hello: 'arxhub/review/hello',
  ready: 'arxhub/review/ready',
  state: 'arxhub/review/state',
  select: 'arxhub/review/select',
  cancel: 'arxhub/review/cancel',
  cancelled: 'arxhub/review/cancelled',
  selected: 'arxhub/review/selected',
  capture: 'arxhub/review/capture',
  captured: 'arxhub/review/captured',
  error: 'arxhub/review/error',
  locate: 'arxhub/review/locate',
  clear: 'arxhub/review/clear',
} as const

export interface ReviewStoryEvent {
  storyId: string
}
export interface ReviewStateEvent extends ReviewStoryEvent {
  ready: boolean
  selecting: boolean
  anchor: ReviewAnchor | null
}
export interface ReviewSelectedEvent extends ReviewStoryEvent {
  anchor: ReviewAnchor
}
export interface ReviewCaptureEvent extends ReviewStoryEvent {
  requestId: string
}
export interface ReviewCapturedEvent extends ReviewCaptureEvent {
  snapshot: Pick<ReviewDraft, 'anchor' | 'viewport' | 'theme' | 'frame' | 'screenshot'>
}
export interface ReviewErrorEvent extends ReviewStoryEvent {
  requestId?: string
  error: string
}
export interface ReviewLocateEvent extends ReviewStoryEvent {
  selector: string
}
