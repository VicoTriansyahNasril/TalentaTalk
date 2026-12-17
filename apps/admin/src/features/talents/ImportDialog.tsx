import DownloadIcon from '@mui/icons-material/Download'
import UploadFileIcon from '@mui/icons-material/UploadFile'
import Alert from '@mui/material/Alert'
import Button from '@mui/material/Button'
import Dialog from '@mui/material/Dialog'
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
import { downloadTemplate, type ImportOutcome, useImportTalents } from './api'

const FIELD_LABEL: Record<string, string> = {
  name: 'Nama',
  email: 'Email',
  password: 'Kata sandi',
  header: 'Header',
  file: 'Berkas',
}

export function ImportDialog({ onClose }: { onClose(): void }) {
  const importTalents = useImportTalents()
  const [file, setFile] = useState<File | null>(null)
  const [outcome, setOutcome] = useState<ImportOutcome | null>(null)
  const [error, setError] = useState<string | null>(null)

  const submit = async () => {
    if (!file) return
    setError(null)
    setOutcome(null)
    try {
      setOutcome(await importTalents.mutateAsync(file))
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Impor gagal.')
    }
  }

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="sm">
      <DialogTitle>Impor talenta</DialogTitle>
      <DialogContent>
        <Stack spacing={2}>
          <Typography variant="body2" color="text.secondary">
            Unggah berkas .xlsx atau .csv dengan kolom name, email, password (maksimal 1000 baris, 5 MB). Jika ada
            baris yang salah, tidak ada data yang disimpan.
          </Typography>
          <Stack direction="row" spacing={1}>
            <Button startIcon={<DownloadIcon />} onClick={() => void downloadTemplate().catch(() => setError('Gagal mengunduh template.'))}>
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
          {outcome?.ok && <Alert severity="success">{outcome.created} talenta berhasil diimpor.</Alert>}
          {outcome && !outcome.ok && (
            <>
              <Alert severity="error">Impor dibatalkan. Perbaiki {outcome.errors.length} kesalahan berikut lalu unggah ulang.</Alert>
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
                        <TableCell>{FIELD_LABEL[e.field] ?? e.field}</TableCell>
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
        <Button onClick={onClose}>Tutup</Button>
        <Button variant="contained" disabled={!file || importTalents.isPending} onClick={() => void submit()}>
          Impor
        </Button>
      </DialogActions>
    </Dialog>
  )
}
