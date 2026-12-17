import createClient, { type Middleware } from 'openapi-fetch'
import { API_URL, getAccessToken, notifySessionExpired, refreshSession } from '../auth/session'
import type { paths } from './schema'

export { API_URL }

const retryCopies = new WeakMap<Request, Request>()

/**
 * Adds the bearer token, and on a 401 refreshes the session once (shared across concurrent
 * requests) and replays the original request. A failed refresh ends the session.
 */
export const authMiddleware: Middleware = {
  onRequest({ request }) {
    request.headers.set('X-Client', 'web')
    const token = getAccessToken()
    if (token) request.headers.set('Authorization', `Bearer ${token}`)
    retryCopies.set(request, request.clone())
    return request
  },
  async onResponse({ request, response }) {
    if (response.status !== 401 || new URL(request.url).pathname.startsWith('/v1/auth/')) return response
    const copy = retryCopies.get(request)
    if (!copy || copy.headers.has('X-Retried')) return response
    const session = await refreshSession()
    if (!session) {
      notifySessionExpired()
      return response
    }
    const retry = new Request(copy, { headers: new Headers(copy.headers) })
    retry.headers.set('Authorization', `Bearer ${session.access_token}`)
    retry.headers.set('X-Retried', '1')
    return globalThis.fetch(retry)
  },
}

/** Typed client generated from contracts/openapi.json (`npm run gen:api`). */
export const api = createClient<paths>({
  baseUrl: API_URL,
  credentials: 'include',
  // Resolve fetch at call time so tests and interceptors can replace it.
  fetch: (request) => globalThis.fetch(request),
})
api.use(authMiddleware)

/** Authorization header for requests made outside the typed client (file downloads/uploads). */
export function authHeaders(): Record<string, string> {
  const token = getAccessToken()
  return token ? { Authorization: `Bearer ${token}`, 'X-Client': 'web' } : { 'X-Client': 'web' }
}
