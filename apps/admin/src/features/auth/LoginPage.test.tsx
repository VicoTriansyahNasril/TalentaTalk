import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { LoginPage } from './LoginPage'

describe('LoginPage', () => {
  it('validates email and password before submitting', async () => {
    render(<LoginPage />)
    await userEvent.click(screen.getByRole('button', { name: 'Masuk' }))
    expect(await screen.findByText('Email tidak valid')).toBeInTheDocument()
    expect(screen.getByText('Minimal 8 karakter')).toBeInTheDocument()
  })
})
