import AddIcon from '@mui/icons-material/Add'
import ArrowDownwardIcon from '@mui/icons-material/ArrowDownward'
import ArrowUpwardIcon from '@mui/icons-material/ArrowUpward'
import DeleteIcon from '@mui/icons-material/Delete'
import EditIcon from '@mui/icons-material/Edit'
import UploadFileIcon from '@mui/icons-material/UploadFile'
import Alert from '@mui/material/Alert'
import Box from '@mui/material/Box'
import Button from '@mui/material/Button'
import IconButton from '@mui/material/IconButton'
import Paper from '@mui/material/Paper'
import Stack from '@mui/material/Stack'
import Switch from '@mui/material/Switch'
import Tab from '@mui/material/Tab'
import Table from '@mui/material/Table'
import TableBody from '@mui/material/TableBody'
import TableCell from '@mui/material/TableCell'
import TableContainer from '@mui/material/TableContainer'
import TableHead from '@mui/material/TableHead'
import TableRow from '@mui/material/TableRow'
import Tabs from '@mui/material/Tabs'
import Typography from '@mui/material/Typography'
import { useState } from 'react'
import { ConfirmDialog } from '../../components/ConfirmDialog'
import { ImportDialog } from '../../components/ImportDialog'
import {
  type InterviewQuestion,
  STALE_ORDER_MESSAGE,
  type Scope,
  downloadQuestionTemplate,
  isStaleOrder,
  useDeleteQuestion,
  useImportQuestions,
  useInterviewQuestions,
  useIsOrgAdmin,
  useReorderQuestions,
  useSaveQuestion,
} from './api'
import { InterviewQuestionDialog } from './InterviewQuestionDialog'
import { moveItem } from './reorder'
import { TABLE_MIN_WIDTH } from '../../components/layout'

const FIELD_LABEL: Record<string, string> = { question: 'Pertanyaan', position_tag: 'Posisi', active: 'Aktif' }

