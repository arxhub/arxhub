import { expect, it, vi } from 'vitest'
import { createEditSession } from '../ui/edit-controller'

it('serializes writes against acknowledged records and retries a failed write against the last acknowledgement', async () => {
  const first = { id: 'one', title: 'old' }
  const write = vi.fn(async (value: { title: string }, previous: typeof first) => {
    if (value.title === 'fail') throw new Error('disk')
    return { ...previous, ...value }
  })
  const session = createEditSession(first, write)
  const one = session.save({ title: 'one' })
  const two = session.save({ title: 'two' })
  await Promise.all([one, two])
  expect(write.mock.calls[1][1].title).toBe('one')
  await expect(session.save({ title: 'fail' })).rejects.toThrow('disk')
  await session.save({ title: 'retry' })
  expect(write.mock.calls[3][1].title).toBe('two')
  expect(session.current.title).toBe('retry')
})
