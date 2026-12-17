import Chip from '@mui/material/Chip'
import { useHealth } from './useHealth'

// On phones the chip shrinks and its label is ellipsized instead of pushing the app bar apart.
const sx = { maxWidth: { xs: 120, sm: 'none' } }

export function HealthIndicator() {
  const { data, isPending, isError } = useHealth()
  if (isPending) return <Chip size="small" sx={sx} label="Memeriksa API…" />
  if (isError) return <Chip size="small" sx={sx} color="error" label="API offline" />
  return <Chip size="small" sx={sx} color="success" label={`API online · v${data.version}`} />
}