export function InterviewQuestionsPage() {
  const isOrgAdmin = useIsOrgAdmin()
  // Org admins edit their own list and can view the global one; platform admins edit the global list.
  const [tab, setTab] = useState<Scope>(isOrgAdmin ? 'organization' : 'global')
  const editable = !isOrgAdmin || tab === 'organization'
  const questions = useInterviewQuestions(tab)
  const reorder = useReorderQuestions(tab)
  const save = useSaveQuestion()
  const remove = useDeleteQuestion()
  const importQuestions = useImportQuestions()
  const [dialog, setDialog] = useState<
    { kind: 'create' } | { kind: 'edit'; question: InterviewQuestion } | { kind: 'import' } | null
  >(null)
  const [confirm, setConfirm] = useState<InterviewQuestion | null>(null)
  const [error, setError] = useState<string | null>(null)
  const rows = questions.data ?? []
  const ids = rows.map((q) => q.id)

  const move = (index: number, delta: number) => {
    setError(null)
    reorder.mutate(moveItem(ids, index, delta), {
      onError: (err) => setError(isStaleOrder(err) ? STALE_ORDER_MESSAGE : 'Gagal mengubah urutan.'),
    })
  }

  return (
    <Box>
      <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2} sx={{ mb: 2, alignItems: { sm: 'center' } }}>
        <Typography variant="h5" component="h1" sx={{ flexGrow: 1 }}>
          Pertanyaan Wawancara
        </Typography>
        {editable && (
          <>
            <Button startIcon={<UploadFileIcon />} onClick={() => setDialog({ kind: 'import' })}>
              Impor
            </Button>
            <Button variant="contained" startIcon={<AddIcon />} onClick={() => setDialog({ kind: 'create' })}>
              Tambah pertanyaan
            </Button>
          </>
        )}
      </Stack>
      {isOrgAdmin && (
        <Tabs
          value={tab}
          onChange={(_e, value: Scope) => {
            setTab(value)
            setError(null)
          }}
          sx={{ mb: 2 }}
        >
          <Tab value="organization" label="Organisasi" />
          <Tab value="global" label="Global" />
        </Tabs>
      )}
      {!editable && (
        <Alert severity="info" sx={{ mb: 2 }}>
          Pertanyaan global hanya dapat dilihat.
        </Alert>
      )}
      {questions.isError && <Alert severity="error">Gagal memuat pertanyaan.</Alert>}
      {error && (
        <Alert severity="warning" sx={{ mb: 2 }}>
          {error}
        </Alert>
      )}
      <TableContainer component={Paper} variant="outlined">
        <Table aria-label="Daftar pertanyaan wawancara" sx={{ minWidth: TABLE_MIN_WIDTH }}>
          <TableHead>
            <TableRow>
              <TableCell>No.</TableCell>
              <TableCell>Pertanyaan</TableCell>
              <TableCell>Posisi</TableCell>
              <TableCell>Aktif</TableCell>
              {editable && <TableCell align="right">Aksi</TableCell>}
            </TableRow>
          </TableHead>
          <TableBody>
            {rows.map((q, index) => (
              <TableRow key={q.id}>
                <TableCell>{q.position}</TableCell>
                <TableCell>{q.question}</TableCell>
                <TableCell>{q.position_tag ?? '-'}</TableCell>
                <TableCell>
                  <Switch
                    checked={q.active}
                    disabled={!editable || save.isPending}
                    slotProps={{ input: { 'aria-label': `Aktif pertanyaan ${q.position}` } }}
                    onChange={(e) => save.mutate({ id: q.id, body: { active: e.target.checked } })}
                  />
                </TableCell>
                {editable && (
                  <TableCell align="right" sx={{ whiteSpace: 'nowrap' }}>
                    <IconButton
                      aria-label={`Naikkan pertanyaan ${q.position}`}
                      disabled={index === 0 || reorder.isPending}
                      onClick={() => move(index, -1)}
                    >
                      <ArrowUpwardIcon fontSize="small" />
                    </IconButton>
                    <IconButton
                      aria-label={`Turunkan pertanyaan ${q.position}`}
                      disabled={index === rows.length - 1 || reorder.isPending}
                      onClick={() => move(index, 1)}
                    >
                      <ArrowDownwardIcon fontSize="small" />
                    </IconButton>
                    <IconButton
                      aria-label={`Ubah pertanyaan ${q.position}`}
                      onClick={() => setDialog({ kind: 'edit', question: q })}
                    >
                      <EditIcon fontSize="small" />
                    </IconButton>
                    <IconButton aria-label={`Hapus pertanyaan ${q.position}`} onClick={() => setConfirm(q)}>
                      <DeleteIcon fontSize="small" />
                    </IconButton>
                  </TableCell>
                )}
              </TableRow>
            ))}
            {!questions.isPending && rows.length === 0 && (
              <TableRow>
                <TableCell colSpan={5}>
                  <Typography color="text.secondary">Belum ada pertanyaan.</Typography>
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </TableContainer>

      {dialog?.kind === 'create' && <InterviewQuestionDialog key="create" onClose={() => setDialog(null)} />}
      {dialog?.kind === 'edit' && (
        <InterviewQuestionDialog key={dialog.question.id} question={dialog.question} onClose={() => setDialog(null)} />
      )}
      {dialog?.kind === 'import' && (
        <ImportDialog
          title="Impor pertanyaan wawancara"
          columns="question, position_tag, active"
          fieldLabels={FIELD_LABEL}
          successMessage={(n) => `${n} pertanyaan ditambahkan di akhir daftar.`}
          pending={importQuestions.isPending}
          onImport={(file) => importQuestions.mutateAsync(file)}
          onDownloadTemplate={downloadQuestionTemplate}
          onClose={() => setDialog(null)}
        />
      )}
      <ConfirmDialog
        open={!!confirm}
        title="Hapus pertanyaan?"
        message="Pertanyaan ini akan dihapus permanen; urutan pertanyaan setelahnya ikut naik."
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
