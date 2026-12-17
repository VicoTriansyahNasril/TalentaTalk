import Dialog, { type DialogProps } from '@mui/material/Dialog'
import { useTheme } from '@mui/material/styles'
import useMediaQuery from '@mui/material/useMediaQuery'

/** MUI `Dialog` that becomes full-screen on phones (below the `sm` breakpoint). */
export function ResponsiveDialog(props: DialogProps) {
  const theme = useTheme()
  const fullScreen = useMediaQuery(theme.breakpoints.down('sm'))
  return <Dialog fullScreen={fullScreen} {...props} />
}
