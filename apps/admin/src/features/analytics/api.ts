import { useQuery } from '@tanstack/react-query'
import { api } from '../../api/client'
import { unwrap } from '../../api/problem'
import type { components } from '../../api/schema'

export type AnalyticsOverview = components['schemas']['AnalyticsOverview']
export type DailyActivity = components['schemas']['DailyActivity']
export type HistoryKind = components['schemas']['HistoryKind']

export function useOverview(enabled: boolean) {
  return useQuery({
    queryKey: ['analytics', 'overview'],
    queryFn: async () => unwrap(await api.GET('/v1/analytics/overview')),
    enabled,
  })
}

export const KIND_LABEL: Record<HistoryKind, string> = {
  practice: 'Latihan',
  exam: 'Ujian',
  placement: 'Pre-test',
  conversation: 'Percakapan',
  interview: 'Wawancara',
}

export const dateTime = new Intl.DateTimeFormat('id-ID', { dateStyle: 'medium', timeStyle: 'short' })
export const dayLabel = new Intl.DateTimeFormat('id-ID', { day: 'numeric', month: 'short', timeZone: 'UTC' })

export const formatScore = (score: number | null | undefined) => (score == null ? '–' : score.toFixed(1))
