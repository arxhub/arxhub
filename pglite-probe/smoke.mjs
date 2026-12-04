import { mkdtemp, readFile, rm } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const require = createRequire(new URL('../app/web/package.json', import.meta.url))
const { PGlite } = require('@electric-sql/pglite')
const { pg_trgm } = require('@electric-sql/pglite/contrib/pg_trgm')
const { unaccent } = require('@electric-sql/pglite/contrib/unaccent')

const dataDir = await mkdtemp(join(tmpdir(), 'arx-pglite-'))
try {
  for (const script of ['setup.sql', 'verify.sql']) {
    const db = await PGlite.create({ dataDir, extensions: { pg_trgm, unaccent } })
    try {
      await db.exec(await readFile(new URL(script, import.meta.url), 'utf8'))
    } finally {
      await db.close()
    }
  }
  console.log('PGlite reopened the local database and found Hôtel using pg_trgm and unaccent.')
} finally {
  await rm(dataDir, { recursive: true, force: true })
}
