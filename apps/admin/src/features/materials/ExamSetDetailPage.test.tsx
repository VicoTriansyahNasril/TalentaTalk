import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { setAccessToken } from '../../auth/session'
import { json, mockApi, renderApp, tokenResponse } from '../../test/fetchMock'

const SET_ID = '0193f000-0000-7000-8000-0000000000e1'
const itemId = (i: number) => `0193f000-0000-7000-8000-${String(i).padStart(12, '0')}`

function detail(order: number[], overrides: Record<string, unknown> = {}) {
  return {
    id: SET_ID,
    scope: 'organization',
    category: 'Umum',
    title: 'Ujian 1',
    active: true,
    item_count: order.length,
    created_at: '2026-12-17T08:00:00Z',
    items: order.map((i, idx) => ({ id: itemId(i), sentence: `Kalimat ${i}`, ipa: 'x', position: idx + 1 })),
    ...overrides,
  }
}

const base = {
  'POST /v1/auth/refresh': () => json(tokenResponse('org_admin')),
  'GET /health': () => json({ status: 'ok', version: '0.1.0' }),
}

afterEach(() => {
  vi.unstubAllGlobals()
  setAccessToken(null)
})

function sentences() {
  const table = screen.getByRole('table', { name: 'Daftar soal' })
  return within(table)
    .getAllByRole('row')
    .slice(1)
    .map((r) => within(r).getAllByRole('cell')[1].textContent)
}

describe('ExamSetDetailPage', () => {
  it('moves an item down and sends the full order', async () => {
    const mock = mockApi({
      ...base,
      [`GET /v1/exam-sets/${SET_ID}`]: (_req, nth) => json(nth === 1 ? detail([1, 2, 3]) : detail([2, 1, 3])),
      [`PUT /v1/exam-sets/${SET_ID}/items/order`]: () => json(detail([2, 1, 3])),
    })
    renderApp(`/materials/exam-sets/${SET_ID}`)
    await screen.findByText('Kalimat 1')
    expect(sentences()).toEqual(['Kalimat 1', 'Kalimat 2', 'Kalimat 3'])
    await userEvent.click(screen.getByRole('button', { name: 'Turunkan soal 1' }))
    await vi.waitFor(() => expect(sentences()).toEqual(['Kalimat 2', 'Kalimat 1', 'Kalimat 3']))
    const sent = await mock.last(`PUT /v1/exam-sets/${SET_ID}/items/order`)!.json()
    expect(sent).toEqual({ ids: [itemId(2), itemId(1), itemId(3)] })
  })

  it('toggles active', async () => {
    const mock = mockApi({
      ...base,
      [`GET /v1/exam-sets/${SET_ID}`]: (_req, nth) => json(detail([1], { active: nth === 1 })),
      [`PATCH /v1/exam-sets/${SET_ID}`]: () => json(detail([1], { active: false })),
    })
    renderApp(`/materials/exam-sets/${SET_ID}`)
    const toggle = await screen.findByRole('switch', { name: 'Aktif' })
    expect(toggle).toBeChecked()
    await userEvent.click(toggle)
    await vi.waitFor(() => expect(screen.getByRole('switch', { name: 'Aktif' })).not.toBeChecked())
    expect(await mock.last(`PATCH /v1/exam-sets/${SET_ID}`)!.json()).toEqual({ active: false })
  })

  it('stale order shows conflict message and refetches', async () => {
    const mock = mockApi({
      ...base,
      // Someone else appended an item meanwhile: the refetch returns 3 items.
      [`GET /v1/exam-sets/${SET_ID}`]: (_req, nth) => json(nth === 1 ? detail([1, 2]) : detail([1, 2, 3])),
      [`PUT /v1/exam-sets/${SET_ID}/items/order`]: () =>
        json({ title: 'Conflict', status: 409, detail: 'Urutan sudah berubah, muat ulang' }, 409),
    })
    renderApp(`/materials/exam-sets/${SET_ID}`)
    await screen.findByText('Kalimat 1')
    await userEvent.click(screen.getByRole('button', { name: 'Turunkan soal 1' }))
    expect(await screen.findByText('Urutan sudah berubah, muat ulang')).toBeInTheDocument()
    expect(await screen.findByText('Kalimat 3')).toBeInTheDocument()
    expect(sentences()).toEqual(['Kalimat 1', 'Kalimat 2', 'Kalimat 3'])
    expect(mock.count(`GET /v1/exam-sets/${SET_ID}`)).toBeGreaterThanOrEqual(2)
  })
})
