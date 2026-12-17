import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { setAccessToken } from '../../auth/session'
import { json, mockApi, renderApp, tokenResponse } from '../../test/fetchMock'
import { setViewport } from '../../test/viewport'

const T = '0193f000-0000-7000-8000-0000000000c1'
const EXAM = '0193f000-0000-7000-8000-0000000000e1'
const CONV = '0193f000-0000-7000-8000-0000000000d1'

const stats = {
  placement: { status: 'completed', level: 'intermediate', score: 62 },
  practice: { scored: 8, average_score: 74.25, best_score: 95 },
  exams: { completed: 2, average_score: 80, best_score: 90, latest_score: 90 },
  conversations: { conversations: 1, interviews: 2, average_wpm: 118.6 },
  activity: { active_days_30: 5, streak_days: 2, last_active_at: '2026-12-17T08:00:00Z', daily: [] },
}

const item = (id: string, kind: string, title: string, extra: Record<string, unknown> = {}) => ({
  id,
  kind,
  title,
  status: 'completed',
  score: null,
  wpm: null,
  level: null,
  at: '2026-12-17T08:00:00Z',
  ...extra,
})

const base = {
  'POST /v1/auth/refresh': () => json(tokenResponse('org_admin')),
  'GET /health': () => json({ status: 'ok', version: '0.1.0' }),
  [`GET /v1/talents/${T}`]: () =>
    json({ id: T, name: 'Ana', email: 'ana@acme.test', active: true, created_at: '2026-12-01T00:00:00Z', baseline_score: 62 }),
  [`GET /v1/talents/${T}/progress`]: () => json(stats),
}

afterEach(() => {
  vi.unstubAllGlobals()
  setAccessToken(null)
})

