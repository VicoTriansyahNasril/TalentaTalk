import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { setAccessToken } from '../../auth/session'
import { json, mockApi, renderApp, tokenResponse } from '../../test/fetchMock'

const qid = (i: number) => `0193f000-0000-7000-8000-${String(i).padStart(12, '0')}`
const question = (i: number, position: number, active = true) => ({
  id: qid(i),
  scope: 'organization',
  question: `Pertanyaan ${i}`,
  position_tag: null,
  active,
  position,
})

const base = {
  'POST /v1/auth/refresh': () => json(tokenResponse('org_admin')),
  'GET /health': () => json({ status: 'ok', version: '0.1.0' }),
}

afterEach(() => {
  vi.unstubAllGlobals()
  setAccessToken(null)
})

describe('InterviewQuestionsPage', () => {
  it('reorders and toggles active', async () => {
    let list = [question(1, 1), question(2, 2)]
    const mock = mockApi({
      ...base,
      'GET /v1/interview-questions': () => json(list),
      'PUT /v1/interview-questions/order': () => {
        list = [question(2, 1), question(1, 2)]
        return json(list)
      },
      [`PATCH /v1/interview-questions/${qid(2)}`]: () => {
        list = [question(2, 1, false), question(1, 2)]
        return json(list[0])
      },
    })
    renderApp('/materials/interview-questions')
    const table = await screen.findByRole('table', { name: 'Daftar pertanyaan wawancara' })
    await within(table).findByText('Pertanyaan 1')
    expect(mock.last('GET /v1/interview-questions')!.url).toContain('scope=organization')

    await userEvent.click(within(table).getByRole('button', { name: 'Naikkan pertanyaan 2' }))
    await vi.waitFor(() => {
      const rows = within(table).getAllByRole('row').slice(1)
      expect(within(rows[0]).getByText('Pertanyaan 2')).toBeInTheDocument()
    })
    expect(await mock.last('PUT /v1/interview-questions/order')!.json()).toEqual({ ids: [qid(2), qid(1)] })

    await userEvent.click(within(table).getByRole('switch', { name: 'Aktif pertanyaan 1' }))
    await vi.waitFor(() =>
      expect(within(table).getByRole('switch', { name: 'Aktif pertanyaan 1' })).not.toBeChecked(),
    )
    expect(await mock.last(`PATCH /v1/interview-questions/${qid(2)}`)!.json()).toEqual({ active: false })
  })
})
