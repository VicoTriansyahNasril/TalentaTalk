import { zodResolver } from '@hookform/resolvers/zod'
import AddIcon from '@mui/icons-material/Add'
import Alert from '@mui/material/Alert'
import Box from '@mui/material/Box'
import Button from '@mui/material/Button'
import DialogActions from '@mui/material/DialogActions'
import DialogContent from '@mui/material/DialogContent'
import DialogTitle from '@mui/material/DialogTitle'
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
import { useForm } from 'react-hook-form'
import { z } from 'zod'
import { ApiProblem, applyFieldErrors } from '../../api/problem'
import { type Organization, useCreateOrgAdmin, useCreateOrganization, useOrganizations } from './api'
import { ResponsiveDialog } from '../../components/ResponsiveDialog'
import { TABLE_MIN_WIDTH } from '../../components/layout'

const slugify = (name: string) =>
  name
    .toLowerCase()
    .normalize('NFKD')
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 50)

const orgSchema = z.object({
  name: z.string().trim().min(1, 'Wajib diisi').max(100),
  slug: z.string().regex(/^[a-z0-9](?:[a-z0-9-]{1,48}[a-z0-9])$/, '3–50 karakter: huruf kecil, angka, tanda hubung'),
})
type OrgForm = z.infer<typeof orgSchema>

function CreateOrganizationDialog({ onClose }: { onClose(): void }) {
  const create = useCreateOrganization()
  const [error, setError] = useState<string | null>(null)
  const { register, handleSubmit, setValue, setError: setFieldError, formState } = useForm<OrgForm>({
    resolver: zodResolver(orgSchema),
    defaultValues: { name: '', slug: '' },
  })
  const onSubmit = handleSubmit(async (values) => {
    try {
      await create.mutateAsync(values)
      onClose()
    } catch (err) {
      if (err instanceof ApiProblem && err.status === 409) setFieldError('slug', { message: 'Slug sudah dipakai' })
      else setError(applyFieldErrors(err, setFieldError))
    }
  })
  const nameField = register('name')
  return (
    <ResponsiveDialog open onClose={onClose} fullWidth maxWidth="xs">
      <form onSubmit={onSubmit} noValidate>
        <DialogTitle>Tambah organisasi</DialogTitle>
        <DialogContent>
          <Stack spacing={2} sx={{ pt: 1 }}>
            <TextField
              label="Nama organisasi"
              {...nameField}
              onChange={(e) => {
                void nameField.onChange(e)
                setValue('slug', slugify(e.target.value))
              }}
              error={!!formState.errors.name}
              helperText={formState.errors.name?.message}
            />
            <TextField
              label="Slug"
              {...register('slug')}
              error={!!formState.errors.slug}
              helperText={formState.errors.slug?.message ?? 'Dipakai di URL dan laporan'}
            />
            {error && <Alert severity="error">{error}</Alert>}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={onClose}>Batal</Button>
          <Button type="submit" variant="contained" disabled={formState.isSubmitting}>
            Simpan
          </Button>
        </DialogActions>
      </form>
    </ResponsiveDialog>
  )
}

const adminSchema = z.object({
  name: z.string().trim().min(1, 'Wajib diisi').max(100),
  email: z.email('Email tidak valid'),
  password: z.string().min(8, 'Minimal 8 karakter').max(128),
})
type AdminForm = z.infer<typeof adminSchema>

function CreateAdminDialog({ org, onClose }: { org: Organization; onClose(): void }) {
  const create = useCreateOrgAdmin()
  const [error, setError] = useState<string | null>(null)
  const [done, setDone] = useState(false)
  const { register, handleSubmit, setError: setFieldError, formState } = useForm<AdminForm>({
    resolver: zodResolver(adminSchema),
  })
  const onSubmit = handleSubmit(async (values) => {
    try {
      await create.mutateAsync({ orgId: org.id, ...values })
      setDone(true)
    } catch (err) {
      setError(applyFieldErrors(err, setFieldError))
    }
  })
  return (
    <ResponsiveDialog open onClose={onClose} fullWidth maxWidth="xs">
      <form onSubmit={onSubmit} noValidate>
        <DialogTitle>Admin baru untuk {org.name}</DialogTitle>
        <DialogContent>
          {done ? (
            <Alert severity="success">Admin dibuat. Bagikan email dan kata sandi awal secara aman.</Alert>
          ) : (
            <Stack spacing={2} sx={{ pt: 1 }}>
              <TextField label="Nama" {...register('name')} error={!!formState.errors.name} helperText={formState.errors.name?.message} />
              <TextField label="Email" type="email" {...register('email')} error={!!formState.errors.email} helperText={formState.errors.email?.message} />
              <TextField
                label="Kata sandi awal"
                type="password"
                autoComplete="new-password"
                {...register('password')}
                error={!!formState.errors.password}
                helperText={formState.errors.password?.message}
              />
              {error && <Alert severity="error">{error}</Alert>}
            </Stack>
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={onClose}>{done ? 'Tutup' : 'Batal'}</Button>
          {!done && (
            <Button type="submit" variant="contained" disabled={formState.isSubmitting}>
              Simpan
            </Button>
          )}
        </DialogActions>
      </form>
    </ResponsiveDialog>
  )
}

export function OrganizationsPage() {
  const orgs = useOrganizations()
  const [creating, setCreating] = useState(false)
  const [adminFor, setAdminFor] = useState<Organization | null>(null)
  const rows = orgs.data?.pages.flatMap((p) => p.items) ?? []
  return (
    <Box>
      <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2} sx={{ mb: 3, alignItems: { sm: 'center' } }}>
        <Typography variant="h5" component="h1" sx={{ flexGrow: 1 }}>
          Organisasi
        </Typography>
        <Button variant="contained" startIcon={<AddIcon />} onClick={() => setCreating(true)}>
          Tambah organisasi
        </Button>
      </Stack>
      {orgs.isError && <Alert severity="error">Gagal memuat organisasi.</Alert>}
      <TableContainer component={Paper} variant="outlined">
        <Table aria-label="Daftar organisasi" sx={{ minWidth: TABLE_MIN_WIDTH }}>
          <TableHead>
            <TableRow>
              <TableCell>Nama</TableCell>
              <TableCell>Slug</TableCell>
              <TableCell align="right">Talenta</TableCell>
              <TableCell align="right">Aksi</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {rows.map((o) => (
              <TableRow key={o.id} hover>
                <TableCell>{o.name}</TableCell>
                <TableCell>{o.slug}</TableCell>
                <TableCell align="right">{o.talent_count}</TableCell>
                <TableCell align="right">
                  <Button size="small" onClick={() => setAdminFor(o)}>
                    Tambah admin
                  </Button>
                </TableCell>
              </TableRow>
            ))}
            {!orgs.isPending && rows.length === 0 && (
              <TableRow>
                <TableCell colSpan={4}>
                  <Typography color="text.secondary">Belum ada organisasi.</Typography>
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </TableContainer>
      {orgs.hasNextPage && (
        <Box sx={{ textAlign: 'center', mt: 2 }}>
          <Button onClick={() => void orgs.fetchNextPage()}>Muat lebih banyak</Button>
        </Box>
      )}
      {creating && <CreateOrganizationDialog onClose={() => setCreating(false)} />}
      {adminFor && <CreateAdminDialog key={adminFor.id} org={adminFor} onClose={() => setAdminFor(null)} />}
    </Box>
  )
}
