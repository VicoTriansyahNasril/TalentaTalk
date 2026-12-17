import AddIcon from '@mui/icons-material/Add'
import EditIcon from '@mui/icons-material/Edit'
import UploadFileIcon from '@mui/icons-material/UploadFile'
import Alert from '@mui/material/Alert'
import Box from '@mui/material/Box'
import Button from '@mui/material/Button'
import Chip from '@mui/material/Chip'
import IconButton from '@mui/material/IconButton'
import Link from '@mui/material/Link'
import Paper from '@mui/material/Paper'
import Stack from '@mui/material/Stack'
import Table from '@mui/material/Table'
import TableBody from '@mui/material/TableBody'
import TableCell from '@mui/material/TableCell'
import TableContainer from '@mui/material/TableContainer'
import TableHead from '@mui/material/TableHead'
import TableRow from '@mui/material/TableRow'
import TextField from '@mui/material/TextField'
import Typography from '@mui/material/Typography'
import { useState } from 'react'
import { Link as RouterLink } from 'react-router'
import { ConfirmDialog } from '../../components/ConfirmDialog'
import { useDebounced } from '../../hooks/useDebounced'
import { type TalentSummary, useSetTalentActive, useTalents } from './api'
import { ImportDialog } from './ImportDialog'
import { TalentDialog } from './TalentDialog'
import { TABLE_MIN_WIDTH } from '../../components/layout'

const dateFormat = new Intl.DateTimeFormat('id-ID', { dateStyle: 'medium' })

export function TalentsPage() {
  const [search, setSearch] = useState('')
  const q = useDebounced(search.trim())
  const talents = useTalents(q)
  const setActive = useSetTalentActive()
  const [dialog, setDialog] = useState<{ kind: 'create' } | { kind: 'edit'; talent: TalentSummary } | { kind: 'import' } | null>(null)
  const [confirm, setConfirm] = useState<TalentSummary | null>(null)
  const rows = talents.data?.pages.flatMap((p) => p.items) ?? []

  return (
    <Box>
      <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2} sx={{ mb: 3, alignItems: { sm: 'center' } }}>
        <Typography variant="h5" component="h1" sx={{ flexGrow: 1 }}>
          Talenta
        </Typography>
        <Button startIcon={<UploadFileIcon />} onClick={() => setDialog({ kind: 'import' })}>
          Impor
        </Button>
        <Button variant="contained" startIcon={<AddIcon />} onClick={() => setDialog({ kind: 'create' })}>
          Tambah talenta
        </Button>
      </Stack>
      <TextField
        label="Cari nama atau email"
        value={search}
        onChange={(e) => setSearch(e.target.value)}
        size="small"
        sx={{ mb: 2, width: { xs: '100%', sm: 360 } }}
      />
      {talents.isError && <Alert severity="error">Gagal memuat talenta.</Alert>}
      <TableContainer component={Paper} variant="outlined">
        <Table aria-label="Daftar talenta" sx={{ minWidth: TABLE_MIN_WIDTH }}>
          <TableHead>
            <TableRow>
              <TableCell>Nama</TableCell>
              <TableCell>Email</TableCell>
              <TableCell>Status</TableCell>
              <TableCell>Dibuat</TableCell>
              <TableCell align="right">Aksi</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {rows.map((t) => (
              <TableRow key={t.id} hover>
                <TableCell>
                  <Link component={RouterLink} to={`/talents/${t.id}`}>
                    {t.name}
                  </Link>
                </TableCell>
                <TableCell>{t.email}</TableCell>
                <TableCell>
                  <Chip size="small" label={t.active ? 'Aktif' : 'Nonaktif'} color={t.active ? 'success' : 'default'} />
                </TableCell>
                <TableCell>{dateFormat.format(new Date(t.created_at))}</TableCell>
                <TableCell align="right">
                  <IconButton aria-label={`Ubah ${t.name}`} onClick={() => setDialog({ kind: 'edit', talent: t })}>
                    <EditIcon fontSize="small" />
                  </IconButton>
                  {t.active ? (
                    <Button size="small" color="error" onClick={() => setConfirm(t)}>
                      Nonaktifkan
                    </Button>
                  ) : (
                    <Button size="small" onClick={() => setActive.mutate({ id: t.id, active: true })}>
                      Aktifkan
                    </Button>
                  )}
                </TableCell>
              </TableRow>
            ))}
            {!talents.isPending && rows.length === 0 && (
              <TableRow>
                <TableCell colSpan={5}>
                  <Typography color="text.secondary">{q ? 'Tidak ada talenta yang cocok.' : 'Belum ada talenta.'}</Typography>
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </TableContainer>
      {talents.hasNextPage && (
        <Box sx={{ textAlign: 'center', mt: 2 }}>
          <Button onClick={() => void talents.fetchNextPage()} disabled={talents.isFetchingNextPage}>
            Muat lebih banyak
          </Button>
        </Box>
      )}

      {dialog?.kind === 'create' && <TalentDialog key="create" onClose={() => setDialog(null)} />}
      {dialog?.kind === 'edit' && <TalentDialog key={dialog.talent.id} talent={dialog.talent} onClose={() => setDialog(null)} />}
      {dialog?.kind === 'import' && <ImportDialog onClose={() => setDialog(null)} />}
      <ConfirmDialog
        open={!!confirm}
        title="Nonaktifkan talenta?"
        message={`${confirm?.name ?? ''} tidak akan bisa masuk sampai diaktifkan kembali. Sesi yang sedang berjalan akan diakhiri.`}
        confirmLabel="Nonaktifkan"
        busy={setActive.isPending}
        onClose={() => setConfirm(null)}
        onConfirm={() => {
          if (confirm) setActive.mutate({ id: confirm.id, active: false }, { onSettled: () => setConfirm(null) })
        }}
      />
    </Box>
  )
}
