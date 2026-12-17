import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { setAccessToken } from '../../auth/session'
import { json, mockApi, renderApp, tokenResponse } from '../../test/fetchMock'
import { setViewport } from '../../test/viewport'

const T1 = '0193f000-0000-7000-8000-0000000000c1'
const T2 = '0193f000-0000-7000-8000-0000000000c2'

const days = Array.from({ length: 14 }, (_, i) => ({
  date: `2026-12-${String(4 + i).padStart(2, '0')}`,
  practice: i === 13 ? 3 : 0,
  exams: i === 13 ? 1 : 0,
  conversations: i === 12 ? 2 : 0,
}))

export const overview = {
  totals: {
    talents: 12,
    active_talents: 10,
    pronunciation_items: 40,
    exam_sets: 3,
    conversation_topics: 5,
    interview_questions: 7,
  },
  active_learners_7d: 4,
  activity: days,
  recent: [
    {
      id: '0193f000-0000-7000-8000-0000000000f1',
      talent_id: T1,
      talent_name: 'Ana',
      kind: 'exam',
      title: 'Ujian 1',
      status: 'completed',
      score: 82.5,
      at: '2026-12-17T08:00:00Z',
    },
  ],
  top_active: [
    { talent_id: T2, name: 'Budi', activities: 9, last_active_at: '2026-12-17T08:00:00Z' },
    { talent_id: T1, name: 'Ana', activities: 4, last_active_at: '2026-12-16T08:00:00Z' },
  ],
  top_scoring: [{ talent_id: T1, name: 'Ana', average_score: 90, scored_attempts: 3 }],
}

const base = {
  'POST /v1/auth/refresh': () => json(tokenResponse('org_admin')),
  'GET /health': () => json({ status: 'ok', version: '0.1.0' }),
}

afterEach(() => {
  vi.unstubAllGlobals()
  setAccessToken(null)
})

describe('DashboardPage', () => {
  it('shows totals, activity, top lists and recent activity', async () => {
    mockApi({ ...base, 'GET /v1/analytics/overview': () => json(overview) })
    const { router } = renderApp('/')
    expect(await screen.findByText('10 aktif')).toBeInTheDocument()
    expect(screen.getByText('10 aktif').previousElementSibling).toHaveTextContent('12')
    expect(screen.getByText('55')).toBeInTheDocument()
    const table = screen.getByRole('table', { name: 'Aktivitas 14 hari terakhir' })
    expect(within(table).getAllByRole('row')).toHaveLength(15)
    const active = screen.getByRole('region', { name: 'Paling aktif (30 hari)' })
    expect(within(active).getAllByRole('link').map((l) => l.textContent)).toEqual(['Budi', 'Ana'])
    const scoring = screen.getByRole('region', { name: 'Skor tertinggi (30 hari)' })
    expect(within(scoring).getByText('Rata-rata 90.0 dari 3 latihan')).toBeInTheDocument()
    const recent = screen.getByRole('region', { name: 'Aktivitas terbaru' })
    expect(within(recent).getByText('Ujian')).toBeInTheDocument()
    expect(within(recent).getByText('· skor 82.5')).toBeInTheDocument()
    await userEvent.click(within(active).getByRole('link', { name: 'Budi' }))
    expect(router.state.location.pathname).toBe(`/talents/${T2}`)
  })

  it('has empty states for a new organization', async () => {
    mockApi({
      ...base,
      'GET /v1/analytics/overview': () =>
        json({ ...overview, recent: [], top_active: [], top_scoring: [], active_learners_7d: 0 }),
    })
    renderApp('/')
    expect(await screen.findByText('Belum ada talenta dengan minimal 3 latihan bernilai.')).toBeInTheDocument()
    expect(screen.getAllByText('Belum ada aktivitas.')).toHaveLength(2)
  })

  it('shows the organization count to platform admins', async () => {
    const mock = mockApi({
      ...base,
      'POST /v1/auth/refresh': () => json(tokenResponse('platform_admin')),
      'GET /v1/organizations': () => json({ items: [{ id: 'o1' }, { id: 'o2' }], next_cursor: null }),
    })
    renderApp('/')
    expect(await screen.findByText('2')).toBeInTheDocument()
    expect(mock.count('GET /v1/analytics/overview')).toBe(0)
  })

  it('stacks the cards on a 360 px screen', async () => {
    setViewport(360)
    mockApi({ ...base, 'GET /v1/analytics/overview': () => json(overview) })
    renderApp('/')
    expect(await screen.findByText('10 aktif')).toBeInTheDocument()
    expect(screen.getByRole('region', { name: 'Aktivitas terbaru' })).toBeVisible()
    expect(screen.getByRole('button', { name: 'Buka navigasi' })).toBeInTheDocument()
  })
})
