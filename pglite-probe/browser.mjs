import { pg_trgm } from './vendor/dist/contrib/pg_trgm.js'
import { unaccent } from './vendor/dist/contrib/unaccent.js'
import { PGlite } from './vendor/dist/index.js'

const write = document.querySelector('#write')
const check = document.querySelector('#check')
const status = document.querySelector('#status')

async function run(script, success) {
  write.disabled = check.disabled = true
  status.textContent = 'Opening the local database…'
  try {
    const response = await fetch(new URL(script, import.meta.url))
    if (!response.ok) throw new Error(`Could not load ${script} (HTTP ${response.status})`)
    const sql = await response.text()
    const db = await PGlite.create({ dataDir: 'idb://arxhub-pglite-probe', extensions: { pg_trgm, unaccent } })
    try {
      await db.exec(sql)
    } finally {
      await db.close()
    }
    status.textContent = success
  } catch (error) {
    status.textContent = `Database check failed. ${error.message}`
  } finally {
    write.disabled = check.disabled = false
  }
}

write.addEventListener('click', () => run('setup.sql', 'Wrote both titles to IndexedDB. You can reload the page now.'))
check.addEventListener('click', () => run('verify.sql', 'Found “Hôtel” after reopening IndexedDB with pg_trgm and unaccent.'))
status.textContent = 'Ready.'
write.disabled = check.disabled = false
