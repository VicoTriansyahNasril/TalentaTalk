import { useInfiniteQuery, useQuery } from '@tanstack/react-query'
import { api } from '../../api/client'
import { unwrap } from '../../api/problem'
import type { components } from '../../api/schema'
import type { HistoryKind } from '../analytics/api'

export type ProgressStats = components['schemas']['ProgressStats']
export type HistoryItem = components['schemas']['HistoryItem']
export type ExamSession = components['schemas']['ExamSession']
export type ConversationSession = components['schemas']['ConversationSession']

export function useTalent(id: string) {
  return useQuery({
    queryKey: ['talents', 'detail', id],
    queryFn: async () => unwrap(await api.GET('/v1/talents/{id}', { params: { path: { id } } })),
  })
}

export function useTalentProgress(id: string) {
  return useQuery({
    queryKey: ['talents', 'progress', id],
    queryFn: async () => unwrap(await api.GET('/v1/talents/{id}/progress', { params: { path: { id } } })),
  })
}

export function useTalentHistory(id: string, kind: HistoryKind | null) {
  return useInfiniteQuery({
    queryKey: ['talents', 'history', id, kind],
    initialPageParam: undefined as string | undefined,
    queryFn: async ({ pageParam }) =>
      unwrap(
        await api.GET('/v1/talents/{id}/history', {
          params: { path: { id }, query: { kind: kind ?? undefined, cursor: pageParam, limit: 20 } },
        }),
      ),
    getNextPageParam: (last) => last.next_cursor ?? undefined,
  })
}

export function useTalentExam(id: string, sessionId: string) {
  return useQuery({
    queryKey: ['talents', 'exam', id, sessionId],
    queryFn: async () =>
      unwrap(
        await api.GET('/v1/talents/{id}/exam-sessions/{session_id}', {
          params: { path: { id, session_id: sessionId } },
        }),
      ),
  })
}

export function useTalentConversation(id: string, sessionId: string) {
  return useQuery({
    queryKey: ['talents', 'conversation', id, sessionId],
    queryFn: async () =>
      unwrap(
        await api.GET('/v1/talents/{id}/conversations/{session_id}', {
          params: { path: { id, session_id: sessionId } },
        }),
      ),
  })
}

export const LEVEL_LABEL: Record<string, string> = {
  beginner: 'Pemula',
  intermediate: 'Menengah',
  advanced: 'Mahir',
}

/** Detail page of a history row (practice attempts have none). */
export function historyLink(talentId: string, item: HistoryItem): string | null {
  switch (item.kind) {
    case 'exam':
    case 'placement':
      return `/talents/${talentId}/exams/${item.id}`
    case 'conversation':
    case 'interview':
      return `/talents/${talentId}/conversations/${item.id}`
    default:
      return null
  }
}
