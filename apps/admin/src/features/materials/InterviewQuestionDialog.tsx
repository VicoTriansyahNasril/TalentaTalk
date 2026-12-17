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
import { type InterviewQuestion, useSaveQuestion } from './api'
import { ResponsiveDialog } from '../../components/ResponsiveDialog'

const schema = z.object({
  question: z.string().trim().min(1, 'Wajib diisi').max(1000, 'Maksimal 1000 karakter'),
  position_tag: z.string().trim().max(50, 'Maksimal 50 karakter'),
})
type FormValues = z.infer<typeof schema>

/** Append (no `question`) or edit an interview question. */
export function InterviewQuestionDialog({ question, onClose }: { question?: InterviewQuestion; onClose(): void }) {
  const save = useSaveQuestion()
  const [error, setError] = useState<string | null>(null)
  const {
    register,
    handleSubmit,
    setError: setFieldError,
    formState: { errors, isSubmitting },
  } = useForm<FormValues>({
    resolver: zodResolver(schema),
    defaultValues: { question: question?.question ?? '', position_tag: question?.position_tag ?? '' },
  })

  const onSubmit = handleSubmit(async (values) => {
    setError(null)
    try {
      await save.mutateAsync({ id: question?.id, body: values })
      onClose()
    } catch (err) {
      setError(applyFieldErrors(err, setFieldError, 'question'))
    }
  })

  return (
    <ResponsiveDialog open onClose={onClose} fullWidth maxWidth="sm">
      <form onSubmit={onSubmit} noValidate>
        <DialogTitle>{question ? 'Ubah pertanyaan' : 'Tambah pertanyaan'}</DialogTitle>
        <DialogContent>
          <Stack spacing={2} sx={{ pt: 1 }}>
            <TextField
              label="Pertanyaan"
              multiline
              minRows={2}
              {...register('question')}
              error={!!errors.question}
              helperText={errors.question?.message}
            />
            <TextField
              label="Posisi"
              {...register('position_tag')}
              error={!!errors.position_tag}
              helperText={errors.position_tag?.message ?? 'Opsional, mis. Backend'}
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
