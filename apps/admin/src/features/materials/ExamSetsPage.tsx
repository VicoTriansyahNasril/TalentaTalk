import AddIcon from '@mui/icons-material/Add'
import Alert from '@mui/material/Alert'
import Box from '@mui/material/Box'
import Button from '@mui/material/Button'
import Chip from '@mui/material/Chip'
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
import { ScopeChip } from '../../components/ScopeChip'
import { useDebounced } from '../../hooks/useDebounced'
import { useExamSets } from './api'
import { ExamSetDialog } from './ExamSetDialog'
import { TABLE_MIN_WIDTH } from '../../components/layout'

export function ExamSetsPage() {
  const [search, setSearch] = useState('')
  const q = useDebounced(search.trim())
  const sets = useExamSets(q)
  const [creating, setCreating] = useState(false)
  const rows = sets.data?.pages.flatMap((p) => p.items) ?? []

  return (
    <Box>
      <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2} sx={{ mb: 3, alignItems: { sm: 'center' } }}>
        <Typography variant="h5" component="h1" sx={{ flexGrow: 1 }}>
          Set Ujian
        </Typography>
        <Button variant="contained" startIcon={<AddIcon />} onClick={() => setCreating(true)}>
          Tambah set ujian
        </Button>
      </Stack>
      <TextField
        label="Cari judul atau kategori"
        value={search}
        onChange={(e) => setSearch(e.target.value)}
        size="small"
        sx={{ mb: 2, width: { xs: '100%', sm: 360 } }}
      />
      {sets.isError && <Alert severity="error">Gagal memuat set ujian.</Alert>}
      <TableContainer component={Paper} variant="outlined">
        <Table aria-label="Daftar set ujian" sx={{ minWidth: TABLE_MIN_WIDTH }}>
          <TableHead>
            <TableRow>
              <TableCell>Judul</TableCell>
              <TableCell>Kategori</TableCell>
              <TableCell>Jumlah soal</TableCell>
              <TableCell>Status</TableCell>
              <TableCell>Sumber</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {rows.map((s) => (
              <TableRow key={s.id} hover>
                <TableCell>
                  <Link component={RouterLink} to={`/materials/exam-sets/${s.id}`}>
                    {s.title}
                  </Link>
                </TableCell>
                <TableCell>{s.category}</TableCell>
                <TableCell>{s.item_count}</TableCell>
                <TableCell>
                  <Chip size="small" label={s.active ? 'Aktif' : 'Nonaktif'} color={s.active ? 'success' : 'default'} />
                </TableCell>
                <TableCell>
                  <ScopeChip scope={s.scope} />
                </TableCell>
              </TableRow>
            ))}
            {!sets.isPending && rows.length === 0 && (
              <TableRow>
                <TableCell colSpan={5}>
                  <Typography color="text.secondary">{q ? 'Tidak ada set yang cocok.' : 'Belum ada set ujian.'}</Typography>
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </TableContainer>
      {sets.hasNextPage && (
        <Box sx={{ textAlign: 'center', mt: 2 }}>
          <Button onClick={() => void sets.fetchNextPage()} disabled={sets.isFetchingNextPage}>
            Muat lebih banyak
          </Button>
        </Box>
      )}
      {creating && <ExamSetDialog onClose={() => setCreating(false)} />}
    </Box>
  )
}
