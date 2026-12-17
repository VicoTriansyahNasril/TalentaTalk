import ArrowBackIcon from '@mui/icons-material/ArrowBack'
import Alert from '@mui/material/Alert'
import Box from '@mui/material/Box'
import Button from '@mui/material/Button'
import Chip from '@mui/material/Chip'
import CircularProgress from '@mui/material/CircularProgress'
import Grid from '@mui/material/Grid'
import Link from '@mui/material/Link'
import Paper from '@mui/material/Paper'
import Stack from '@mui/material/Stack'
import Table from '@mui/material/Table'
import TableBody from '@mui/material/TableBody'
import TableCell from '@mui/material/TableCell'
import TableContainer from '@mui/material/TableContainer'
import TableHead from '@mui/material/TableHead'
import TableRow from '@mui/material/TableRow'
import ToggleButton from '@mui/material/ToggleButton'
import ToggleButtonGroup from '@mui/material/ToggleButtonGroup'
import Typography from '@mui/material/Typography'
import { useState } from 'react'
import { Link as RouterLink, useParams } from 'react-router'
import { TABLE_MIN_WIDTH } from '../../components/layout'
import { type HistoryKind, KIND_LABEL, dateTime, formatScore } from '../analytics/api'
import { LEVEL_LABEL, type ProgressStats, historyLink, useTalent, useTalentHistory, useTalentProgress } from './progress'

const STATUS_LABEL: Record<string, string> = {
  queued: 'Antre',
  processing: 'Dinilai',
  done: 'Selesai',
  failed: 'Gagal',
  in_progress: 'Berlangsung',
  scoring: 'Dinilai',
  completed: 'Selesai',
  active: 'Berlangsung',
  summarizing: 'Diringkas',
}

function Stat({ label, value, hint }: { label: string; value: string | number; hint?: string }) {
  return (
    <Paper variant="outlined" sx={{ p: 2, height: '100%' }}>
      <Typography variant="body2" color="text.secondary">
        {label}
      </Typography>
      <Typography variant="h5" component="p">
        {value}
      </Typography>
      {hint && (
        <Typography variant="caption" color="text.secondary">
          {hint}
        </Typography>
      )}
    </Paper>
  )
}

function Stats({ s }: { s: ProgressStats }) {
  const placement =
    s.placement.status === 'none'
      ? 'Belum'
      : `${LEVEL_LABEL[s.placement.level ?? ''] ?? '–'}${s.placement.status === 'skipped' ? ' (dilewati)' : ''}`
  const cards = [
    { label: 'Level awal', value: placement, hint: s.placement.score != null ? `Skor pre-test ${formatScore(s.placement.score)}` : undefined },
    { label: 'Rata-rata latihan', value: formatScore(s.practice.average_score), hint: `${s.practice.scored} latihan bernilai` },
    { label: 'Rata-rata ujian', value: formatScore(s.exams.average_score), hint: `${s.exams.completed} ujian selesai` },
    {
      label: 'Kecepatan bicara',
      value: s.conversations.average_wpm == null ? '–' : `${Math.round(s.conversations.average_wpm)} kpm`,
      hint: `${s.conversations.conversations} percakapan · ${s.conversations.interviews} wawancara`,
    },
    {
      label: 'Hari aktif (30 hari)',
      value: s.activity.active_days_30,
      hint: `Beruntun ${s.activity.streak_days} hari`,
    },
    {
      label: 'Aktivitas terakhir',
      value: s.activity.last_active_at ? dateTime.format(new Date(s.activity.last_active_at)) : '–',
    },
  ]
  return (
    <Grid container spacing={2} sx={{ mb: 3 }}>
      {cards.map((c) => (
        <Grid key={c.label} size={{ xs: 12, sm: 6, md: 4 }}>
          <Stat {...c} />
        </Grid>
      ))}
    </Grid>
  )
}

