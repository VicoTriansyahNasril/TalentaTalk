import { useInfiniteQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import { api } from '../../api/client'
import { unwrap } from '../../api/problem'
import type { components } from '../../api/schema'

export type Organization = components['schemas']['Organization']
const KEY = ['organizations'] as const

export function useOrganizations() {
  return useInfiniteQuery({
    queryKey: [...KEY, 'list'],
    initialPageParam: undefined as string | undefined,
    queryFn: async ({ pageParam }) =>
      unwrap(await api.GET('/v1/organizations', { params: { query: { cursor: pageParam, limit: 50 } } })),
    getNextPageParam: (last) => last.next_cursor ?? undefined,
  })
}

export function useCreateOrganization() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: async (body: components['schemas']['CreateOrganization']) =>
      unwrap(await api.POST('/v1/organizations', { body })),
    onSuccess: () => client.invalidateQueries({ queryKey: KEY }),
  })
}

export function useCreateOrgAdmin() {
  return useMutation({
    mutationFn: async ({ orgId, ...body }: { orgId: string } & components['schemas']['CreateMember']) =>
      unwrap(await api.POST('/v1/organizations/{id}/admins', { params: { path: { id: orgId } }, body })),
  })
}
