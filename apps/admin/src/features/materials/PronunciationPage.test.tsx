import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { api } from '../../api/client'
import { setAccessToken } from '../../auth/session'
import { json, mockApi, renderApp, tokenResponse } from '../../test/fetchMock'

const item = (i: number, overrides: Record<string, unknown> = {}) => ({
  id: `0193f000-0000-7000-8000-${String(i).padStart(12, '0')}`,
  scope: 'organization',
  kind: 'word',
  category: 'æ',
  text: `kata-${i}`,
  ipa: 'kæt',
  meaning: null,
  definition: null,
  difficulty: 'medium',
  created_at: '2026-12-17T08:00:00Z',
  updated_at: '2026-12-17T08:00:00Z',
  ...overrides,
})

const base = {
  'POST /v1/auth/refresh': () => json(tokenResponse('org_admin')),
  'GET /health': () => json({ status: 'ok', version: '0.1.0' }),
}

afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  setAccessToken(null)
})

describe('PronunciationPage', () => {
  it('lists items and filters by kind', async () => {
    const mock = mockApi({
      ...base,
      'GET /v1/pronunciation-items': (req) =>
        json({
          items:
            new URL(req.url).searchParams.get('kind') === 'word'
              ? [item(1)]
              : [item(1), item(2, { kind: 'phoneme', text: 'æ' })],
          next_cursor: null,
        }),
    })
    renderApp('/materials/pronunciation')
    const table = await screen.findByRole('table', { name: 'Daftar materi pengucapan' })
    expect(await within(table).findByText('Fonem')).toBeInTheDocument()
    await userEvent.selectOptions(screen.getByLabelText('Jenis'), 'word')
    await vi.waitFor(() => expect(within(table).queryByText('Fonem')).not.toBeInTheDocument())
    expect(within(table).getByText('kata-1')).toBeInTheDocument()
    const filtered = mock.calls.filter((c) => new URL(c.url).searchParams.get('kind') === 'word')
    expect(filtered).toHaveLength(1)
  })

  it('create dialog requires IPA', async () => {
    const mock = mockApi({
      ...base,
      'GET /v1/pronunciation-items': () => json({ items: [], next_cursor: null }),
      'POST /v1/pronunciation-items': () => json(item(9, { text: 'cat' }), 201),
    })
    renderApp('/materials/pronunciation')
    await userEvent.click(await screen.findByRole('button', { name: 'Tambah materi' }))
    const dialog = await screen.findByRole('dialog')
    await userEvent.type(within(dialog).getByLabelText('Kategori'), 'æ')
    await userEvent.type(within(dialog).getByLabelText('Teks'), 'cat')
    await userEvent.click(within(dialog).getByRole('button', { name: 'Simpan' }))
    expect(await within(dialog).findByText('Wajib diisi')).toBeInTheDocument()
    expect(mock.count('POST /v1/pronunciation-items')).toBe(0)

    await userEvent.type(within(dialog).getByLabelText('IPA'), 'kæt')
    await userEvent.click(within(dialog).getByRole('button', { name: 'Simpan' }))
    await vi.waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
    const sent = await mock.last('POST /v1/pronunciation-items')!.json()
    expect(sent).toMatchObject({ kind: 'word', category: 'æ', text: 'cat', ipa: 'kæt', difficulty: 'medium' })
  })

  it('global items are read-only for org admins', async () => {
    mockApi({
      ...base,
      'GET /v1/pronunciation-items': () =>
        json({ items: [item(1, { text: 'milik-org' }), item(2, { text: 'milik-global', scope: 'global' })], next_cursor: null }),
    })
    renderApp('/materials/pronunciation')
    const table = await screen.findByRole('table', { name: 'Daftar materi pengucapan' })
    await within(table).findByText('milik-global')
    expect(within(table).getByText('Global')).toBeInTheDocument()
    expect(within(table).getByRole('button', { name: 'Ubah milik-org' })).toBeInTheDocument()
    expect(within(table).queryByRole('button', { name: 'Ubah milik-global' })).not.toBeInTheDocument()
    expect(within(table).queryByRole('button', { name: 'Hapus milik-global' })).not.toBeInTheDocument()
  })

  it('import shows row errors table', async () => {
    mockApi({ ...base, 'GET /v1/pronunciation-items': () => json({ items: [], next_cursor: null }) })
    // jsdom's FormData cannot be read by Node's Request, so the upload is stubbed at the client.
    const report = {
      title: 'Validation Failed',
      status: 422,
      errors: [
        { row: 3, field: 'ipa', message: 'Wajib diisi' },
        { row: 4, field: 'text', message: 'Teks duplikat dengan baris 2' },
      ],
    }
    const post = vi
      .spyOn(api, 'POST')
      .mockResolvedValue({ error: report, response: new Response(null, { status: 422 }) } as never)
    renderApp('/materials/pronunciation')
    await userEvent.click(await screen.findByRole('button', { name: 'Impor' }))
    const dialog = await screen.findByRole('dialog')
    const file = new File(['kind,category,text,ipa\n'], 'materi.csv', { type: 'text/csv' })
    await userEvent.upload(within(dialog).getByLabelText('Berkas impor'), file)
    await userEvent.click(within(dialog).getByRole('button', { name: 'Impor' }))
    const errors = await within(dialog).findByRole('table', { name: 'Kesalahan impor' })
    const rows = within(errors).getAllByRole('row')
    expect(rows).toHaveLength(3)
    expect(within(rows[1]).getByText('IPA')).toBeInTheDocument()
    expect(within(rows[2]).getByText('Teks duplikat dengan baris 2')).toBeInTheDocument()
    expect(post.mock.calls[0][0]).toBe('/v1/pronunciation-items/import')
  })
})
