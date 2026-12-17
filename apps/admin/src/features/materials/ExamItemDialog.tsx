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
import { type ExamItem, useSaveExamItem } from './api'
import { ResponsiveDialog } from '../../components/ResponsiveDialog'

const schema = z.object({
  sentence: z.string().trim().min(1, 'Wajib diisi').max(500, 'Maksimal 500 karakter'),
  ipa: z.string().trim().min(1, 'Wajib diisi').max(500, 'Maksimal 500 karakter'),
})
type FormValues = z.infer<typeof schema>

/** Append (no `item`) or edit an item of exam set `setId`. */
export function ExamItemDialog({ setId, item, onClose }: { setId: string; item?: ExamItem; onClose(): void }) {
  const save = useSaveExamItem(setId)
  const [error, setError] = useState<string | null>(null)
  const {
    register,
    handleSubmit,
    setError: setFieldError,
    formState: { errors, isSubmitting },
  } = useForm<FormValues>({
    resolver: zodResolver(schema),
    defaultValues: { sentence: item?.sentence ?? '', ipa: item?.ipa ?? '' },
  })

  const onSubmit = handleSubmit(async (values) => {
    setError(null)
    try {
      await save.mutateAsync({ id: item?.id, body: values })
      onClose()
    } catch (err) {
      setError(applyFieldErrors(err, setFieldError, 'sentence'))
    }
  })

  return (
    <ResponsiveDialog open onClose={onClose} fullWidth maxWidth="sm">
      <form onSubmit={onSubmit} noValidate>
        <DialogTitle>{item ? 'Ubah soal' : 'Tambah soal'}</DialogTitle>
        <DialogContent>
          <Stack spacing={2} sx={{ pt: 1 }}>
            <TextField
              label="Kalimat"
              multiline
              {...register('sentence')}
              error={!!errors.sentence}
              helperText={errors.sentence?.message}
            />
            <TextField label="IPA" {...register('ipa')} error={!!errors.ipa} helperText={errors.ipa?.message} />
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
