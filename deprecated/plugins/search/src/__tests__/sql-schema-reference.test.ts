import type { SqlReadOnlyResult, SqlRow } from '@arxhub/sql'
import { expect, test } from 'vitest'
import { loadSchemaReference } from '../ui/sql-schema-reference'

test('schema cache belongs to its reader and retries failures', async () => {
  let calls = 0
  let failed = true
  const reader = {
    async readOnly<R = SqlRow>(): Promise<SqlReadOnlyResult<R>> {
      calls++
      if (failed) return { ok: false, code: null, position: null, message: 'offline', durationMs: 0 }
      return { ok: true, rows: [], fields: [], rowCount: 0, truncated: false, durationMs: 0 }
    },
  }
  expect((await loadSchemaReference(reader)).ok).toBe(false)
  failed = false
  expect((await loadSchemaReference(reader)).ok).toBe(true)
  await loadSchemaReference(reader)
  expect(calls).toBe(2)
  await loadSchemaReference({ readOnly: reader.readOnly })
  expect(calls).toBe(3)
})
