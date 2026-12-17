import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { setAccessToken } from '../../auth/session'
import { json, mockApi, renderApp, tokenResponse } from '../../test/fetchMock'

const base = {
  'POST /v1/auth/refresh': () => json(tokenResponse('org_admin')),
  'GET /health': () => json({ status: 'ok', version: '0.1.0' }),
}

afterEach(() => {
  vi.unstubAllGlobals()
  setAccessToken(null)
})

describe('TopicsPage', () => {
  it('creates a topic with level', async () => {
    const topic = {
      id: '0193f000-0000-7000-8000-000000000001',
      scope: 'organization',
      title: 'Liburan',
      description: null,
      level: 'advanced',
      created_at: '2026-12-17T08:00:00Z',
    }
    const mock = mockApi({
      ...base,
      'GET /v1/conversation-topics': (_req, nth) => json({ items: nth === 1 ? [] : [topic], next_cursor: null }),
      'POST /v1/conversation-topics': () => json(topic, 201),
    })
    renderApp('/materials/topics')
    expect(await screen.findByText('Belum ada topik percakapan.', {}, { timeout: 3000 })).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Tambah topik' }))
    const dialog = await screen.findByRole('dialog')
    await userEvent.type(within(dialog).getByLabelText('Judul'), 'Liburan')
    await userEvent.selectOptions(within(dialog).getByLabelText('Level'), 'advanced')
    await userEvent.click(within(dialog).getByRole('button', { name: 'Simpan' }))
    await vi.waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
    expect(await mock.last('POST /v1/conversation-topics')!.json()).toEqual({
      title: 'Liburan',
      description: '',
      level: 'advanced',
    })
    const table = screen.getByRole('table', { name: 'Daftar topik percakapan' })
    expect(await within(table).findByText('Mahir')).toBeInTheDocument()
  })
})
