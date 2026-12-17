import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { api } from '../../api/client'
import { setAccessToken } from '../../auth/session'
import { json, mockApi, renderApp, tokenResponse } from '../../test/fetchMock'

const talent = (i: number) => ({
  id: `0193f000-0000-7000-8000-${String(i).padStart(12, '0')}`,
  name: `Talenta ${i}`,
  email: `t${i}@acme.test`,
  active: i !== 2,
  created_at: '2026-12-17T08:00:00Z',
})

const base = {
  'POST /v1/auth/refresh': () => json(tokenResponse('org_admin')),
  'GET /health': () => json({ status: 'ok', version: '0.1.0' }),
}

afterEach(() => {
  vi.unstubAllGlobals()
  setAccessToken(null)
})

describe('TalentsPage', () => {
  it('lists talents and loads more', async () => {
    mockApi({
      ...base,
      'GET /v1/talents': (req) =>
        new URL(req.url).searchParams.get('cursor')
          ? json({ items: [talent(3)], next_cursor: null })
          : json({ items: [talent(1), talent(2)], next_cursor: talent(2).id }),
    })
    renderApp('/talents')
    const table = await screen.findByRole('table', { name: 'Daftar talenta' })
    expect(await within(table).findByText('Talenta 1')).toBeInTheDocument()
    expect(within(table).getByText('Nonaktif')).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Muat lebih banyak' }))
    expect(await within(table).findByText('Talenta 3')).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Muat lebih banyak' })).not.toBeInTheDocument()
  })

  it('search filters via query param', async () => {
    const mock = mockApi({
      ...base,
      'GET /v1/talents': (req) =>
        json({
          items: new URL(req.url).searchParams.get('q') === 'budi' ? [] : [talent(1)],
          next_cursor: null,
        }),
    })
    renderApp('/talents')
    await screen.findByText('Talenta 1')
    await userEvent.type(screen.getByLabelText('Cari nama atau email'), 'budi')
    expect(await screen.findByText('Tidak ada talenta yang cocok.')).toBeInTheDocument()
    const searched = mock.calls.filter((c) => new URL(c.url).searchParams.get('q') === 'budi')
    expect(searched).toHaveLength(1)
  })

  it('create dialog validates email and shows duplicates from the API', async () => {
    const mock = mockApi({
      ...base,
      'GET /v1/talents': () => json({ items: [], next_cursor: null }),
      'POST /v1/talents': () => json({ title: 'Conflict', status: 409, detail: 'Email sudah terdaftar' }, 409),
    })
    renderApp('/talents')
    await userEvent.click(await screen.findByRole('button', { name: 'Tambah talenta' }))
    const dialog = await screen.findByRole('dialog')
    await userEvent.type(within(dialog).getByLabelText('Nama'), 'Budi')
    await userEvent.type(within(dialog).getByLabelText('Email'), 'bukan-email')
    await userEvent.type(within(dialog).getByLabelText('Kata sandi awal'), 'rahasia-123')
    await userEvent.click(within(dialog).getByRole('button', { name: 'Simpan' }))
    expect(await within(dialog).findByText('Email tidak valid')).toBeInTheDocument()
    expect(mock.count('POST /v1/talents')).toBe(0)

    await userEvent.clear(within(dialog).getByLabelText('Email'))
    await userEvent.type(within(dialog).getByLabelText('Email'), 'budi@acme.test')
    await userEvent.click(within(dialog).getByRole('button', { name: 'Simpan' }))
    expect(await within(dialog).findByText('Email sudah terdaftar')).toBeInTheDocument()
    const sent = await mock.last('POST /v1/talents')!.json()
    expect(sent).toEqual({ name: 'Budi', email: 'budi@acme.test', password: 'rahasia-123' })
  })

  it('import shows row errors table', async () => {
    mockApi({ ...base, 'GET /v1/talents': () => json({ items: [], next_cursor: null }) })
    // jsdom's FormData/Blob cannot be read by Node's Request inside Vitest (real browsers are
    // fine), so the upload is stubbed at the typed-client boundary.
    const report = {
      title: 'Validation Failed',
      status: 422,
      errors: [
        { row: 4, field: 'email', message: 'Email sudah terdaftar di organisasi ini' },
        { row: 5, field: 'password', message: 'Minimal 8 karakter' },
      ],
    }
    const post = vi
      .spyOn(api, 'POST')
      .mockResolvedValue({ error: report, response: new Response(null, { status: 422 }) } as never)
    renderApp('/talents')
    await userEvent.click(await screen.findByRole('button', { name: 'Impor' }))
    const dialog = await screen.findByRole('dialog')
    const file = new File(['name,email,password\n'], 'talenta.csv', { type: 'text/csv' })
    await userEvent.upload(within(dialog).getByLabelText('Berkas impor'), file)
    await userEvent.click(within(dialog).getByRole('button', { name: 'Impor' }))
    const errors = await within(dialog).findByRole('table', { name: 'Kesalahan impor' })
    const rows = within(errors).getAllByRole('row')
    expect(rows).toHaveLength(3)
    expect(within(rows[1]).getByText('4')).toBeInTheDocument()
    expect(within(rows[1]).getByText('Email sudah terdaftar di organisasi ini')).toBeInTheDocument()
    expect(within(rows[2]).getByText('Kata sandi')).toBeInTheDocument()
    const [path, init] = post.mock.calls[0] as unknown as [string, { body: FormData }]
    expect(path).toBe('/v1/talents/import')
    expect((init.body.get('file') as File).name).toBe('talenta.csv')
    post.mockRestore()
  })

  it('import shows the generic conflict without row details', async () => {
    mockApi({ ...base, 'GET /v1/talents': () => json({ items: [], next_cursor: null }) })
    const detail = 'Sebagian email tidak dapat dipakai. Periksa kembali alamat email di berkas lalu unggah ulang.'
    const post = vi.spyOn(api, 'POST').mockResolvedValue({
      error: { title: 'Conflict', status: 409, detail },
      response: new Response(null, { status: 409 }),
    } as never)
    renderApp('/talents')
    await userEvent.click(await screen.findByRole('button', { name: 'Impor' }))
    const dialog = await screen.findByRole('dialog')
    const file = new File(['name,email,password\n'], 'talenta.csv', { type: 'text/csv' })
    await userEvent.upload(within(dialog).getByLabelText('Berkas impor'), file)
    await userEvent.click(within(dialog).getByRole('button', { name: 'Impor' }))
    expect(await within(dialog).findByText(detail)).toBeInTheDocument()
    expect(within(dialog).queryByRole('table', { name: 'Kesalahan impor' })).not.toBeInTheDocument()
    post.mockRestore()
  })
})
