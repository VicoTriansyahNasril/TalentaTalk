import { act, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { api } from '../api/client'
import { json, mockApi, renderApp, tokenResponse, unauthorized } from '../test/fetchMock'
import { setAccessToken } from './session'

const health = () => json({ status: 'ok', version: '0.1.0' })

afterEach(() => {
  vi.unstubAllGlobals()
  setAccessToken(null)
})

async function signIn(password = 'rahasia-123') {
  await userEvent.type(await screen.findByLabelText('Email'), 'sari@acme.test')
  await userEvent.type(screen.getByLabelText('Password'), password)
  await userEvent.click(screen.getByRole('button', { name: 'Masuk' }))
}

describe('authentication', () => {
  it('logs in and lands on dashboard', async () => {
    const mock = mockApi({
      'POST /v1/auth/refresh': unauthorized,
      'POST /v1/auth/login': () => json(tokenResponse()),
      'GET /health': health,
    })
    renderApp('/')
    await signIn()
    expect(await screen.findByRole('heading', { name: 'Halo, Sari' })).toBeInTheDocument()
    const login = mock.last('POST /v1/auth/login')!
    expect(login.headers.get('X-Client')).toBe('web')
    expect(login.credentials).toBe('include')
    expect(await login.json()).toEqual({ email: 'sari@acme.test', password: 'rahasia-123' })
    expect(screen.getByRole('link', { name: 'Talenta' })).toBeInTheDocument()
    expect(screen.queryByRole('link', { name: 'Organisasi' })).not.toBeInTheDocument()
  })

  it('shows error on wrong password', async () => {
    mockApi({ 'POST /v1/auth/refresh': unauthorized, 'POST /v1/auth/login': unauthorized })
    renderApp('/login')
    await signIn('salah-salah')
    expect(await screen.findByText('Email atau password salah.')).toBeInTheDocument()
  })

  it('explains rate limiting in minutes', async () => {
    mockApi({
      'POST /v1/auth/refresh': unauthorized,
      'POST /v1/auth/login': () => json({ status: 429 }, 429, { 'Retry-After': '600' }),
    })
    renderApp('/login')
    await signIn()
    expect(await screen.findByText('Terlalu banyak percobaan. Coba lagi dalam 10 menit.')).toBeInTheDocument()
  })

  it('restores the session from the refresh cookie on load', async () => {
    mockApi({ 'POST /v1/auth/refresh': () => json(tokenResponse('platform_admin')), 'GET /health': health })
    renderApp('/')
    expect(await screen.findByRole('heading', { name: 'Halo, Sari' })).toBeInTheDocument()
    expect(screen.getByRole('link', { name: 'Organisasi' })).toBeInTheDocument()
  })

  it('retries once after silent refresh', async () => {
    const mock = mockApi({
      'POST /v1/auth/refresh': () => json(tokenResponse('org_admin', 'access-2')),
      'GET /v1/me': (req) =>
        req.headers.get('Authorization') === 'Bearer access-2' ? json(tokenResponse().user) : unauthorized(),
    })
    setAccessToken('expired-token')
    const [a, b] = await Promise.all([api.GET('/v1/me'), api.GET('/v1/me')])
    expect(a.data?.name).toBe('Sari')
    expect(b.data?.name).toBe('Sari')
    expect(mock.count('POST /v1/auth/refresh')).toBe(1)
  })

  it('redirects to login when refresh fails', async () => {
    mockApi({
      'POST /v1/auth/refresh': (_req, nth) => (nth === 1 ? json(tokenResponse()) : unauthorized()),
      'GET /v1/me': unauthorized,
      'GET /health': health,
    })
    renderApp('/')
    expect(await screen.findByRole('heading', { name: 'Halo, Sari' })).toBeInTheDocument()
    await act(async () => {
      await api.GET('/v1/me')
    })
    expect(await screen.findByText('Sesi berakhir, silakan masuk kembali.')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Masuk' })).toBeInTheDocument()
  })
})
