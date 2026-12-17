import { ImportDialog as GenericImportDialog } from '../../components/ImportDialog'
import { downloadTemplate, useImportTalents } from './api'

const FIELD_LABEL: Record<string, string> = {
  name: 'Nama',
  email: 'Email',
  password: 'Kata sandi',
}

export function ImportDialog({ onClose }: { onClose(): void }) {
  const importTalents = useImportTalents()
  return (
    <GenericImportDialog
      title="Impor talenta"
      columns="name, email, password"
      fieldLabels={FIELD_LABEL}
      successMessage={(n) => `${n} talenta berhasil diimpor.`}
      pending={importTalents.isPending}
      onImport={(file) => importTalents.mutateAsync(file)}
      onDownloadTemplate={downloadTemplate}
      onClose={onClose}
    />
  )
}
