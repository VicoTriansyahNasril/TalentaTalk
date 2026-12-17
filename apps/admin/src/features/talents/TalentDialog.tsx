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
import { type TalentSummary, useCreateTalent, useUpdateTalent } from './api'
import { ResponsiveDialog } from '../../components/ResponsiveDialog'

const base = {
  name: z.string().trim().min(1, 'Wajib diisi').max(100, 'Maksimal 100 karakter'),
  email: z.email('Email tidak valid'),
}
const createSchema = z.object({ ...base, password: z.string().min(8, 'Minimal 8 karakter').max(128) })
const editSchema = z.object(base)
type FormValues = { name: string; email: string; password?: string }

/** Create (no `talent`) or edit an existing talent. Mount with a `key` to reset between uses. */
export function TalentDialog({ talent, onClose }: { talent?: TalentSummary; onClose(): void }) {
  const editing = !!talent
  const create = useCreateTalent()
  const update = useUpdateTalent()
  const [error, setError] = useState<string | null>(null)
  const {
    register,
    handleSubmit,
    setError: setFieldError,
    formState: { errors, isSubmitting },
  } = useForm<FormValues>({
    resolver: zodResolver(editing ? editSchema : createSchema),
    defaultValues: { name: talent?.name ?? '', email: talent?.email ?? '', password: '' },
  })

  const onSubmit = handleSubmit(async (values) => {
    setError(null)
    try {
      if (talent) await update.mutateAsync({ id: talent.id, name: values.name, email: values.email })
      else await create.mutateAsync({ name: values.name, email: values.email, password: values.password ?? '' })
      onClose()
    } catch (err) {
      setError(applyFieldErrors(err, setFieldError))
    }
  })

  return (
    <ResponsiveDialog open onClose={onClose} fullWidth maxWidth="xs">
      <form onSubmit={onSubmit} noValidate>
        <DialogTitle>{editing ? 'Ubah talenta' : 'Tambah talenta'}</DialogTitle>
        <DialogContent>
          <Stack spacing={2} sx={{ pt: 1 }}>
            <TextField label="Nama" {...register('name')} error={!!errors.name} helperText={errors.name?.message} />
            <TextField
              label="Email"
              type="email"
              {...register('email')}
              error={!!errors.email}
              helperText={errors.email?.message}
            />
            {!editing && (
              <TextField
                label="Kata sandi awal"
                type="password"
                autoComplete="new-password"
                {...register('password')}
                error={!!errors.password}
                helperText={errors.password?.message ?? 'Minimal 8 karakter'}
              />
            )}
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
