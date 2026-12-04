import type { Logger } from '@arxhub/logger'
import { displayNameOf } from '@arxhub/plugin-documents'
import { DocumentsUiKey, type DocumentsUiServices } from '@arxhub/plugin-documents/ui'
import { provide, type Ref, shallowRef } from 'vue'

export const fixtureLogger: Logger = {
  debug() {},
  info() {},
  warn() {},
  error() {},
  child() {
    return fixtureLogger
  },
}

export function localFiles(initial: Record<string, string | Uint8Array>, failure = false) {
  const bytes = new Map(
    Object.entries(initial).map(([path, value]) => [path, typeof value === 'string' ? new TextEncoder().encode(value) : value]),
  )
  return {
    bytes,
    async read(path: string) {
      if (failure) throw new Error('Локальный пример: чтение недоступно. Данные не изменены.')
      const value = bytes.get(path)
      if (!value) throw new Error(`Local fixture has no file: ${path}`)
      return Uint8Array.from(value)
    },
    async write(path: string, value: Uint8Array) {
      bytes.set(path, Uint8Array.from(value))
    },
    async exists(path: string) {
      return bytes.has(path)
    },
    async head(path: string) {
      return { size: (await this.read(path)).byteLength, createdAt: 0, modifiedAt: 0 }
    },
  }
}

export function provideLocalDocuments(path?: Ref<string>, files?: ReturnType<typeof localFiles>): DocumentsUiServices {
  const services: DocumentsUiServices = {
    logger: fixtureLogger,
    documents: {
      nav: shallowRef(null),
      displayName: (value) => displayNameOf(value, true, (name) => /\.(arx|md|sheet)$/.test(name)),
      async renameObject(oldPath, name) {
        const parent = oldPath.includes('/') ? oldPath.slice(0, oldPath.lastIndexOf('/') + 1) : ''
        const next = `${parent}${name}`
        if (files?.bytes.has(oldPath)) {
          files.bytes.set(next, await files.read(oldPath))
          files.bytes.delete(oldPath)
        }
        if (path?.value === oldPath) path.value = next
        return next
      },
      iconFor: () => 'lu:file-text',
      registerOpenView: () => () => {},
      registerViewBar: () => () => {},
      async freePath(parent, name, extension) {
        return `${parent ? `${parent}/` : ''}${name}${extension}`
      },
    },
  }
  provide(DocumentsUiKey, services)
  return services
}
