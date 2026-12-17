import Box from '@mui/material/Box'
import Stack from '@mui/material/Stack'
import Tooltip from '@mui/material/Tooltip'
import Typography from '@mui/material/Typography'
import { useColorScheme } from '@mui/material/styles'
import { type DailyActivity, dayLabel } from './api'

// Categorical slots 1–3 of the validated default palette (light / dark), in fixed order.
const SERIES = [
  { key: 'practice', label: 'Latihan', light: '#257de0', dark: '#338ced' },
  { key: 'exams', label: 'Ujian', light: '#f47230', dark: '#e76624' },
  { key: 'conversations', label: 'Percakapan', light: '#00b894', dark: '#00a888' },
] as const

const HEIGHT = 140

const visuallyHidden = {
  position: 'absolute',
  width: 1,
  height: 1,
  overflow: 'hidden',
  clip: 'rect(0 0 0 0)',
  whiteSpace: 'nowrap',
} as const

const total = (d: DailyActivity) => d.practice + d.exams + d.conversations

/** Stacked daily activity bars with a legend, per-day tooltips and a table for screen readers. */
export function ActivityChart({ days }: { days: DailyActivity[] }) {
  const { mode, systemMode } = useColorScheme()
  const dark = (mode === 'system' ? systemMode : mode) === 'dark'
  const max = Math.max(1, ...days.map(total))
  return (
    <Box>
      <Stack direction="row" spacing={2} sx={{ mb: 1, flexWrap: 'wrap' }} aria-hidden>
        {SERIES.map((s) => (
          <Stack key={s.key} direction="row" spacing={0.75} sx={{ alignItems: 'center' }}>
            <Box sx={{ width: 10, height: 10, borderRadius: '2px', bgcolor: dark ? s.dark : s.light }} />
            <Typography variant="caption" color="text.secondary">
              {s.label}
            </Typography>
          </Stack>
        ))}
      </Stack>
      <Box
        aria-hidden
        sx={{
          display: 'grid',
          gridTemplateColumns: `repeat(${days.length}, minmax(0, 1fr))`,
          gap: { xs: '3px', sm: '6px' },
          alignItems: 'end',
          height: HEIGHT,
          borderBottom: 1,
          borderColor: 'divider',
        }}
      >
        {days.map((d) => (
          <Tooltip
            key={d.date}
            title={`${dayLabel.format(new Date(d.date))}: ${d.practice} latihan, ${d.exams} ujian, ${d.conversations} percakapan`}
          >
            {/* Hit target = the whole column, not just the bar. */}
            <Box sx={{ height: '100%', display: 'flex', flexDirection: 'column-reverse', gap: '2px' }}>
              {SERIES.map((s) =>
                d[s.key] > 0 ? (
                  <Box
                    key={s.key}
                    sx={{
                      height: `${(d[s.key] / max) * (HEIGHT - 8)}px`,
                      bgcolor: dark ? s.dark : s.light,
                      borderRadius: '2px',
                    }}
                  />
                ) : null,
              )}
            </Box>
          </Tooltip>
        ))}
      </Box>
      <Stack direction="row" sx={{ justifyContent: 'space-between', mt: 0.5 }} aria-hidden>
        <Typography variant="caption" color="text.secondary">
          {days[0] ? dayLabel.format(new Date(days[0].date)) : ''}
        </Typography>
        <Typography variant="caption" color="text.secondary">
          Hari ini
        </Typography>
      </Stack>
      <Box component="table" sx={visuallyHidden}>
        <caption>Aktivitas 14 hari terakhir</caption>
        <thead>
          <tr>
            <th>Tanggal</th>
            {SERIES.map((s) => (
              <th key={s.key}>{s.label}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {days.map((d) => (
            <tr key={d.date}>
              <td>{dayLabel.format(new Date(d.date))}</td>
              {SERIES.map((s) => (
                <td key={s.key}>{d[s.key]}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </Box>
    </Box>
  )
}
