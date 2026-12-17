import type { FieldValues, Path, UseFormSetError } from 'react-hook-form'
import type { components } from './schema'

export type Problem = components['schemas']['Problem']

/** Thrown by query/mutation functions so UIs can show the API's problem details. */
export class ApiProblem extends Error {
  readonly status: number
  readonly problem: Partial<Problem>
  constructor(status: number, problem: Partial<Problem> | undefined) {
    super(problem?.detail ?? problem?.title ?? `HTTP ${status}`)
    this.status = status
    this.problem = problem ?? {}
  }
}

export function unwrap<T>(result: { data?: T; error?: unknown; response: Response }): T {
  if (result.error !== undefined || result.data === undefined) {
    throw new ApiProblem(result.response.status, result.error as Partial<Problem> | undefined)
  }
  return result.data
}

/** Maps 422 field errors (and a 409 duplicate onto `conflictField`) onto react-hook-form fields. */
export function applyFieldErrors<T extends FieldValues>(
  err: unknown,
  setError: UseFormSetError<T>,
  conflictField = 'email',
): string | null {
  if (!(err instanceof ApiProblem)) return 'Terjadi kesalahan. Coba lagi.'
  if (err.status === 409) {
    setError(conflictField as Path<T>, { message: err.problem.detail ?? 'Sudah terdaftar' })
    return null
  }
  if (err.status === 422 && err.problem.errors?.length) {
    for (const e of err.problem.errors) setError(e.field as Path<T>, { message: e.message })
    return null
  }
  return err.message
}
