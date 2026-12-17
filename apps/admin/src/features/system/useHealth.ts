import { useQuery } from '@tanstack/react-query'
import { api } from '../../api/client'

export function useHealth() {
  return useQuery({
    queryKey: ['system', 'health'],
    queryFn: async () => {
      const { data, error } = await api.GET('/health')
      if (error || !data) throw new Error('API tidak merespons')
      return data
    },
    refetchInterval: 30_000,
    retry: 1,
  })
}
