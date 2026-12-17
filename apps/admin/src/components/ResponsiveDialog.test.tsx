import DialogTitle from '@mui/material/DialogTitle'
import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { setViewport } from '../test/viewport'
import { ResponsiveDialog } from './ResponsiveDialog'

function paper() {
  return screen.getByRole('dialog')
}

describe('ResponsiveDialog', () => {
  it('is full-screen on a 360 px phone', () => {
    setViewport(360)
    render(
      <ResponsiveDialog open fullWidth maxWidth="sm">
        <DialogTitle>Ubah</DialogTitle>
      </ResponsiveDialog>,
    )
    expect(paper().className).toMatch(/MuiDialog-paperFullScreen/)
  })

  it('is a normal dialog on desktop', () => {
    setViewport(1280)
    render(
      <ResponsiveDialog open fullWidth maxWidth="sm">
        <DialogTitle>Ubah</DialogTitle>
      </ResponsiveDialog>,
    )
    expect(paper().className).not.toMatch(/MuiDialog-paperFullScreen/)
    expect(paper().className).toMatch(/MuiDialog-paperWidthSm/)
  })
})
