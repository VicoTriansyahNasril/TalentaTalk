import { useInfiniteQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import { api } from '../../api/client'
import { ApiProblem, unwrap } from '../../api/problem'
import type { components } from '../../api/schema'
import { importBody, importOutcome, saveBlob } from '../../api/upload'

export type TalentSummary = components['schemas']['TalentSummary']
export type TalentDetail = components['schemas']['TalentDetail']

const KEY = ['talents'] as const

export function useTalents(q: string) {
  return useInfiniteQuery({
    queryKey: [...KEY, 'list', q],
    initialPageParam: undefined as string | undefined,
    queryFn: async ({ pageParam }) =>
      unwrap(
        await api.GET('/v1/talents', {
          params: { query: { q: q || undefined, cursor: pageParam, limit: 20 } },
        }),
      ),
    getNextPageParam: (last) => last.next_cursor ?? undefined,
  })
}

function useInvalidate() {
  const client = useQueryClient()
  return () => client.invalidateQueries({ queryKey: KEY })
}

export function useCreateTalent() {
  const invalidate = useInvalidate()
  return useMutation({
    mutationFn: async (body: components['schemas']['CreateTalent']) =>
      unwrap(await api.POST('/v1/talents', { body })),
    onSuccess: invalidate,
  })
}

export function useUpdateTalent() {
  const invalidate = useInvalidate()
  return useMutation({
    mutationFn: async ({ id, ...body }: { id: string } & components['schemas']['UpdateTalent']) =>
      unwrap(await api.PATCH('/v1/talents/{id}', { params: { path: { id } }, body })),
    onSuccess: invalidate,
  })
}

export function useSetTalentActive() {
  const invalidate = useInvalidate()
  return useMutation({
    mutationFn: async ({ id, active }: { id: string; active: boolean }) => {
      const path = active ? '/v1/talents/{id}/activate' : '/v1/talents/{id}/deactivate'
      const { error, response } = await api.POST(path, { params: { path: { id } } })
      if (error !== undefined || !response.ok) throw new ApiProblem(response.status, error)
    },
    onSuccess: invalidate,
  })
}

export function useImportTalents() {
  const invalidate = useInvalidate()
  return useMutation({
    mutationFn: async (file: File) => importOutcome(await api.POST('/v1/talents/import', importBody(file))),
    onSuccess: (outcome) => {
      if (outcome.ok) void invalidate()
    },
  })
}

export async function downloadTemplate() {
  const { data, response } = await api.GET('/v1/talents/import/template', { parseAs: 'blob' })
  saveBlob(data, response, 'template-impor-talenta.xlsx')
}
