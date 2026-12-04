export const REVIEW_API = '/__arxhub_review'

export type ReviewStatus = 'open' | 'fixed' | 'closed'

export interface ReviewAnchor {
  selector: string
  tag: string
  text: string
  rect: { x: number; y: number; width: number; height: number }
}

export interface ReviewDraft {
  storyId: string
  storyTitle: string
  storyName: string
  comment: string
  anchor: ReviewAnchor
  viewport: { width: number; height: number; devicePixelRatio: number }
  theme: string
  frame: string
  screenshot: string
}

export interface ReviewComment extends Omit<ReviewDraft, 'screenshot'> {
  id: string
  createdAt: string
  updatedAt: string
  status: ReviewStatus
  screenshot: string
}
