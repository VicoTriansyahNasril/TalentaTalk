import AddIcon from '@mui/icons-material/Add'
import DeleteIcon from '@mui/icons-material/Delete'
import EditIcon from '@mui/icons-material/Edit'
import Alert from '@mui/material/Alert'
import Box from '@mui/material/Box'
import Button from '@mui/material/Button'
import IconButton from '@mui/material/IconButton'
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
import { ConfirmDialog } from '../../components/ConfirmDialog'
import { ScopeChip } from '../../components/ScopeChip'
import { useDebounced } from '../../hooks/useDebounced'
import { type ConversationTopic, LEVEL_LABEL, type TopicLevel, useCanManage, useDeleteTopic, useTopics } from './api'
import { TopicDialog } from './TopicDialog'
import { TABLE_MIN_WIDTH } from '../../components/layout'

export function TopicsPage() {
  const [search, setSearch] = useState('')
  const [level, setLevel] = useState<TopicLevel | ''>('')
  const q = useDebounced(search.trim())
  const topics = useTopics({ level: level || undefined, q })
  const canManage = useCanManage()
  const remove = useDeleteTopic()
  const [dialog, setDialog] = useState<{ kind: 'create' } | { kind: 'edit'; topic: ConversationTopic } | null>(null)
  const [confirm, setConfirm] = useState<ConversationTopic | null>(null)
  const rows = topics.data?.pages.flatMap((p) => p.items) ?? []

  return (
    <Box>
      <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2} sx={{ mb: 3, alignItems: { sm: 'center' } }}>
        <Typography variant="h5" component="h1" sx={{ flexGrow: 1 }}>
          Topik Percakapan
        </Typography>
        <Button variant="contained" startIcon={<AddIcon />} onClick={() => setDialog({ kind: 'create' })}>
          Tambah topik
        </Button>
      </Stack>
      <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2} sx={{ mb: 2 }}>
        <TextField
          select
          size="small"
          label="Level"
          value={level}
          onChange={(e) => setLevel(e.target.value as TopicLevel | '')}
          slotProps={{ select: { native: true }, inputLabel: { shrink: true } }}
          sx={{ minWidth: 160 }}
        >
          <option value="">Semua</option>
          {Object.entries(LEVEL_LABEL).map(([value, label]) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </TextField>
        <TextField
          label="Cari topik"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          size="small"
          sx={{ width: { xs: '100%', sm: 320 } }}
        />
      </Stack>
      {topics.isError && <Alert severity="error">Gagal memuat topik.</Alert>}
      <TableContainer component={Paper} variant="outlined">
        <Table aria-label="Daftar topik percakapan" sx={{ minWidth: TABLE_MIN_WIDTH }}>
          <TableHead>
            <TableRow>
              <TableCell>Judul</TableCell>
              <TableCell>Level</TableCell>
              <TableCell>Deskripsi</TableCell>
              <TableCell>Sumber</TableCell>
              <TableCell align="right">Aksi</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {rows.map((t) => (
              <TableRow key={t.id} hover>
                <TableCell>{t.title}</TableCell>
                <TableCell>{LEVEL_LABEL[t.level]}</TableCell>
                <TableCell>{t.description ?? '-'}</TableCell>
                <TableCell>
                  <ScopeChip scope={t.scope} />
                </TableCell>
                <TableCell align="right" sx={{ whiteSpace: 'nowrap' }}>
                  {canManage(t.scope) && (
                    <>
                      <IconButton aria-label={`Ubah ${t.title}`} onClick={() => setDialog({ kind: 'edit', topic: t })}>
                        <EditIcon fontSize="small" />
                      </IconButton>
                      <IconButton aria-label={`Hapus ${t.title}`} onClick={() => setConfirm(t)}>
                        <DeleteIcon fontSize="small" />
                      </IconButton>
                    </>
                  )}
                </TableCell>
              </TableRow>
            ))}
            {!topics.isPending && rows.length === 0 && (
              <TableRow>
                <TableCell colSpan={5}>
                  <Typography color="text.secondary">
                    {q || level ? 'Tidak ada topik yang cocok.' : 'Belum ada topik percakapan.'}
                  </Typography>
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </TableContainer>
      {topics.hasNextPage && (
        <Box sx={{ textAlign: 'center', mt: 2 }}>
          <Button onClick={() => void topics.fetchNextPage()} disabled={topics.isFetchingNextPage}>
            Muat lebih banyak
          </Button>
        </Box>
      )}
      {dialog?.kind === 'create' && <TopicDialog key="create" onClose={() => setDialog(null)} />}
      {dialog?.kind === 'edit' && (
        <TopicDialog key={dialog.topic.id} topic={dialog.topic} onClose={() => setDialog(null)} />
      )}
      <ConfirmDialog
        open={!!confirm}
        title="Hapus topik?"
        message={`"${confirm?.title ?? ''}" akan dihapus permanen.`}
        confirmLabel="Hapus"
        busy={remove.isPending}
        onClose={() => setConfirm(null)}
        onConfirm={() => {
          if (confirm) remove.mutate(confirm.id, { onSettled: () => setConfirm(null) })
        }}
      />
    </Box>
  )
}
