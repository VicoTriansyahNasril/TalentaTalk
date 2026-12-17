import Chip from '@mui/material/Chip'
import type { components } from '../api/schema'

/** "Global" (platform content) or "Organisasi" (own content). */
export function ScopeChip({ scope }: { scope: components['schemas']['Scope'] }) {
  return scope === 'global' ? (
    <Chip size="small" label="Global" color="info" variant="outlined" />
  ) : (
    <Chip size="small" label="Organisasi" variant="outlined" />
  )
}
