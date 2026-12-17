import { describe, expect, it } from 'vitest'
import { applyOrder, moveItem } from './reorder'

describe('moveItem', () => {
  it('moveItem swaps neighbours and clamps at edges', () => {
    expect(moveItem(['a', 'b', 'c'], 0, 1)).toEqual(['b', 'a', 'c'])
    expect(moveItem(['a', 'b', 'c'], 2, -1)).toEqual(['a', 'c', 'b'])
    expect(moveItem(['a', 'b', 'c'], 0, -1)).toEqual(['a', 'b', 'c'])
    expect(moveItem(['a', 'b', 'c'], 2, 1)).toEqual(['a', 'b', 'c'])
    const ids = ['a', 'b']
    expect(moveItem(ids, 0, 1)).not.toBe(ids)
    expect(ids).toEqual(['a', 'b'])
  })

  it('applyOrder renumbers positions', () => {
    const items = [
      { id: 'a', position: 1 },
      { id: 'b', position: 2 },
    ]
    expect(applyOrder(items, ['b', 'a'])).toEqual([
      { id: 'b', position: 1 },
      { id: 'a', position: 2 },
    ])
  })
})
