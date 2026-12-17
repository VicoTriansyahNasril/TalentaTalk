import AddIcon from '@mui/icons-material/Add'
import ArrowDownwardIcon from '@mui/icons-material/ArrowDownward'
import ArrowUpwardIcon from '@mui/icons-material/ArrowUpward'
import DeleteIcon from '@mui/icons-material/Delete'
import EditIcon from '@mui/icons-material/Edit'
import UploadFileIcon from '@mui/icons-material/UploadFile'
import Alert from '@mui/material/Alert'
import Box from '@mui/material/Box'
import Button from '@mui/material/Button'
import CircularProgress from '@mui/material/CircularProgress'
import FormControlLabel from '@mui/material/FormControlLabel'
import IconButton from '@mui/material/IconButton'
import Link from '@mui/material/Link'
import Paper from '@mui/material/Paper'
import Stack from '@mui/material/Stack'
import Switch from '@mui/material/Switch'
import Table from '@mui/material/Table'
import TableBody from '@mui/material/TableBody'
import TableCell from '@mui/material/TableCell'
import TableContainer from '@mui/material/TableContainer'
import TableHead from '@mui/material/TableHead'
import TableRow from '@mui/material/TableRow'
import Typography from '@mui/material/Typography'
import { useState } from 'react'
import { Link as RouterLink, useNavigate, useParams } from 'react-router'
import { ConfirmDialog } from '../../components/ConfirmDialog'
import { ImportDialog } from '../../components/ImportDialog'
import { ScopeChip } from '../../components/ScopeChip'
import {
  type ExamItem,
  STALE_ORDER_MESSAGE,
  downloadExamItemTemplate,
  isStaleOrder,
  useCanManage,
  useDeleteExamItem,
  useDeleteExamSet,
  useExamSet,
  useImportExamItems,
  useReorderExamItems,
  useSaveExamSet,
} from './api'
import { ExamItemDialog } from './ExamItemDialog'
import { ExamSetDialog } from './ExamSetDialog'
import { moveItem } from './reorder'
import { TABLE_MIN_WIDTH } from '../../components/layout'

const FIELD_LABEL: Record<string, string> = { sentence: 'Kalimat', ipa: 'IPA' }

