import Alert from '@mui/material/Alert'
import Box from '@mui/material/Box'
import Chip from '@mui/material/Chip'
import CircularProgress from '@mui/material/CircularProgress'
import Grid from '@mui/material/Grid'
import Link from '@mui/material/Link'
import List from '@mui/material/List'
import ListItem from '@mui/material/ListItem'
import ListItemText from '@mui/material/ListItemText'
import Paper from '@mui/material/Paper'
import Typography from '@mui/material/Typography'
import type { ReactNode } from 'react'
import { Link as RouterLink } from 'react-router'
import { useAuth } from '../../auth/context'
import { useOrganizations } from '../organizations/api'
import { ActivityChart } from './ActivityChart'
import { KIND_LABEL, dateTime, formatScore, useOverview } from './api'

function Stat({ label, value, hint }: { label: string; value: ReactNode; hint?: string }) {
  return (
    <Paper variant="outlined" sx={{ p: 2, height: '100%' }}>
      <Typography variant="body2" color="text.secondary">
        {label}
      </Typography>
      <Typography variant="h4" component="p">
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

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <Paper variant="outlined" sx={{ p: 2, height: '100%' }} component="section" aria-label={title}>
      <Typography variant="h6" component="h2" gutterBottom>
        {title}
      </Typography>
      {children}
    </Paper>
  )
}

const Empty = ({ children }: { children: ReactNode }) => <Typography color="text.secondary">{children}</Typography>

const talentLink = (id: string, name: string) => (
  <Link component={RouterLink} to={`/talents/${id}`}>
    {name}
  </Link>
)

function OrgDashboard() {
  const overview = useOverview(true)
  if (overview.isPending) return <CircularProgress aria-label="Memuat dashboard" />
  if (overview.isError) return <Alert severity="error">Gagal memuat dashboard.</Alert>
  const o = overview.data
  const materials =
    o.totals.pronunciation_items + o.totals.exam_sets + o.totals.conversation_topics + o.totals.interview_questions
  return (
    <Grid container spacing={2}>
      <Grid size={{ xs: 12, sm: 6, md: 3 }}>
        <Stat label="Talenta" value={o.totals.talents} hint={`${o.totals.active_talents} aktif`} />
      </Grid>
      <Grid size={{ xs: 12, sm: 6, md: 3 }}>
        <Stat label="Aktif 7 hari terakhir" value={o.active_learners_7d} hint="talenta dengan aktivitas" />
      </Grid>
      <Grid size={{ xs: 12, sm: 6, md: 3 }}>
        <Stat
          label="Materi tersedia"
          value={materials}
          hint={`${o.totals.pronunciation_items} pengucapan · ${o.totals.exam_sets} set ujian`}
        />
      </Grid>
      <Grid size={{ xs: 12, sm: 6, md: 3 }}>
        <Stat
          label="Topik & pertanyaan"
          value={o.totals.conversation_topics + o.totals.interview_questions}
          hint={`${o.totals.conversation_topics} topik · ${o.totals.interview_questions} pertanyaan`}
        />
      </Grid>
      <Grid size={12}>
        <Section title="Aktivitas 14 hari terakhir">
          <ActivityChart days={o.activity} />
        </Section>
      </Grid>
      <Grid size={{ xs: 12, md: 6 }}>
        <Section title="Paling aktif (30 hari)">
          {o.top_active.length === 0 ? (
            <Empty>Belum ada aktivitas.</Empty>
          ) : (
            <List dense disablePadding>
              {o.top_active.map((l, i) => (
                <ListItem key={l.talent_id} disableGutters>
                  <ListItemText
                    primary={
                      <>
                        {i + 1}. {talentLink(l.talent_id, l.name)}
                      </>
                    }
                    secondary={`${l.activities} aktivitas · terakhir ${dateTime.format(new Date(l.last_active_at))}`}
                  />
                </ListItem>
              ))}
            </List>
          )}
        </Section>
      </Grid>
      <Grid size={{ xs: 12, md: 6 }}>
        <Section title="Skor tertinggi (30 hari)">
          {o.top_scoring.length === 0 ? (
            <Empty>Belum ada talenta dengan minimal 3 latihan bernilai.</Empty>
          ) : (
            <List dense disablePadding>
              {o.top_scoring.map((l, i) => (
                <ListItem key={l.talent_id} disableGutters>
                  <ListItemText
                    primary={
                      <>
                        {i + 1}. {talentLink(l.talent_id, l.name)}
                      </>
                    }
                    secondary={`Rata-rata ${formatScore(l.average_score)} dari ${l.scored_attempts} latihan`}
                  />
                </ListItem>
              ))}
            </List>
          )}
        </Section>
      </Grid>
      <Grid size={12}>
        <Section title="Aktivitas terbaru">
          {o.recent.length === 0 ? (
            <Empty>Belum ada aktivitas.</Empty>
          ) : (
            <List dense disablePadding>
              {o.recent.map((r) => (
                <ListItem key={r.id} disableGutters>
                  <ListItemText
                    primary={
                      <Box component="span" sx={{ display: 'inline-flex', gap: 1, flexWrap: 'wrap', alignItems: 'center' }}>
                        {talentLink(r.talent_id, r.talent_name)}
                        <Chip size="small" label={KIND_LABEL[r.kind]} />
                        <span>{r.title}</span>
                        {r.score != null && <span>· skor {formatScore(r.score)}</span>}
                      </Box>
                    }
                    secondary={dateTime.format(new Date(r.at))}
                  />
                </ListItem>
              ))}
            </List>
          )}
        </Section>
      </Grid>
    </Grid>
  )
}

function PlatformDashboard() {
  const orgs = useOrganizations()
  const count = orgs.data?.pages.flatMap((p) => p.items).length
  return (
    <Grid container spacing={2}>
      <Grid size={{ xs: 12, sm: 6, md: 4 }}>
        <Stat
          label="Organisasi"
          value={count === undefined ? '…' : `${count}${orgs.hasNextPage ? '+' : ''}`}
          hint="Kelola di menu Organisasi"
        />
      </Grid>
    </Grid>
  )
}

export function DashboardPage() {
  const { user } = useAuth()
  return (
    <Box>
      <Typography variant="h5" component="h1" gutterBottom>
        Halo, {user?.name}
      </Typography>
      {user?.role === 'org_admin' && <OrgDashboard />}
      {user?.role === 'platform_admin' && <PlatformDashboard />}
    </Box>
  )
}
