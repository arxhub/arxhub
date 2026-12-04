import { copyFile, cp, mkdir } from 'node:fs/promises'

const site = new URL('../target/site/', import.meta.url)
const browser = new URL('pglite/', site)
const vendor = new URL('vendor/', browser)
const installed = new URL('../app/web/node_modules/@electric-sql/pglite/', import.meta.url)

await mkdir(vendor, { recursive: true })
await copyFile(new URL('pglite.html', import.meta.url), new URL('pglite.html', site))
for (const file of ['browser.mjs', 'setup.sql', 'verify.sql']) {
  await copyFile(new URL(file, import.meta.url), new URL(file, browser))
}
await cp(new URL('dist/', installed), new URL('dist/', vendor), { recursive: true })
await copyFile(new URL('LICENSE', installed), new URL('LICENSE', vendor))
console.log('Packaged PGlite at target/site/pglite.html')