export function ExamSetDetailPage() {
  const { id = '' } = useParams()
  const navigate = useNavigate()
  const set = useExamSet(id)
  const canManage = useCanManage()
  const saveSet = useSaveExamSet()
  const deleteSet = useDeleteExamSet()
  const deleteItem = useDeleteExamItem(id)
  const reorder = useReorderExamItems(id)
  const importItems = useImportExamItems(id)
  const [dialog, setDialog] = useState<
    { kind: 'edit-set' } | { kind: 'add' } | { kind: 'edit'; item: ExamItem } | { kind: 'import' } | null
  >(null)
  const [confirm, setConfirm] = useState<{ kind: 'set' } | { kind: 'item'; item: ExamItem } | null>(null)
  const [error, setError] = useState<string | null>(null)

  if (set.isPending) return <CircularProgress aria-label="Memuat set ujian" />
  if (set.isError) return <Alert severity="error">Set ujian tidak ditemukan.</Alert>
  const data = set.data
  const editable = canManage(data.scope)
  const ids = data.items.map((i) => i.id)

  const move = (index: number, delta: number) => {
    setError(null)
    reorder.mutate(moveItem(ids, index, delta), {
      onError: (err) => setError(isStaleOrder(err) ? STALE_ORDER_MESSAGE : 'Gagal mengubah urutan.'),
    })
  }

  return (
    <Box>
      <Link component={RouterLink} to="/materials/exam-sets" variant="body2">
        ← Set Ujian
      </Link>
      <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2} sx={{ my: 2, alignItems: { sm: 'center' } }}>
        <Box sx={{ flexGrow: 1 }}>
          <Typography variant="h5" component="h1">
            {data.title}
          </Typography>
          <Stack direction="row" spacing={1} useFlexGap sx={{ alignItems: 'center', mt: 0.5, flexWrap: 'wrap' }}>
            <Typography variant="body2" color="text.secondary">
              {data.category}
            </Typography>
            <ScopeChip scope={data.scope} />
          </Stack>
        </Box>
        {editable && (
          <>
            <FormControlLabel
              label="Aktif"
              control={
                <Switch
                  checked={data.active}
                  disabled={saveSet.isPending}
                  onChange={(e) => saveSet.mutate({ id, body: { active: e.target.checked } })}
                />
              }
            />
            <Button startIcon={<EditIcon />} onClick={() => setDialog({ kind: 'edit-set' })}>
              Ubah
            </Button>
            <Button color="error" startIcon={<DeleteIcon />} onClick={() => setConfirm({ kind: 'set' })}>
              Hapus
            </Button>
          </>
        )}
      </Stack>
      {!editable && (
        <Alert severity="info" sx={{ mb: 2 }}>
          Set ujian global hanya dapat dilihat.
        </Alert>
      )}
      {editable && (
        <Stack direction="row" spacing={1} useFlexGap sx={{ mb: 2, flexWrap: 'wrap' }}>
          <Button variant="contained" startIcon={<AddIcon />} onClick={() => setDialog({ kind: 'add' })}>
            Tambah soal
          </Button>
          <Button startIcon={<UploadFileIcon />} onClick={() => setDialog({ kind: 'import' })}>
            Impor soal
          </Button>
        </Stack>
      )}
      {error && (
        <Alert severity="warning" sx={{ mb: 2 }}>
          {error}
        </Alert>
      )}
      <TableContainer component={Paper} variant="outlined">
        <Table aria-label="Daftar soal" sx={{ minWidth: TABLE_MIN_WIDTH }}>
          <TableHead>
            <TableRow>
              <TableCell>No.</TableCell>
              <TableCell>Kalimat</TableCell>
              <TableCell>IPA</TableCell>
              {editable && <TableCell align="right">Aksi</TableCell>}
            </TableRow>
          </TableHead>
          <TableBody>
            {data.items.map((item, index) => (
              <TableRow key={item.id}>
                <TableCell>{item.position}</TableCell>
                <TableCell>{item.sentence}</TableCell>
                <TableCell>/{item.ipa}/</TableCell>
                {editable && (
                  <TableCell align="right" sx={{ whiteSpace: 'nowrap' }}>
                    <IconButton
                      aria-label={`Naikkan soal ${item.position}`}
                      disabled={index === 0 || reorder.isPending}
                      onClick={() => move(index, -1)}
                    >
                      <ArrowUpwardIcon fontSize="small" />
                    </IconButton>
                    <IconButton
                      aria-label={`Turunkan soal ${item.position}`}
                      disabled={index === data.items.length - 1 || reorder.isPending}
                      onClick={() => move(index, 1)}
                    >
                      <ArrowDownwardIcon fontSize="small" />
                    </IconButton>
                    <IconButton aria-label={`Ubah soal ${item.position}`} onClick={() => setDialog({ kind: 'edit', item })}>
                      <EditIcon fontSize="small" />
                    </IconButton>
                    <IconButton aria-label={`Hapus soal ${item.position}`} onClick={() => setConfirm({ kind: 'item', item })}>
                      <DeleteIcon fontSize="small" />
                    </IconButton>
                  </TableCell>
                )}
              </TableRow>
            ))}
            {data.items.length === 0 && (
              <TableRow>
                <TableCell colSpan={4}>
                  <Typography color="text.secondary">Belum ada soal.</Typography>
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </TableContainer>

      {dialog?.kind === 'edit-set' && <ExamSetDialog set={data} onClose={() => setDialog(null)} />}
      {dialog?.kind === 'add' && <ExamItemDialog key="add" setId={id} onClose={() => setDialog(null)} />}
      {dialog?.kind === 'edit' && (
        <ExamItemDialog key={dialog.item.id} setId={id} item={dialog.item} onClose={() => setDialog(null)} />
      )}
      {dialog?.kind === 'import' && (
        <ImportDialog
          title="Impor soal ujian"
          columns="sentence, ipa"
          fieldLabels={FIELD_LABEL}
          successMessage={(n) => `${n} soal ditambahkan di akhir daftar.`}
          pending={importItems.isPending}
          onImport={(file) => importItems.mutateAsync(file)}
          onDownloadTemplate={downloadExamItemTemplate}
          onClose={() => setDialog(null)}
        />
      )}
      <ConfirmDialog
        open={!!confirm}
        title={confirm?.kind === 'set' ? 'Hapus set ujian?' : 'Hapus soal?'}
        message={
          confirm?.kind === 'set'
            ? `"${data.title}" beserta ${data.item_count} soalnya akan dihapus permanen.`
            : 'Soal ini akan dihapus permanen; urutan soal setelahnya ikut naik.'
        }
        confirmLabel="Hapus"
        busy={deleteSet.isPending || deleteItem.isPending}
        onClose={() => setConfirm(null)}
        onConfirm={() => {
          if (confirm?.kind === 'set') {
            deleteSet.mutate(id, { onSuccess: () => void navigate('/materials/exam-sets'), onSettled: () => setConfirm(null) })
          } else if (confirm?.kind === 'item') {
            deleteItem.mutate(confirm.item.id, { onSettled: () => setConfirm(null) })
          }
        }}
      />
    </Box>
  )
}
