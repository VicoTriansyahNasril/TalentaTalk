import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { setAccessToken } from '../auth/session'
import { json, mockApi, renderApp, tokenResponse } from '../test/fetchMock'
import { setViewport } from '../test/viewport'

const base = {
  'POST /v1/auth/refresh': () => json(tokenResponse('org_admin')),
  'GET /health': () => json({ status: 'ok', version: '0.1.0' }),
  'GET /v1/talents': () => json({ items: [], next_cursor: null }),
}

afterEach(() => {
  vi.unstubAllGlobals()
  setAccessToken(null)
})

describe('Layout', () => {
  it('shows the navigation permanently on desktop', async () => {
    setViewport(1280)
    mockApi(base)
    renderApp('/')
    expect(await screen.findByRole('heading', { name: 'Halo, Sari' })).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Buka navigasi' })).not.toBeInTheDocument()
    expect(screen.getByRole('link', { name: 'Talenta' })).toBeVisible()
    expect(screen.getByRole('button', { name: 'Keluar' })).toHaveTextContent('Keluar')
  })

  it('hides the navigation behind a menu button at 360 px and closes it after navigating', async () => {
    setViewport(360)
    mockApi(base)
    const { router } = renderApp('/')
    expect(await screen.findByRole('heading', { name: 'Halo, Sari' })).toBeInTheDocument()
    // The temporary drawer starts closed (kept mounted but hidden).
    expect(screen.queryByRole('link', { name: 'Talenta' })).not.toBeInTheDocument()

    await userEvent.click(screen.getByRole('button', { name: 'Buka navigasi' }))
    const nav = await screen.findByRole('navigation', { name: 'Navigasi utama' })
    await userEvent.click(within(nav).getByRole('link', { name: 'Talenta' }))
    expect(router.state.location.pathname).toBe('/talents')
    expect(await screen.findByRole('table', { name: 'Daftar talenta' })).toBeInTheDocument()
    await vi.waitFor(() => expect(screen.queryByRole('navigation', { name: 'Navigasi utama' })).not.toBeInTheDocument())
    // Logout stays reachable as an icon button.
    expect(screen.getByRole('button', { name: 'Keluar' })).toBeInTheDocument()
  })

  it('keeps tables horizontally scrollable with a minimum width on phones', async () => {
    setViewport(360)
    mockApi(base)
    renderApp('/talents')
    const table = await screen.findByRole('table', { name: 'Daftar talenta' })
    expect(getComputedStyle(table).minWidth).toBe('640px')
    expect(getComputedStyle(table.parentElement!).overflowX).toBe('auto')
  })
})
