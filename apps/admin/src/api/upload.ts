import { ApiProblem } from './problem'
import type { components } from './schema'

export type RowError = components['schemas']['RowError']
export type ImportOutcome = { ok: true; created: number } | { ok: false; errors: RowError[] }

/** Multipart body for an import upload (field `file`), typed for openapi-fetch. */
export function importBody(file: File) {
  const form = new FormData()
  form.append('file', file)
  return { body: form as never, bodySerializer: (body: unknown) => body as FormData }
}

/** Maps an import response: 200 → created count, 422 → row errors, anything else throws. */
export function importOutcome(result: {
  data?: { created: number }
  error?: unknown
  response: Response
}): ImportOutcome {
  const { data, error, response } = result
  if (data) return { ok: true, created: data.created }
  if (response.status === 422 && error && typeof error === 'object' && 'errors' in error) {
    return { ok: false, errors: (error as { errors: RowError[] }).errors }
  }
  if (response.status === 413) throw new ApiProblem(413, { detail: 'Berkas terlalu besar (maksimal 5 MB).' })
  throw new ApiProblem(response.status, error as never)
}

/** Saves a downloaded blob (import templates) under `filename`. */
export function saveBlob(data: unknown, response: Response, filename: string) {
  if (!data) throw new ApiProblem(response.status, undefined)
  const url = URL.createObjectURL(data as Blob)
  const a = document.createElement('a')
  a.href = url
  a.download = filename
  a.click()
  URL.revokeObjectURL(url)
}
