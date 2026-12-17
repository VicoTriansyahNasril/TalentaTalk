import { screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { mockApi, renderApp, unauthorized } from '../../test/fetchMock'

describe('LoginPage', () => {
  afterEach(() => vi.unstubAllGlobals())

  it('validates email and password before submitting', async () => {
    const mock = mockApi({ 'POST /v1/auth/refresh': unauthorized })
    renderApp('/login')
    await userEvent.click(await screen.findByRole('button', { name: 'Masuk' }))
    expect(await screen.findByText('Email tidak valid')).toBeInTheDocument()
    expect(screen.getByText('Minimal 8 karakter')).toBeInTheDocument()
    expect(mock.count('POST /v1/auth/login')).toBe(0)
  })
})
