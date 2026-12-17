/** Moves the id at `index` by `delta` (−1 up, +1 down); out-of-range moves return the list unchanged. */
export function moveItem(ids: readonly string[], index: number, delta: number): string[] {
  const target = index + delta
  const next = [...ids]
  if (index < 0 || index >= ids.length || target < 0 || target >= ids.length) return next
  ;[next[index], next[target]] = [next[target], next[index]]
  return next
}

/** Reorders `items` to follow `ids` and renumbers positions 1..n. */
export function applyOrder<T extends { id: string; position: number }>(items: readonly T[], ids: readonly string[]): T[] {
  const byId = new Map(items.map((i) => [i.id, i]))
  return ids.flatMap((id, i) => {
    const item = byId.get(id)
    return item ? [{ ...item, position: i + 1 }] : []
  })
}
