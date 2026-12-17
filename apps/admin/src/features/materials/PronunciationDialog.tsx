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
import { DIFFICULTY_LABEL, KIND_LABEL, type PronunciationItem, useSavePronunciationItem } from './api'
import { ResponsiveDialog } from '../../components/ResponsiveDialog'

const required = (max: number) => z.string().trim().min(1, 'Wajib diisi').max(max, `Maksimal ${max} karakter`)
const schema = z.object({
  kind: z.enum(['phoneme', 'word', 'sentence']),
  category: required(50),
  text: required(500),
  ipa: required(500),
  meaning: z.string().trim().max(200, 'Maksimal 200 karakter'),
  definition: z.string().trim().max(1000, 'Maksimal 1000 karakter'),
  difficulty: z.enum(['easy', 'medium', 'hard']),
})
type FormValues = z.infer<typeof schema>

const selectProps = { select: { native: true }, inputLabel: { shrink: true } } as const

/** Create (no `item`) or edit a pronunciation item. */
export function PronunciationDialog({ item, onClose }: { item?: PronunciationItem; onClose(): void }) {
  const save = useSavePronunciationItem()
  const [error, setError] = useState<string | null>(null)
  const {
    register,
    handleSubmit,
    setError: setFieldError,
    formState: { errors, isSubmitting },
  } = useForm<FormValues>({
    resolver: zodResolver(schema),
    defaultValues: {
      kind: item?.kind ?? 'word',
      category: item?.category ?? '',
      text: item?.text ?? '',
      ipa: item?.ipa ?? '',
      meaning: item?.meaning ?? '',
      definition: item?.definition ?? '',
      difficulty: item?.difficulty ?? 'medium',
    },
  })

  const onSubmit = handleSubmit(async (values) => {
    setError(null)
    try {
      await save.mutateAsync({ id: item?.id, body: values })
      onClose()
    } catch (err) {
      setError(applyFieldErrors(err, setFieldError, 'text'))
    }
  })

  return (
    <ResponsiveDialog open onClose={onClose} fullWidth maxWidth="sm">
      <form onSubmit={onSubmit} noValidate>
        <DialogTitle>{item ? 'Ubah materi pengucapan' : 'Tambah materi pengucapan'}</DialogTitle>
        <DialogContent>
          <Stack spacing={2} sx={{ pt: 1 }}>
            <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2}>
              <TextField select label="Jenis" fullWidth slotProps={selectProps} {...register('kind')}>
                {Object.entries(KIND_LABEL).map(([value, label]) => (
                  <option key={value} value={value}>
                    {label}
                  </option>
                ))}
              </TextField>
              <TextField select label="Kesulitan" fullWidth slotProps={selectProps} {...register('difficulty')}>
                {Object.entries(DIFFICULTY_LABEL).map(([value, label]) => (
                  <option key={value} value={value}>
                    {label}
                  </option>
                ))}
              </TextField>
            </Stack>
            <TextField
              label="Kategori"
              {...register('category')}
              error={!!errors.category}
              helperText={errors.category?.message ?? 'Fonem (mis. æ) atau pasangan kontras (mis. i-ɪ)'}
            />
            <TextField label="Teks" {...register('text')} error={!!errors.text} helperText={errors.text?.message} />
            <TextField label="IPA" {...register('ipa')} error={!!errors.ipa} helperText={errors.ipa?.message} />
            <TextField
              label="Arti"
              {...register('meaning')}
              error={!!errors.meaning}
              helperText={errors.meaning?.message}
            />
            <TextField
              label="Definisi"
              multiline
              minRows={2}
              {...register('definition')}
              error={!!errors.definition}
              helperText={errors.definition?.message}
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
