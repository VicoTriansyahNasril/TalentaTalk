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
import { type ConversationTopic, LEVEL_LABEL, useSaveTopic } from './api'
import { ResponsiveDialog } from '../../components/ResponsiveDialog'

const schema = z.object({
  title: z.string().trim().min(1, 'Wajib diisi').max(150, 'Maksimal 150 karakter'),
  description: z.string().trim().max(2000, 'Maksimal 2000 karakter'),
  level: z.enum(['beginner', 'intermediate', 'advanced']),
})
type FormValues = z.infer<typeof schema>

/** Create (no `topic`) or edit a conversation topic. */
export function TopicDialog({ topic, onClose }: { topic?: ConversationTopic; onClose(): void }) {
  const save = useSaveTopic()
  const [error, setError] = useState<string | null>(null)
  const {
    register,
    handleSubmit,
    setError: setFieldError,
    formState: { errors, isSubmitting },
  } = useForm<FormValues>({
    resolver: zodResolver(schema),
    defaultValues: {
      title: topic?.title ?? '',
      description: topic?.description ?? '',
      level: topic?.level ?? 'beginner',
    },
  })

  const onSubmit = handleSubmit(async (values) => {
    setError(null)
    try {
      await save.mutateAsync({ id: topic?.id, body: values })
      onClose()
    } catch (err) {
      setError(applyFieldErrors(err, setFieldError, 'title'))
    }
  })

  return (
    <ResponsiveDialog open onClose={onClose} fullWidth maxWidth="sm">
      <form onSubmit={onSubmit} noValidate>
        <DialogTitle>{topic ? 'Ubah topik' : 'Tambah topik'}</DialogTitle>
        <DialogContent>
          <Stack spacing={2} sx={{ pt: 1 }}>
            <TextField label="Judul" {...register('title')} error={!!errors.title} helperText={errors.title?.message} />
            <TextField
              select
              label="Level"
              slotProps={{ select: { native: true }, inputLabel: { shrink: true } }}
              {...register('level')}
            >
              {Object.entries(LEVEL_LABEL).map(([value, label]) => (
                <option key={value} value={value}>
                  {label}
                </option>
              ))}
            </TextField>
            <TextField
              label="Deskripsi"
              multiline
              minRows={3}
              {...register('description')}
              error={!!errors.description}
              helperText={errors.description?.message}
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
