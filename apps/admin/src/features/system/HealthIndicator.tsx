import Chip from '@mui/material/Chip'
import { useHealth } from './useHealth'

export function HealthIndicator() {
  const { data, isPending, isError } = useHealth()
  if (isPending) return <Chip size="small" label="Memeriksa API…" />
  if (isError) return <Chip size="small" color="error" label="API offline" />
  return <Chip size="small" color="success" label={`API online · v${data.version}`} />
}
