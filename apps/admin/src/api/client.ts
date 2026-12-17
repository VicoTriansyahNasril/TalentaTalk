import createClient from 'openapi-fetch'
import type { paths } from './schema'

export const API_URL = import.meta.env.VITE_API_URL ?? 'http://localhost:8200'

/** Typed client generated from contracts/openapi.json (`npm run gen:api`). */
export const api = createClient<paths>({
  baseUrl: API_URL,
  // Resolve fetch at call time so tests and interceptors can replace it.
  fetch: (request) => globalThis.fetch(request),
})
