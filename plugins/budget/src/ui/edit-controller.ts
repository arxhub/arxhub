// Every write uses the acknowledged record, never the snapshot from when the editor opened.
export function createEditSession<T, Input>(initial: T, write: (input: Input, previous: T) => Promise<T>) {
  let current = initial
  let pending = Promise.resolve()
  return {
    get current() {
      return current
    },
    save(input: Input): Promise<T> {
      const result = pending.then(async () => {
        current = await write(input, current)
        return current
      })
      pending = result.then(
        () => undefined,
        () => undefined,
      )
      return result
    },
  }
}
