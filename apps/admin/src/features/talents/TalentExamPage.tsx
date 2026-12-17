import ArrowBackIcon from '@mui/icons-material/ArrowBack'
import Alert from '@mui/material/Alert'
import Box from '@mui/material/Box'
import Button from '@mui/material/Button'
import Chip from '@mui/material/Chip'
import CircularProgress from '@mui/material/CircularProgress'
import Paper from '@mui/material/Paper'
import Stack from '@mui/material/Stack'
import Table from '@mui/material/Table'
import TableBody from '@mui/material/TableBody'
import TableCell from '@mui/material/TableCell'
import TableContainer from '@mui/material/TableContainer'
import TableHead from '@mui/material/TableHead'
import TableRow from '@mui/material/TableRow'
import Typography from '@mui/material/Typography'
import { Link as RouterLink, useParams } from 'react-router'
import { TABLE_MIN_WIDTH } from '../../components/layout'
import { dateTime, formatScore } from '../analytics/api'
import { LEVEL_LABEL, useTalentExam } from './progress'

const OUTCOME: Record<string, string> = {
  unanswered: 'Dilewati',
  pending: 'Menunggu nilai',
  scored: 'Dinilai',
  failed: 'Gagal dinilai',
}

export function TalentExamPage() {
  const { id = '', sessionId = '' } = useParams()
  const exam = useTalentExam(id, sessionId)
  const back = (
    <Button component={RouterLink} to={`/talents/${id}`} startIcon={<ArrowBackIcon />} sx={{ mb: 1 }}>
      Progres talenta
    </Button>
  )
  if (exam.isPending) return <CircularProgress aria-label="Memuat hasil" />
  if (exam.isError)
    return (
      <Box>
        {back}
        <Alert severity="error">Hasil ujian tidak ditemukan.</Alert>
      </Box>
    )
  const s = exam.data
  const r = s.result
  return (
    <Box>
      {back}
      <Typography variant="h5" component="h1">
        {s.purpose === 'placement' ? 'Pre-test' : 'Ujian'}: {s.title}
      </Typography>
      <Typography color="text.secondary" sx={{ mb: 2 }}>
        {s.category} · mulai {dateTime.format(new Date(s.started_at))}
      </Typography>
      {!r ? (
        <Alert severity="info" sx={{ mb: 2 }}>
          Ujian belum selesai dinilai.
        </Alert>
      ) : (
        <Paper variant="outlined" sx={{ p: 2, mb: 2 }}>
          <Stack direction={{ xs: 'column', sm: 'row' }} spacing={{ xs: 1, sm: 4 }}>
            <Box>
              <Typography variant="body2" color="text.secondary">
                Skor
              </Typography>
              <Typography variant="h4" component="p">
                {formatScore(r.score)}
              </Typography>
            </Box>
            {r.level && (
              <Box>
                <Typography variant="body2" color="text.secondary">
                  Level
                </Typography>
                <Typography variant="h4" component="p">
                  {LEVEL_LABEL[r.level]}
                </Typography>
              </Box>
            )}
            <Box>
              <Typography variant="body2" color="text.secondary">
                Kalimat
              </Typography>
              <Typography>
                {r.scored} dinilai · {r.skipped} dilewati · {r.failed} gagal
              </Typography>
            </Box>
          </Stack>
          {r.weak_phonemes.length > 0 && (
            <Box sx={{ mt: 2 }}>
              <Typography variant="subtitle2" component="h2" gutterBottom>
                Fonem yang paling sering salah
              </Typography>
              <Stack direction="row" sx={{ flexWrap: 'wrap', gap: 1 }}>
                {r.weak_phonemes.map((p) => (
                  <Chip
                    key={p.phoneme}
                    label={`/${p.phoneme}/ ${p.errors}/${p.occurrences}`}
                    variant="outlined"
                  />
                ))}
              </Stack>
            </Box>
          )}
        </Paper>
      )}
      <TableContainer component={Paper} variant="outlined">
        <Table aria-label="Jawaban" sx={{ minWidth: TABLE_MIN_WIDTH }}>
          <TableHead>
            <TableRow>
              <TableCell>#</TableCell>
              <TableCell>Kalimat</TableCell>
              <TableCell>Diucapkan</TableCell>
              <TableCell>Status</TableCell>
              <TableCell align="right">Skor</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {s.answers.map((a) => (
              <TableRow key={a.position}>
                <TableCell>{a.position}</TableCell>
                <TableCell>
                  {a.sentence}
                  <Typography variant="caption" color="text.secondary" component="div">
                    /{a.ipa}/
                  </Typography>
                </TableCell>
                <TableCell>{a.attempt?.spoken_ipa ? `/${a.attempt.spoken_ipa}/` : '–'}</TableCell>
                <TableCell>{OUTCOME[a.outcome]}</TableCell>
                <TableCell align="right">{formatScore(a.attempt?.score)}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </TableContainer>
    </Box>
  )
}
