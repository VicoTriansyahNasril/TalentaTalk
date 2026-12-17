import DownloadIcon from '@mui/icons-material/Download'
import UploadFileIcon from '@mui/icons-material/UploadFile'
import Alert from '@mui/material/Alert'
import Button from '@mui/material/Button'
import DialogActions from '@mui/material/DialogActions'
import DialogContent from '@mui/material/DialogContent'
import DialogTitle from '@mui/material/DialogTitle'
import Stack from '@mui/material/Stack'
import Table from '@mui/material/Table'
import TableBody from '@mui/material/TableBody'
import TableCell from '@mui/material/TableCell'
import TableContainer from '@mui/material/TableContainer'
import TableHead from '@mui/material/TableHead'
import TableRow from '@mui/material/TableRow'
import Typography from '@mui/material/Typography'
import { useState } from 'react'
import type { ImportOutcome } from '../api/upload'
import { ResponsiveDialog } from './ResponsiveDialog'

const COMMON_LABELS: Record<string, string> = { header: 'Header', file: 'Berkas' }

/** Generic .xlsx/.csv import: template download, upload and the row-error report. */
export function ImportDialog(props: {
  title: string
  /** Expected columns, e.g. "name, email, password". */
  columns: string
  /** Column labels shown in the error table (by API field name). */
  fieldLabels: Record<string, string>
  successMessage(created: number): string
  pending: boolean
  onImport(file: File): Promise<ImportOutcome>
  onDownloadTemplate(): Promise<void>
  onClose(): void
}) {
  const [file, setFile] = useState<File | null>(null)
  const [outcome, setOutcome] = useState<ImportOutcome | null>(null)
  const [error, setError] = useState<string | null>(null)
  const labels = { ...COMMON_LABELS, ...props.fieldLabels }

  const submit = async () => {
    if (!file) return
    setError(null)
    setOutcome(null)
    try {
      setOutcome(await props.onImport(file))
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Impor gagal.')
    }
  }

  return (
    <ResponsiveDialog open onClose={props.onClose} fullWidth maxWidth="sm">
      <DialogTitle>{props.title}</DialogTitle>
      <DialogContent>
        <Stack spacing={2}>
          <Typography variant="body2" color="text.secondary">
            Unggah berkas .xlsx atau .csv dengan kolom {props.columns} (maksimal 1000 baris, 5 MB). Jika ada baris yang
            salah, tidak ada data yang disimpan.
          </Typography>
          <Stack direction="row" spacing={1} useFlexGap sx={{ flexWrap: 'wrap' }}>
            <Button
              startIcon={<DownloadIcon />}
              onClick={() => void props.onDownloadTemplate().catch(() => setError('Gagal mengunduh template.'))}
            >
              Unduh template
            </Button>
            <Button component="label" startIcon={<UploadFileIcon />} variant="outlined">
              Pilih berkas
              <input
                hidden
                type="file"
                aria-label="Berkas impor"
                accept=".xlsx,.csv,text/csv,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
                onChange={(e) => {
                  setFile(e.target.files?.[0] ?? null)
                  setOutcome(null)
                }}
              />
            </Button>
          </Stack>
          {file && <Typography variant="body2">Berkas: {file.name}</Typography>}
          {error && <Alert severity="error">{error}</Alert>}
          {outcome?.ok && <Alert severity="success">{props.successMessage(outcome.created)}</Alert>}
          {outcome && !outcome.ok && (
            <>
              <Alert severity="error">
                Impor dibatalkan. Perbaiki {outcome.errors.length} kesalahan berikut lalu unggah ulang.
              </Alert>
              <TableContainer sx={{ maxHeight: 280 }}>
                <Table size="small" stickyHeader aria-label="Kesalahan impor">
                  <TableHead>
                    <TableRow>
                      <TableCell>Baris</TableCell>
                      <TableCell>Kolom</TableCell>
                      <TableCell>Pesan</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {outcome.errors.map((e, i) => (
                      <TableRow key={`${e.row}-${e.field}-${i}`}>
                        <TableCell>{e.row || '-'}</TableCell>
                        <TableCell>{labels[e.field] ?? e.field}</TableCell>
                        <TableCell>{e.message}</TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>
            </>
          )}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button onClick={props.onClose}>Tutup</Button>
        <Button variant="contained" disabled={!file || props.pending} onClick={() => void submit()}>
          Impor
        </Button>
      </DialogActions>
    </ResponsiveDialog>
  )
}
