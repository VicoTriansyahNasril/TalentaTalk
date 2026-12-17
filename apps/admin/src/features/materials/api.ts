import { type QueryKey, useInfiniteQuery, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { api } from '../../api/client'
import { ApiProblem, unwrap } from '../../api/problem'
import type { components } from '../../api/schema'
import { importBody, importOutcome, saveBlob } from '../../api/upload'
import { useAuth } from '../../auth/context'
import { applyOrder } from './reorder'

type S = components['schemas']
export type Scope = S['Scope']
export type PronunciationKind = S['PronunciationKind']
export type Difficulty = S['Difficulty']
export type TopicLevel = S['TopicLevel']
export type PronunciationItem = S['PronunciationItem']
export type ExamSet = S['ExamSet']
export type ExamSetDetail = S['ExamSetDetail']
export type ExamItem = S['ExamItem']
export type ConversationTopic = S['ConversationTopic']
export type InterviewQuestion = S['InterviewQuestion']

export const KIND_LABEL: Record<PronunciationKind, string> = { phoneme: 'Fonem', word: 'Kata', sentence: 'Kalimat' }
export const DIFFICULTY_LABEL: Record<Difficulty, string> = { easy: 'Mudah', medium: 'Sedang', hard: 'Sulit' }
export const LEVEL_LABEL: Record<TopicLevel, string> = {
  beginner: 'Pemula',
  intermediate: 'Menengah',
  advanced: 'Mahir',
}

/** Shown when a reorder was based on a stale list (409). */
export const STALE_ORDER_MESSAGE = 'Urutan sudah berubah, muat ulang'

const PAGE = 20

async function noContent(result: { error?: unknown; response: Response }) {
  if (result.error !== undefined || !result.response.ok) throw new ApiProblem(result.response.status, result.error as never)
}

function useInvalidate(key: QueryKey) {
  const client = useQueryClient()
  return () => client.invalidateQueries({ queryKey: key })
}

// ---------------------------------------------------------------- pronunciation items

const PRONUNCIATION = ['pronunciation-items'] as const

export interface PronunciationFilters {
  kind?: PronunciationKind
  scope?: Scope
  q?: string
}

export function usePronunciationItems(filters: PronunciationFilters) {
  return useInfiniteQuery({
    queryKey: [...PRONUNCIATION, 'list', filters],
    initialPageParam: undefined as string | undefined,
    queryFn: async ({ pageParam }) =>
      unwrap(
        await api.GET('/v1/pronunciation-items', {
          params: {
            query: {
              kind: filters.kind,
              scope: filters.scope,
              q: filters.q || undefined,
              cursor: pageParam,
              limit: PAGE,
            },
          },
        }),
      ),
    getNextPageParam: (last) => last.next_cursor ?? undefined,
  })
}

export function useSavePronunciationItem() {
  const invalidate = useInvalidate(PRONUNCIATION)
  return useMutation({
    mutationFn: async ({ id, body }: { id?: string; body: S['CreatePronunciationItem'] }) =>
      id
        ? unwrap(await api.PATCH('/v1/pronunciation-items/{id}', { params: { path: { id } }, body }))
        : unwrap(await api.POST('/v1/pronunciation-items', { body })),
    onSuccess: invalidate,
  })
}

export function useDeletePronunciationItem() {
  const invalidate = useInvalidate(PRONUNCIATION)
  return useMutation({
    mutationFn: async (id: string) =>
      noContent(await api.DELETE('/v1/pronunciation-items/{id}', { params: { path: { id } } })),
    onSuccess: invalidate,
  })
}

export function useImportPronunciation() {
  const invalidate = useInvalidate(PRONUNCIATION)
  return useMutation({
    mutationFn: async (file: File) => importOutcome(await api.POST('/v1/pronunciation-items/import', importBody(file))),
    onSuccess: (outcome) => {
      if (outcome.ok) void invalidate()
    },
  })
}

export async function downloadPronunciationTemplate() {
  const { data, response } = await api.GET('/v1/pronunciation-items/import/template', { parseAs: 'blob' })
  saveBlob(data, response, 'template-impor-pengucapan.xlsx')
}

// ---------------------------------------------------------------- exam sets

const EXAM_SETS = ['exam-sets'] as const
const examSetKey = (id: string) => [...EXAM_SETS, 'detail', id] as const

export function useExamSets(q: string) {
  return useInfiniteQuery({
    queryKey: [...EXAM_SETS, 'list', q],
    initialPageParam: undefined as string | undefined,
    queryFn: async ({ pageParam }) =>
      unwrap(
        await api.GET('/v1/exam-sets', { params: { query: { q: q || undefined, cursor: pageParam, limit: PAGE } } }),
      ),
    getNextPageParam: (last) => last.next_cursor ?? undefined,
  })
}

export function useExamSet(id: string) {
  return useQuery({
    queryKey: examSetKey(id),
    queryFn: async () => unwrap(await api.GET('/v1/exam-sets/{id}', { params: { path: { id } } })),
  })
}

export function useSaveExamSet() {
  const invalidate = useInvalidate(EXAM_SETS)
  return useMutation({
    mutationFn: async ({ id, body }: { id?: string; body: S['UpdateExamSet'] }) =>
      id
        ? unwrap(await api.PATCH('/v1/exam-sets/{id}', { params: { path: { id } }, body }))
        : unwrap(
            await api.POST('/v1/exam-sets', {
              body: { category: body.category ?? '', title: body.title ?? '', active: body.active },
            }),
          ),
    onSuccess: invalidate,
  })
}

export function useDeleteExamSet() {
  const invalidate = useInvalidate(EXAM_SETS)
  return useMutation({
    mutationFn: async (id: string) => noContent(await api.DELETE('/v1/exam-sets/{id}', { params: { path: { id } } })),
    onSuccess: invalidate,
  })
}

export function useSaveExamItem(setId: string) {
  const invalidate = useInvalidate(EXAM_SETS)
  return useMutation({
    mutationFn: async ({ id, body }: { id?: string; body: S['CreateExamItem'] }) =>
      id
        ? unwrap(
            await api.PATCH('/v1/exam-sets/{id}/items/{item_id}', {
              params: { path: { id: setId, item_id: id } },
              body,
            }),
          )
        : unwrap(await api.POST('/v1/exam-sets/{id}/items', { params: { path: { id: setId } }, body })),
    onSuccess: invalidate,
  })
}

export function useDeleteExamItem(setId: string) {
  const invalidate = useInvalidate(EXAM_SETS)
  return useMutation({
    mutationFn: async (itemId: string) =>
      noContent(
        await api.DELETE('/v1/exam-sets/{id}/items/{item_id}', { params: { path: { id: setId, item_id: itemId } } }),
      ),
    onSuccess: invalidate,
  })
}

/** Optimistic reorder; a 409 (stale list) rolls back and refetches. */
export function useReorderExamItems(setId: string) {
  const client = useQueryClient()
  const key = examSetKey(setId)
  return useMutation({
    mutationFn: async (ids: string[]) =>
      unwrap(await api.PUT('/v1/exam-sets/{id}/items/order', { params: { path: { id: setId } }, body: { ids } })),
    onMutate: async (ids) => {
      await client.cancelQueries({ queryKey: key })
      const previous = client.getQueryData<ExamSetDetail>(key)
      if (previous) client.setQueryData<ExamSetDetail>(key, { ...previous, items: applyOrder(previous.items, ids) })
      return { previous }
    },
    onError: (_err, _ids, context) => {
      if (context?.previous) client.setQueryData(key, context.previous)
    },
    onSuccess: (detail) => client.setQueryData(key, detail),
    onSettled: () => client.invalidateQueries({ queryKey: EXAM_SETS }),
  })
}

export function useImportExamItems(setId: string) {
  const invalidate = useInvalidate(EXAM_SETS)
  return useMutation({
    mutationFn: async (file: File) =>
      importOutcome(
        await api.POST('/v1/exam-sets/{id}/items/import', { params: { path: { id: setId } }, ...importBody(file) }),
      ),
    onSuccess: (outcome) => {
      if (outcome.ok) void invalidate()
    },
  })
}

export async function downloadExamItemTemplate() {
  const { data, response } = await api.GET('/v1/exam-sets/import/template', { parseAs: 'blob' })
  saveBlob(data, response, 'template-impor-soal-ujian.xlsx')
}

// ---------------------------------------------------------------- conversation topics

const TOPICS = ['conversation-topics'] as const

export function useTopics(filters: { level?: TopicLevel; q?: string }) {
  return useInfiniteQuery({
    queryKey: [...TOPICS, 'list', filters],
    initialPageParam: undefined as string | undefined,
    queryFn: async ({ pageParam }) =>
      unwrap(
        await api.GET('/v1/conversation-topics', {
          params: { query: { level: filters.level, q: filters.q || undefined, cursor: pageParam, limit: PAGE } },
        }),
      ),
    getNextPageParam: (last) => last.next_cursor ?? undefined,
  })
}

export function useSaveTopic() {
  const invalidate = useInvalidate(TOPICS)
  return useMutation({
    mutationFn: async ({ id, body }: { id?: string; body: S['CreateConversationTopic'] }) =>
      id
        ? unwrap(await api.PATCH('/v1/conversation-topics/{id}', { params: { path: { id } }, body }))
        : unwrap(await api.POST('/v1/conversation-topics', { body })),
    onSuccess: invalidate,
  })
}

export function useDeleteTopic() {
  const invalidate = useInvalidate(TOPICS)
  return useMutation({
    mutationFn: async (id: string) =>
      noContent(await api.DELETE('/v1/conversation-topics/{id}', { params: { path: { id } } })),
    onSuccess: invalidate,
  })
}

// ---------------------------------------------------------------- interview questions

const QUESTIONS = ['interview-questions'] as const
const questionsKey = (scope: Scope) => [...QUESTIONS, scope] as const

export function useInterviewQuestions(scope: Scope) {
  return useQuery({
    queryKey: questionsKey(scope),
    queryFn: async () => unwrap(await api.GET('/v1/interview-questions', { params: { query: { scope } } })),
  })
}

export function useSaveQuestion() {
  const invalidate = useInvalidate(QUESTIONS)
  return useMutation({
    mutationFn: async ({ id, body }: { id?: string; body: S['UpdateInterviewQuestion'] }) =>
      id
        ? unwrap(await api.PATCH('/v1/interview-questions/{id}', { params: { path: { id } }, body }))
        : unwrap(
            await api.POST('/v1/interview-questions', {
              body: { question: body.question ?? '', position_tag: body.position_tag, active: body.active },
            }),
          ),
    onSuccess: invalidate,
  })
}

export function useDeleteQuestion() {
  const invalidate = useInvalidate(QUESTIONS)
  return useMutation({
    mutationFn: async (id: string) =>
      noContent(await api.DELETE('/v1/interview-questions/{id}', { params: { path: { id } } })),
    onSuccess: invalidate,
  })
}

/** Optimistic reorder of the caller's own list; a 409 rolls back and refetches. */
export function useReorderQuestions(scope: Scope) {
  const client = useQueryClient()
  const key = questionsKey(scope)
  return useMutation({
    mutationFn: async (ids: string[]) => unwrap(await api.PUT('/v1/interview-questions/order', { body: { ids } })),
    onMutate: async (ids) => {
      await client.cancelQueries({ queryKey: key })
      const previous = client.getQueryData<InterviewQuestion[]>(key)
      if (previous) client.setQueryData<InterviewQuestion[]>(key, applyOrder(previous, ids))
      return { previous }
    },
    onError: (_err, _ids, context) => {
      if (context?.previous) client.setQueryData(key, context.previous)
    },
    onSuccess: (list) => client.setQueryData(key, list),
    onSettled: () => client.invalidateQueries({ queryKey: QUESTIONS }),
  })
}

export function useImportQuestions() {
  const invalidate = useInvalidate(QUESTIONS)
  return useMutation({
    mutationFn: async (file: File) =>
      importOutcome(await api.POST('/v1/interview-questions/import', importBody(file))),
    onSuccess: (outcome) => {
      if (outcome.ok) void invalidate()
    },
  })
}

export async function downloadQuestionTemplate() {
  const { data, response } = await api.GET('/v1/interview-questions/import/template', { parseAs: 'blob' })
  saveBlob(data, response, 'template-impor-pertanyaan-wawancara.xlsx')
}

/** True when `err` is the API's stale-order conflict. */
export function isStaleOrder(err: unknown) {
  return err instanceof ApiProblem && err.status === 409
}

/** Whether the signed-in admin may change a row: org admins own `organization` rows only,
 * platform admins manage global content (the only rows they see). */
export function useCanManage() {
  const { user } = useAuth()
  return (scope: Scope) => scope === 'organization' || user?.role === 'platform_admin'
}

/** Org admins can narrow lists by scope; platform admins only see global content. */
export function useIsOrgAdmin() {
  return useAuth().user?.role === 'org_admin'
}
