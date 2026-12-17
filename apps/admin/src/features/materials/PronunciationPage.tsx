import AddIcon from '@mui/icons-material/Add'
import DeleteIcon from '@mui/icons-material/Delete'
import EditIcon from '@mui/icons-material/Edit'
import UploadFileIcon from '@mui/icons-material/UploadFile'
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
import { ImportDialog } from '../../components/ImportDialog'
import { ScopeChip } from '../../components/ScopeChip'
import { useDebounced } from '../../hooks/useDebounced'
import {
  DIFFICULTY_LABEL,
  KIND_LABEL,
  type PronunciationItem,
  type PronunciationKind,
  type Scope,
  downloadPronunciationTemplate,
  useCanManage,
  useDeletePronunciationItem,
  useImportPronunciation,
  useIsOrgAdmin,
  usePronunciationItems,
} from './api'
import { PronunciationDialog } from './PronunciationDialog'
import { TABLE_MIN_WIDTH } from '../../components/layout'

const selectProps = { select: { native: true }, inputLabel: { shrink: true } } as const
const FIELD_LABEL: Record<string, string> = {
  kind: 'Jenis',
  category: 'Kategori',
  text: 'Teks',
  ipa: 'IPA',
  meaning: 'Arti',
  definition: 'Definisi',
  difficulty: 'Kesulitan',
}

export function PronunciationPage() {
  const [search, setSearch] = useState('')
  const [kind, setKind] = useState<PronunciationKind | ''>('')
  const [scope, setScope] = useState<Scope | ''>('')
  const q = useDebounced(search.trim())
  const items = usePronunciationItems({ kind: kind || undefined, scope: scope || undefined, q })
  const canManage = useCanManage()
  const isOrgAdmin = useIsOrgAdmin()
  const remove = useDeletePronunciationItem()
  const importItems = useImportPronunciation()
  const [dialog, setDialog] = useState<
    { kind: 'create' } | { kind: 'edit'; item: PronunciationItem } | { kind: 'import' } | null
  >(null)
  const [confirm, setConfirm] = useState<PronunciationItem | null>(null)
  const rows = items.data?.pages.flatMap((p) => p.items) ?? []

  return (
    <Box>
      <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2} sx={{ mb: 3, alignItems: { sm: 'center' } }}>
        <Typography variant="h5" component="h1" sx={{ flexGrow: 1 }}>
          Materi Pengucapan
        </Typography>
        <Button startIcon={<UploadFileIcon />} onClick={() => setDialog({ kind: 'import' })}>
          Impor
        </Button>
        <Button variant="contained" startIcon={<AddIcon />} onClick={() => setDialog({ kind: 'create' })}>
          Tambah materi
        </Button>
      </Stack>
      <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2} sx={{ mb: 2 }}>
        <TextField
          select
          size="small"
          label="Jenis"
          value={kind}
          onChange={(e) => setKind(e.target.value as PronunciationKind | '')}
          slotProps={selectProps}
          sx={{ minWidth: 160 }}
        >
          <option value="">Semua</option>
          {Object.entries(KIND_LABEL).map(([value, label]) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </TextField>
        {isOrgAdmin && (
          <TextField
            select
            size="small"
            label="Sumber"
            value={scope}
            onChange={(e) => setScope(e.target.value as Scope | '')}
            slotProps={selectProps}
            sx={{ minWidth: 160 }}
          >
            <option value="">Semua</option>
            <option value="organization">Organisasi</option>
            <option value="global">Global</option>
          </TextField>
        )}
        <TextField
          label="Cari teks, IPA, atau arti"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          size="small"
          sx={{ width: { xs: '100%', sm: 320 } }}
        />
      </Stack>
      {items.isError && <Alert severity="error">Gagal memuat materi.</Alert>}
      {remove.isError && <Alert severity="error">Gagal menghapus materi.</Alert>}
      <TableContainer component={Paper} variant="outlined">
        <Table aria-label="Daftar materi pengucapan" sx={{ minWidth: TABLE_MIN_WIDTH }}>
          <TableHead>
            <TableRow>
              <TableCell>Jenis</TableCell>
              <TableCell>Kategori</TableCell>
              <TableCell>Teks</TableCell>
              <TableCell>IPA</TableCell>
              <TableCell>Arti</TableCell>
              <TableCell>Kesulitan</TableCell>
              <TableCell>Sumber</TableCell>
              <TableCell align="right">Aksi</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {rows.map((item) => (
              <TableRow key={item.id} hover>
                <TableCell>{KIND_LABEL[item.kind]}</TableCell>
                <TableCell>{item.category}</TableCell>
                <TableCell>{item.text}</TableCell>
                <TableCell>/{item.ipa}/</TableCell>
                <TableCell>{item.meaning ?? '-'}</TableCell>
                <TableCell>{DIFFICULTY_LABEL[item.difficulty]}</TableCell>
                <TableCell>
                  <ScopeChip scope={item.scope} />
                </TableCell>
                <TableCell align="right">
                  {canManage(item.scope) && (
                    <>
                      <IconButton aria-label={`Ubah ${item.text}`} onClick={() => setDialog({ kind: 'edit', item })}>
                        <EditIcon fontSize="small" />
                      </IconButton>
                      <IconButton aria-label={`Hapus ${item.text}`} onClick={() => setConfirm(item)}>
                        <DeleteIcon fontSize="small" />
                      </IconButton>
                    </>
                  )}
                </TableCell>
              </TableRow>
            ))}
            {!items.isPending && rows.length === 0 && (
              <TableRow>
                <TableCell colSpan={8}>
                  <Typography color="text.secondary">
                    {q || kind || scope ? 'Tidak ada materi yang cocok.' : 'Belum ada materi pengucapan.'}
                  </Typography>
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </TableContainer>
      {items.hasNextPage && (
        <Box sx={{ textAlign: 'center', mt: 2 }}>
          <Button onClick={() => void items.fetchNextPage()} disabled={items.isFetchingNextPage}>
            Muat lebih banyak
          </Button>
        </Box>
      )}

      {dialog?.kind === 'create' && <PronunciationDialog key="create" onClose={() => setDialog(null)} />}
      {dialog?.kind === 'edit' && (
        <PronunciationDialog key={dialog.item.id} item={dialog.item} onClose={() => setDialog(null)} />
      )}
      {dialog?.kind === 'import' && (
        <ImportDialog
          title="Impor materi pengucapan"
          columns="kind, category, text, ipa, meaning, definition, difficulty"
          fieldLabels={FIELD_LABEL}
          successMessage={(n) => `${n} materi berhasil diimpor.`}
          pending={importItems.isPending}
          onImport={(file) => importItems.mutateAsync(file)}
          onDownloadTemplate={downloadPronunciationTemplate}
          onClose={() => setDialog(null)}
        />
      )}
      <ConfirmDialog
        open={!!confirm}
        title="Hapus materi?"
        message={`"${confirm?.text ?? ''}" akan dihapus permanen.`}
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
