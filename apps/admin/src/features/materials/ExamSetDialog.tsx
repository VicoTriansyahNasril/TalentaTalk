import { zodResolver } from '@hookform/resolvers/zod'
import Alert from '@mui/material/Alert'
import Button from '@mui/material/Button'
import DialogActions from '@mui/material/DialogActions'
import DialogContent from '@mui/material/DialogContent'
import DialogTitle from '@mui/material/DialogTitle'
import Stack from '@mui/material/Stack'
import TextField from '@mui/material/TextField'
import { useState } from 'react'
import { useForm } from 'react-hook-form'
import { z } from 'zod'
import { applyFieldErrors } from '../../api/problem'
import { type ExamSet, useSaveExamSet } from './api'
import { ResponsiveDialog } from '../../components/ResponsiveDialog'

const schema = z.object({
  title: z.string().trim().min(1, 'Wajib diisi').max(150, 'Maksimal 150 karakter'),
  category: z.string().trim().min(1, 'Wajib diisi').max(50, 'Maksimal 50 karakter'),
})
type FormValues = z.infer<typeof schema>

/** Create (no `set`) or rename an exam set. */
export function ExamSetDialog({ set, onClose }: { set?: ExamSet; onClose(): void }) {
  const save = useSaveExamSet()
  const [error, setError] = useState<string | null>(null)
  const {
    register,
    handleSubmit,
    setError: setFieldError,
    formState: { errors, isSubmitting },
  } = useForm<FormValues>({
    resolver: zodResolver(schema),
    defaultValues: { title: set?.title ?? '', category: set?.category ?? '' },
  })

  const onSubmit = handleSubmit(async (values) => {
    setError(null)
    try {
      await save.mutateAsync({ id: set?.id, body: values })
      onClose()
    } catch (err) {
      setError(applyFieldErrors(err, setFieldError, 'title'))
    }
  })

  return (
    <ResponsiveDialog open onClose={onClose} fullWidth maxWidth="xs">
      <form onSubmit={onSubmit} noValidate>
        <DialogTitle>{set ? 'Ubah set ujian' : 'Tambah set ujian'}</DialogTitle>
        <DialogContent>
          <Stack spacing={2} sx={{ pt: 1 }}>
            <TextField label="Judul" {...register('title')} error={!!errors.title} helperText={errors.title?.message} />
            <TextField
              label="Kategori"
              {...register('category')}
              error={!!errors.category}
              helperText={errors.category?.message}
            />
            {error && <Alert severity="error">{error}</Alert>}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={onClose}>Batal</Button>
          <Button type="submit" variant="contained" disabled={isSubmitting}>
            Simpan
          </Button>
        </DialogActions>
      </form>
    </ResponsiveDialog>
  )
}
