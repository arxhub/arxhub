import React, { useCallback, useEffect, useRef, useState } from 'react'
import { AddonPanel, Button, Form } from 'storybook/internal/components'
import { addons, useStorybookApi, useStorybookState } from 'storybook/manager-api'
import { styled } from 'storybook/theming'
import { ru as text } from '../src/i18n/ru'
import { REVIEW_API, type ReviewAnchor, type ReviewComment, type ReviewDraft, type ReviewStatus } from './contract'
import {
  REVIEW_EVENTS,
  REVIEW_PANEL_ID,
  type ReviewCapturedEvent,
  type ReviewErrorEvent,
  type ReviewSelectedEvent,
  type ReviewStateEvent,
} from './events'

const Content = styled.section(({ theme }) => ({
  padding: 16,
  display: 'grid',
  gap: 16,
  color: theme.color.defaultText,
  fontFamily: theme.typography.fonts.base,
  fontSize: theme.typography.size.s2,
  '& p': { margin: 0, whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' },
  '& code': { overflowWrap: 'anywhere' },
  '& article': { display: 'grid', gap: 8, borderTop: `1px solid ${theme.appBorderColor}`, paddingTop: 16 },
  '& form': { display: 'grid', gap: 8 },
  '& a': { color: theme.color.secondary },
}))
const Actions = styled.div({ display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: 8 })
const statuses: ReviewStatus[] = ['open', 'fixed', 'closed']
const statusText = { open: text.reviewOpen, fixed: text.reviewFixed, closed: text.reviewClosed }
const actionText = { open: text.reviewReopen, fixed: text.reviewMarkFixed, closed: text.reviewClose }

async function request<T>(path = '', init?: RequestInit): Promise<T> {
  const response = await fetch(`${REVIEW_API}${path}`, init)
  const body = await response.json()
  if (!response.ok) throw new Error(body.error || text.reviewRequestFailed)
  return body as T
}

type Capture = ReviewCapturedEvent['snapshot']
interface PendingCapture {
  requestId: string
  storyId: string
  resolve: (snapshot: Capture) => void
  reject: (reason: Error) => void
  timer: ReturnType<typeof setTimeout>
}

export function ReviewPanel({ active: tabActive }: { active: boolean }) {
  const api = useStorybookApi()
  const state = useStorybookState()
  const panelVisible = state.layout.panelPosition === 'bottom' ? state.layout.bottomPanelHeight > 0 : state.layout.rightPanelWidth > 0
  const active = tabActive && api.getSelectedPanel() === REVIEW_PANEL_ID && state.layout.showPanel !== false && panelVisible
  const storyId = state.storyId || ''
  const story = api.getCurrentStoryData()
  const storyTitle = story?.title || ''
  const storyName = story?.name || ''
  const channel = addons.getChannel()
  const [comments, setComments] = useState<ReviewComment[]>([])
  const [anchor, setAnchor] = useState<ReviewAnchor | null>(null)
  const [draft, setDraft] = useState('')
  const [error, setError] = useState('')
  const [ready, setReady] = useState(false)
  const [available, setAvailable] = useState(false)
  const [selecting, setSelecting] = useState(false)
  const [busy, setBusy] = useState(false)
  const current = useRef({ storyId, active })
  current.current = { storyId, active }
  const previousStory = useRef(storyId)
  // Cancelling a selection must not discard the pending comments load.
  const lifecycle = useRef(0)
  const generation = useRef(0)
  const pending = useRef<PendingCapture | null>(null)
  const operation = useRef<AbortController | null>(null)
  const textarea = useRef<HTMLTextAreaElement>(null)

  const isCurrent = useCallback((id: string, version: number) => {
    return current.current.active && current.current.storyId === id && generation.current === version
  }, [])

  const cancelCapture = useCallback((reason: string) => {
    if (!pending.current) return
    clearTimeout(pending.current.timer)
    pending.current.reject(new Error(reason))
    pending.current = null
  }, [])

  const load = useCallback(async () => {
    const version = lifecycle.current
    const id = storyId
    const valid = () => current.current.active && current.current.storyId === id && lifecycle.current === version
    setError('')
    try {
      const list = await request<ReviewComment[]>()
      if (!valid()) return
      setComments(list)
      setAvailable(true)
    } catch {
      if (!valid()) return
      setAvailable(false)
      setError(text.reviewUnavailable)
    }
  }, [storyId])

  useEffect(() => {
    if (previousStory.current !== storyId) {
      previousStory.current = storyId
      setAnchor(null)
      setDraft('')
      setError('')
    }
    setReady(false)
    setSelecting(false)
    setBusy(false)
    const valid = (event: { storyId: string }) => current.current.active && event.storyId === current.current.storyId
    const onState = (event: ReviewStateEvent) => {
      if (!valid(event)) return
      setReady(event.ready)
      setSelecting(event.selecting)
      setAnchor(event.anchor)
    }
    const onSelected = (event: ReviewSelectedEvent) => {
      if (!valid(event)) return
      setAnchor(event.anchor)
      setSelecting(false)
    }
    const onCancelled = (event: { storyId: string }) => {
      if (!valid(event)) return
      generation.current += 1
      cancelCapture(text.cancel)
      operation.current?.abort()
      setSelecting(false)
      setBusy(false)
    }
    const onCaptured = (event: ReviewCapturedEvent) => {
      const request = pending.current
      if (!valid(event) || !request || event.requestId !== request.requestId || event.storyId !== request.storyId) return
      clearTimeout(request.timer)
      pending.current = null
      request.resolve(event.snapshot)
    }
    const onError = (event: ReviewErrorEvent) => {
      if (!valid(event)) return
      if (event.requestId) {
        if (event.requestId !== pending.current?.requestId) return
        cancelCapture(event.error)
      } else setError(event.error)
    }
    channel.on(REVIEW_EVENTS.state, onState)
    channel.on(REVIEW_EVENTS.selected, onSelected)
    channel.on(REVIEW_EVENTS.cancelled, onCancelled)
    channel.on(REVIEW_EVENTS.captured, onCaptured)
    channel.on(REVIEW_EVENTS.error, onError)
    if (active && storyId) {
      channel.emit(REVIEW_EVENTS.hello, { storyId })
      void load()
    }
    return () => {
      lifecycle.current += 1
      generation.current += 1
      channel.emit(REVIEW_EVENTS.cancel, { storyId })
      cancelCapture(text.cancel)
      operation.current?.abort()
      channel.off(REVIEW_EVENTS.state, onState)
      channel.off(REVIEW_EVENTS.selected, onSelected)
      channel.off(REVIEW_EVENTS.cancelled, onCancelled)
      channel.off(REVIEW_EVENTS.captured, onCaptured)
      channel.off(REVIEW_EVENTS.error, onError)
    }
  }, [active, storyId, channel, load, cancelCapture])

  useEffect(() => {
    if (anchor && active) textarea.current?.focus()
  }, [anchor, active])

  useEffect(() => {
    if (!active || (!selecting && !anchor && !busy)) return
    const cancelOnEscape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      event.preventDefault()
      generation.current += 1
      cancelCapture(text.cancel)
      operation.current?.abort()
      setAnchor(null)
      setSelecting(false)
      setBusy(false)
      channel.emit(REVIEW_EVENTS.clear, { storyId })
    }
    window.addEventListener('keydown', cancelOnEscape)
    return () => window.removeEventListener('keydown', cancelOnEscape)
  }, [active, selecting, anchor, busy, storyId, channel, cancelCapture])

  function capture(): Promise<Capture> {
    const requestId = crypto.randomUUID()
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => cancelCapture(text.reviewCaptureFailed), 20000)
      pending.current = { requestId, storyId, resolve, reject, timer }
      channel.emit(REVIEW_EVENTS.capture, { storyId, requestId })
    })
  }

  async function save() {
    if (!anchor || !draft.trim() || busy || !ready) return
    const id = storyId
    const version = generation.current
    const controller = new AbortController()
    operation.current = controller
    setBusy(true)
    setError('')
    try {
      const snapshot = await capture()
      if (!isCurrent(id, version)) return
      const payload: ReviewDraft = { ...snapshot, storyId: id, storyTitle, storyName, comment: draft.trim() }
      const comment = await request<ReviewComment>('', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
        signal: controller.signal,
      })
      if (!isCurrent(id, version)) return
      setComments((list) => [...list, comment])
      setDraft('')
      setAnchor(null)
      channel.emit(REVIEW_EVENTS.clear, { storyId: id })
    } catch (reason) {
      if (isCurrent(id, version)) setError(`${text.reviewSaveFailed} ${reason instanceof Error ? reason.message : ''}`)
    } finally {
      if (isCurrent(id, version)) setBusy(false)
    }
  }

  async function changeStatus(comment: ReviewComment, status: ReviewStatus) {
    const id = storyId
    const version = generation.current
    const controller = new AbortController()
    operation.current = controller
    setBusy(true)
    setError('')
    try {
      const updated = await request<ReviewComment>(`/${comment.id}`, {
        method: 'PATCH',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ status }),
        signal: controller.signal,
      })
      if (isCurrent(id, version)) setComments((list) => list.map((item) => (item.id === updated.id ? updated : item)))
    } catch (reason) {
      if (isCurrent(id, version)) setError(`${text.reviewRequestFailed} ${reason instanceof Error ? reason.message : ''}`)
    } finally {
      if (isCurrent(id, version)) setBusy(false)
    }
  }

  const visible = comments.filter((comment) => comment.storyId === storyId)
  return (
    <AddonPanel active={active}>
      <Content aria-label={text.reviewComments}>
        <p>
          {storyTitle} / {storyName}
        </p>
        {error && <p role="alert">{error}</p>}
        {!available && <Button onClick={() => void load()}>{text.reviewRetry}</Button>}
        <Actions>
          <Button
            disabled={!available || !ready || busy || selecting}
            onClick={() => {
              setError('')
              setSelecting(true)
              channel.emit(REVIEW_EVENTS.select, { storyId })
            }}
          >
            {text.reviewSelectElement}
          </Button>
          {selecting && (
            <React.Fragment>
              <p role="status">{text.reviewSelectHint}</p>
              <Button onClick={() => channel.emit(REVIEW_EVENTS.cancel, { storyId })}>{text.cancel}</Button>
            </React.Fragment>
          )}
        </Actions>
        {(anchor || draft) && (
          <Form
            onSubmit={(event) => {
              event.preventDefault()
              void save()
            }}
          >
            {anchor ? (
              <code>
                {anchor.tag}: {anchor.text.slice(0, 100)}
              </code>
            ) : (
              <p>{text.reviewSelectElement}</p>
            )}
            <label htmlFor="review-comment">{text.reviewComment}</label>
            <Form.Textarea
              id="review-comment"
              ref={textarea}
              value={draft}
              onChange={(event) => setDraft(event.currentTarget.value)}
              minRows={3}
              maxLength={10000}
              disabled={busy}
              required
            />
            <Button type="submit" disabled={!anchor || !available || !ready || busy || !draft.trim()}>
              {busy ? text.reviewSaving : text.reviewSave}
            </Button>
          </Form>
        )}
        {!visible.length && <p>{text.reviewNoComments}</p>}
        {visible.map((comment) => (
          <article key={comment.id}>
            <p>{comment.comment}</p>
            <p>{statusText[comment.status]}</p>
            <code>
              {comment.anchor.tag}: {comment.anchor.text.slice(0, 100)}
            </code>
            <a href={`${REVIEW_API}/${comment.id}/screenshot`} target="_blank" rel="noopener">
              {text.reviewScreenshot}
            </a>
            <Actions>
              <Button
                disabled={!ready || busy}
                onClick={() => {
                  setError('')
                  channel.emit(REVIEW_EVENTS.locate, { storyId, selector: comment.anchor.selector })
                }}
              >
                {text.reviewLocate}
              </Button>
              {statuses
                .filter((status) => status !== comment.status)
                .map((status) => (
                  <Button key={status} disabled={busy} onClick={() => void changeStatus(comment, status)}>
                    {actionText[status]}
                  </Button>
                ))}
            </Actions>
          </article>
        ))}
      </Content>
    </AddonPanel>
  )
}
