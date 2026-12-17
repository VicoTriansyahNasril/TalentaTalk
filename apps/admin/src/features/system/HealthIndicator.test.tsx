import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { HealthIndicator } from './HealthIndicator'

function renderWithClient() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={client}>
      <HealthIndicator />
    </QueryClientProvider>,
  )
}

describe('HealthIndicator', () => {
  afterEach(() => vi.unstubAllGlobals())

  it('shows the API version when healthy', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => Response.json({ status: 'ok', version: '0.1.0' })),
    )
    renderWithClient()
    expect(await screen.findByText('API online · v0.1.0')).toBeInTheDocument()
  })

  it('shows offline when the API fails', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => {
        throw new TypeError('network')
      }),
    )
    renderWithClient()
    // useHealth retries once (~1 s) before reporting offline.
    expect(await screen.findByText('API offline', {}, { timeout: 3000 })).toBeInTheDocument()
  })
})