const KINDS: HistoryKind[] = ['practice', 'exam', 'placement', 'conversation', 'interview']

export function TalentProgressPage() {
  const { id = '' } = useParams()
  const talent = useTalent(id)
  const progress = useTalentProgress(id)
  const [kind, setKind] = useState<HistoryKind | null>(null)
  const history = useTalentHistory(id, kind)
  const rows = history.data?.pages.flatMap((p) => p.items) ?? []

  if (talent.isError) return <Alert severity="error">Talenta tidak ditemukan.</Alert>
  return (
    <Box>
      <Button component={RouterLink} to="/talents" startIcon={<ArrowBackIcon />} sx={{ mb: 1 }}>
        Talenta
      </Button>
      <Typography variant="h5" component="h1">
        {talent.data?.name ?? '…'}
      </Typography>
      <Typography color="text.secondary" sx={{ mb: 2, overflowWrap: 'anywhere' }}>
        {talent.data?.email}
      </Typography>
      {progress.isPending && <CircularProgress aria-label="Memuat statistik" />}
      {progress.isError && <Alert severity="error">Gagal memuat statistik.</Alert>}
      {progress.data && <Stats s={progress.data} />}

      <Stack direction={{ xs: 'column', md: 'row' }} spacing={1} sx={{ mb: 2, alignItems: { md: 'center' } }}>
        <Typography variant="h6" component="h2" sx={{ flexGrow: 1 }}>
          Riwayat
        </Typography>
        <Box sx={{ overflowX: 'auto', maxWidth: '100%' }}>
          <ToggleButtonGroup
            size="small"
            exclusive
            value={kind ?? 'all'}
            onChange={(_, v: HistoryKind | 'all' | null) => v && setKind(v === 'all' ? null : v)}
            aria-label="Filter jenis"
          >
            <ToggleButton value="all">Semua</ToggleButton>
            {KINDS.map((k) => (
              <ToggleButton key={k} value={k}>
                {KIND_LABEL[k]}
              </ToggleButton>
            ))}
          </ToggleButtonGroup>
        </Box>
      </Stack>
      {history.isError && <Alert severity="error">Gagal memuat riwayat.</Alert>}
      <TableContainer component={Paper} variant="outlined">
        <Table aria-label="Riwayat talenta" sx={{ minWidth: TABLE_MIN_WIDTH }}>
          <TableHead>
            <TableRow>
              <TableCell>Waktu</TableCell>
              <TableCell>Jenis</TableCell>
              <TableCell>Judul</TableCell>
              <TableCell>Status</TableCell>
              <TableCell align="right">Skor / WPM</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {rows.map((r) => {
              const to = historyLink(id, r)
              return (
                <TableRow key={r.id} hover>
                  <TableCell>{dateTime.format(new Date(r.at))}</TableCell>
                  <TableCell>
                    <Chip size="small" label={KIND_LABEL[r.kind]} />
                  </TableCell>
                  <TableCell>
                    {to ? (
                      <Link component={RouterLink} to={to}>
                        {r.title}
                      </Link>
                    ) : (
                      r.title
                    )}
                  </TableCell>
                  <TableCell>{STATUS_LABEL[r.status] ?? r.status}</TableCell>
                  <TableCell align="right">
                    {r.score != null ? formatScore(r.score) : r.wpm != null ? `${Math.round(r.wpm)} kpm` : '–'}
                  </TableCell>
                </TableRow>
              )
            })}
            {!history.isPending && rows.length === 0 && (
              <TableRow>
                <TableCell colSpan={5}>
                  <Typography color="text.secondary">Belum ada riwayat.</Typography>
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </TableContainer>
      {history.hasNextPage && (
        <Box sx={{ textAlign: 'center', mt: 2 }}>
          <Button onClick={() => void history.fetchNextPage()} disabled={history.isFetchingNextPage}>
            Muat lagi
          </Button>
        </Box>
      )}
    </Box>
  )
}
