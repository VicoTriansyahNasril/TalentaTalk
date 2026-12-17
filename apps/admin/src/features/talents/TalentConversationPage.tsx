import ArrowBackIcon from '@mui/icons-material/ArrowBack'
import Alert from '@mui/material/Alert'
import Box from '@mui/material/Box'
import Button from '@mui/material/Button'
import Chip from '@mui/material/Chip'
import CircularProgress from '@mui/material/CircularProgress'
import Paper from '@mui/material/Paper'
import Stack from '@mui/material/Stack'
import Typography from '@mui/material/Typography'
import { Link as RouterLink, useParams } from 'react-router'
import { KIND_LABEL, dateTime } from '../analytics/api'
import { useTalentConversation } from './progress'

const isTestModel = (v?: string | null) => !!v && /^fake-/.test(v)

export function TalentConversationPage() {
  const { id = '', sessionId = '' } = useParams()
  const conv = useTalentConversation(id, sessionId)
  const back = (
    <Button component={RouterLink} to={`/talents/${id}`} startIcon={<ArrowBackIcon />} sx={{ mb: 1 }}>
      Progres talenta
    </Button>
  )
  if (conv.isPending) return <CircularProgress aria-label="Memuat percakapan" />
  if (conv.isError)
    return (
      <Box>
        {back}
        <Alert severity="error">Percakapan tidak ditemukan.</Alert>
      </Box>
    )
  const s = conv.data
  const report = s.report
  const testMode = s.turns.some((t) => isTestModel(t.model_version)) || isTestModel(report?.feedback?.model_version)
  return (
    <Box>
      {back}
      <Stack direction="row" spacing={1} sx={{ alignItems: 'center', flexWrap: 'wrap' }}>
        <Typography variant="h5" component="h1">
          {KIND_LABEL[s.kind]}: {s.title}
        </Typography>
        {testMode && <Chip size="small" label="Mode uji" title="Dibuat oleh penyedia AI uji, bukan model sungguhan" />}
      </Stack>
      <Typography color="text.secondary" sx={{ mb: 2 }}>
        Mulai {dateTime.format(new Date(s.started_at))} · {s.user_turns} giliran
      </Typography>
      {report ? (
        <Paper variant="outlined" sx={{ p: 2, mb: 2 }} component="section" aria-label="Ringkasan">
          <Typography variant="h6" component="h2" gutterBottom>
            Ringkasan
          </Typography>
          <Typography>
            Rata-rata kecepatan: {report.avg_wpm == null ? '–' : `${Math.round(report.avg_wpm)} kata/menit`} ·{' '}
            {report.grammar_issue_count} catatan tata bahasa
          </Typography>
          {report.feedback ? (
            <Box sx={{ mt: 1 }}>
              <Typography>{report.feedback.comment}</Typography>
              {report.feedback.strengths.length > 0 && (
                <Typography variant="body2" sx={{ mt: 1 }}>
                  Kekuatan: {report.feedback.strengths.join('; ')}
                </Typography>
              )}
              {report.feedback.improvements.length > 0 && (
                <Typography variant="body2">Saran: {report.feedback.improvements.join('; ')}</Typography>
              )}
            </Box>
          ) : (
            <Typography color="text.secondary">Umpan balik AI tidak tersedia untuk sesi ini.</Typography>
          )}
        </Paper>
      ) : (
        <Alert severity="info" sx={{ mb: 2 }}>
          Sesi belum selesai.
        </Alert>
      )}
      <Typography variant="h6" component="h2" gutterBottom>
        Transkrip
      </Typography>
      <Stack spacing={1} component="ol" sx={{ listStyle: 'none', p: 0, m: 0 }} aria-label="Transkrip">
        {s.turns.map((t) => (
          <Paper
            key={t.id}
            component="li"
            variant="outlined"
            sx={{
              p: 1.5,
              maxWidth: { xs: '100%', sm: '85%' },
              alignSelf: t.role === 'user' ? 'flex-end' : 'flex-start',
              bgcolor: t.role === 'user' ? 'action.hover' : undefined,
              overflowWrap: 'anywhere',
            }}
          >
            <Typography variant="caption" color="text.secondary">
              {t.role === 'user' ? 'Talenta' : 'AI'}
              {t.input === 'audio' ? ' · rekaman' : ''}
              {t.wpm != null ? ` · ${Math.round(t.wpm)} kata/menit` : ''}
            </Typography>
            <Typography>{t.text || (t.status === 'failed' ? '(gagal diproses)' : '…')}</Typography>
            {t.grammar_issues && t.grammar_issues.length > 0 && (
              <Box component="ul" sx={{ m: 0, mt: 0.5, pl: 2 }}>
                {t.grammar_issues.map((g, i) => (
                  <Typography key={i} component="li" variant="body2">
                    {g.excerpt ? `"${g.excerpt}" → "${g.suggestion}": ` : ''}
                    {g.message}
                  </Typography>
                ))}
              </Box>
            )}
          </Paper>
        ))}
      </Stack>
    </Box>
  )
}
