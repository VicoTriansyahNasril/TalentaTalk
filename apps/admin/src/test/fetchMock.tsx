import { QueryClient } from '@tanstack/react-query'
import { render } from '@testing-library/react'
import { RouterProvider, createMemoryRouter } from 'react-router'
import { vi } from 'vitest'
import { AppProviders } from '../App'
import { routes } from '../app/router'

type Handler = (req: Request, nth: number) => Response | Promise<Response>

/** Stubs global fetch with handlers keyed by "METHOD /path"; unmatched routes return 404. */
export function mockApi(handlers: Record<string, Handler>) {
  const calls: Request[] = []
  const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const req = input instanceof Request ? input : new Request(input, init)
    calls.push(req.clone())
    const key = `${req.method} ${new URL(req.url).pathname}`
    const nth = calls.filter((c) => `${c.method} ${new URL(c.url).pathname}` === key).length
    const handler = handlers[key]
    return handler ? handler(req, nth) : new Response(null, { status: 404 })
  })
  vi.stubGlobal('fetch', fetchMock)
  return {
    calls,
    count: (key: string) => calls.filter((c) => `${c.method} ${new URL(c.url).pathname}` === key).length,
    last: (key: string) => [...calls].reverse().find((c) => `${c.method} ${new URL(c.url).pathname}` === key),
  }
}

export const json = (body: unknown, status = 200, headers?: Record<string, string>) =>
  Response.json(body, { status, headers })

export const unauthorized = () => json({ title: 'Unauthorized', status: 401 }, 401)

export function tokenResponse(role: 'org_admin' | 'platform_admin' | 'talent' = 'org_admin', token = 'access-1') {
  return {
    access_token: token,
    token_type: 'Bearer',
    expires_in: 900,
    user: {
      id: '0193f000-0000-7000-8000-000000000001',
      name: 'Sari',
      email: 'sari@acme.test',
      role,
      organization: role === 'platform_admin' ? null : { id: '0193f000-0000-7000-8000-0000000000aa', name: 'Acme' },
    },
  }
}

export function renderApp(path = '/') {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  const router = createMemoryRouter(routes, { initialEntries: [path] })
  render(
    <AppProviders client={client}>
      <RouterProvider router={router} />
    </AppProviders>,
  )
  return { router, client }
}