describe('TalentProgressPage', () => {
  it('shows statistics and pages through the filtered history', async () => {
    const mock = mockApi({
      ...base,
      [`GET /v1/talents/${T}/history`]: (req) => {
        const url = new URL(req.url)
        if (url.searchParams.get('kind') === 'interview')
          return json({ items: [item(CONV, 'interview', 'Simulasi wawancara', { wpm: 120 })], next_cursor: null })
        if (url.searchParams.get('cursor'))
          return json({ items: [item('p1', 'practice', 'think', { status: 'done', score: 70 })], next_cursor: null })
        return json({ items: [item(EXAM, 'exam', 'Ujian 1', { score: 88 })], next_cursor: EXAM })
      },
    })
    renderApp(`/talents/${T}`)
    expect(await screen.findByRole('heading', { name: 'Ana' })).toBeInTheDocument()
    expect(await screen.findByText('Menengah')).toBeInTheDocument()
    expect(screen.getByText('74.3')).toBeInTheDocument()
    expect(screen.getByText('119 kpm')).toBeInTheDocument()
    const table = screen.getByRole('table', { name: 'Riwayat talenta' })
    expect(await within(table).findByRole('link', { name: 'Ujian 1' })).toHaveAttribute('href', `/talents/${T}/exams/${EXAM}`)
    await userEvent.click(screen.getByRole('button', { name: 'Muat lagi' }))
    expect(await within(table).findByText('think')).toBeInTheDocument()
    expect(within(table).queryByRole('link', { name: 'think' })).not.toBeInTheDocument()

    await userEvent.click(screen.getByRole('button', { name: 'Wawancara' }))
    expect(await within(table).findByRole('link', { name: 'Simulasi wawancara' })).toHaveAttribute(
      'href',
      `/talents/${T}/conversations/${CONV}`,
    )
    expect(within(table).getByText('120 kpm')).toBeInTheDocument()
    expect(new URL(mock.last(`GET /v1/talents/${T}/history`)!.url).searchParams.get('kind')).toBe('interview')
  })

  it('shows an exam result with answers and weak phonemes', async () => {
    mockApi({
      ...base,
      [`GET /v1/talents/${T}/exam-sessions/${EXAM}`]: () =>
        json({
          id: EXAM,
          exam_set_id: null,
          purpose: 'exam',
          title: 'Ujian 1',
          category: 'Umum',
          status: 'completed',
          item_count: 2,
          answered_count: 1,
          score: 44,
          level: null,
          started_at: '2026-12-17T08:00:00Z',
          finished_at: '2026-12-17T08:05:00Z',
          completed_at: '2026-12-17T08:06:00Z',
          answers: [
            {
              position: 1,
              sentence: 'Think big.',
              ipa: 'θɪŋk bɪɡ',
              outcome: 'scored',
              attempt: { score: 88, spoken_ipa: 'tɪŋk bɪɡ' },
            },
            { position: 2, sentence: 'Thank you.', ipa: 'θæŋk ju', outcome: 'unanswered', attempt: null },
          ],
          result: {
            score: 44,
            level: null,
            scored: 1,
            skipped: 1,
            failed: 0,
            weak_phonemes: [{ phoneme: 'θ', errors: 1, occurrences: 2, error_rate: 0.5 }],
          },
        }),
    })
    renderApp(`/talents/${T}/exams/${EXAM}`)
    expect(await screen.findByRole('heading', { name: 'Ujian: Ujian 1' })).toBeInTheDocument()
    expect(screen.getByText('44.0')).toBeInTheDocument()
    expect(screen.getByText('/θ/ 1/2')).toBeInTheDocument()
    const rows = within(screen.getByRole('table', { name: 'Jawaban' })).getAllByRole('row')
    expect(within(rows[1]).getByText('/tɪŋk bɪɡ/')).toBeInTheDocument()
    expect(within(rows[2]).getByText('Dilewati')).toBeInTheDocument()
  })

  it('shows a conversation transcript and its report', async () => {
    mockApi({
      ...base,
      [`GET /v1/talents/${T}/conversations/${CONV}`]: () =>
        json({
          id: CONV,
          kind: 'interview',
          topic_id: null,
          title: 'Simulasi wawancara',
          level: null,
          status: 'completed',
          user_turns: 1,
          avg_wpm: 120,
          started_at: '2026-12-17T08:00:00Z',
          ended_at: '2026-12-17T08:10:00Z',
          completed_at: '2026-12-17T08:10:05Z',
          context: '',
          questions: ['Tell me about yourself.'],
          turns: [
            { id: 'a', seq: 1, role: 'assistant', input: null, status: 'done', text: 'Tell me about yourself.', model_version: 'template-v1' },
            {
              id: 'b',
              seq: 2,
              role: 'user',
              input: 'audio',
              status: 'done',
              text: 'i am a tester.',
              wpm: 120,
              model_version: 'fake-llm-v1/conv-v1',
              grammar_issues: [{ excerpt: 'i', suggestion: 'I', message: 'Huruf kapital' }],
            },
          ],
          report: {
            user_turns: 1,
            spoken_turns: 1,
            avg_wpm: 120,
            grammar_issue_count: 1,
            grammar_issues: [],
            feedback: { comment: 'Bagus.', strengths: ['Jelas'], improvements: ['Kapital'], model_version: 'fake-llm-v1' },
          },
        }),
    })
    renderApp(`/talents/${T}/conversations/${CONV}`)
    expect(await screen.findByRole('heading', { name: 'Wawancara: Simulasi wawancara' })).toBeInTheDocument()
    expect(screen.getByText('Mode uji')).toBeInTheDocument()
    expect(screen.getByText('Bagus.')).toBeInTheDocument()
    const transcript = screen.getByRole('list', { name: 'Transkrip' })
    expect(transcript.children).toHaveLength(2)
    expect(within(transcript).getByText('"i" → "I": Huruf kapital')).toBeInTheDocument()
    expect(within(transcript).getByText('Talenta · rekaman · 120 kata/menit')).toBeInTheDocument()
  })

  it('keeps the history table scrollable on a 360 px screen and opens from the talent list', async () => {
    setViewport(360)
    mockApi({
      ...base,
      'GET /v1/talents': () =>
        json({ items: [{ id: T, name: 'Ana', email: 'ana@acme.test', active: true, created_at: '2026-12-01T00:00:00Z' }], next_cursor: null }),
      [`GET /v1/talents/${T}/history`]: () => json({ items: [], next_cursor: null }),
    })
    const { router } = renderApp('/talents')
    await userEvent.click(await screen.findByRole('link', { name: 'Ana' }))
    expect(router.state.location.pathname).toBe(`/talents/${T}`)
    const table = await screen.findByRole('table', { name: 'Riwayat talenta' })
    expect(getComputedStyle(table).minWidth).toBe('640px')
    expect(getComputedStyle(table.parentElement!).overflowX).toBe('auto')
    expect(await screen.findByText('Belum ada riwayat.')).toBeInTheDocument()
  })
})
