import type { components } from '../api/schema'

export type Me = components['schemas']['MeResponse']
export type Role = components['schemas']['Role']
export type TokenResponse = components['schemas']['TokenResponse']

export const API_URL: string = import.meta.env.VITE_API_URL ?? 'http://localhost:8200'

/**
 * Web session model: the access token lives only in memory (lost on reload), the refresh
 * token only in the HttpOnly `tt_refresh` cookie set by the API. `X-Client: web` tells the
 * API to use the cookie and forces a CORS preflight for cross-site requests.
 */
let accessToken: string | null = null
let inflight: Promise<TokenResponse | null> | null = null
const expiredListeners = new Set<() => void>()

export const getAccessToken = () => accessToken
export const setAccessToken = (token: string | null) => {
  accessToken = token
}

export function onSessionExpired(listener: () => void): () => void {
  expiredListeners.add(listener)
  return () => expiredListeners.delete(listener)
}

export function notifySessionExpired() {
  accessToken = null
  expiredListeners.forEach((l) => l())
}

function authRequest(path: string, body: unknown): Request {
  return new Request(`${API_URL}${path}`, {
    method: 'POST',
    credentials: 'include',
    headers: { 'Content-Type': 'application/json', 'X-Client': 'web' },
    body: JSON.stringify(body),
  })
}

/** Single-flight: concurrent callers share one refresh request (the token rotates). */
export function refreshSession(): Promise<TokenResponse | null> {
  inflight ??= (async () => {
    try {
      const res = await globalThis.fetch(authRequest('/v1/auth/refresh', {}))
      if (!res.ok) {
        accessToken = null
        return null
      }
      const data = (await res.json()) as TokenResponse
      accessToken = data.access_token
      return data
    } catch {
      return null
    } finally {
      inflight = null
    }
  })()
  return inflight
}

export type LoginFailure = { kind: 'invalid' } | { kind: 'rate_limited'; retryAfter: number } | { kind: 'network' }

export class LoginError extends Error {
  readonly failure: LoginFailure
  constructor(failure: LoginFailure) {
    super(failure.kind)
    this.failure = failure
  }
}

export function loginErrorMessage(failure: LoginFailure): string {
  switch (failure.kind) {
    case 'invalid':
      return 'Email atau password salah.'
    case 'rate_limited':
      return `Terlalu banyak percobaan. Coba lagi dalam ${Math.max(1, Math.ceil(failure.retryAfter / 60))} menit.`
    case 'network':
      return 'Tidak dapat terhubung ke server. Coba lagi.'
  }
}

export async function loginRequest(
  email: string,
  password: string,
): Promise<{ ok: true; data: TokenResponse } | { ok: false; error: LoginFailure }> {
  let res: Response
  try {
    res = await globalThis.fetch(authRequest('/v1/auth/login', { email, password }))
  } catch {
    return { ok: false, error: { kind: 'network' } }
  }
  if (res.ok) {
    const data = (await res.json()) as TokenResponse
    accessToken = data.access_token
    return { ok: true, data }
  }
  if (res.status === 429) {
    return { ok: false, error: { kind: 'rate_limited', retryAfter: Number(res.headers.get('Retry-After') ?? 60) } }
  }
  return { ok: false, error: { kind: res.status === 401 ? 'invalid' : 'network' } }
}

export async function logoutRequest(): Promise<void> {
  try {
    await globalThis.fetch(authRequest('/v1/auth/logout', {}))
  } finally {
    accessToken = null
  }
}
