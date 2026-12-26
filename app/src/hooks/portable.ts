import { invoke } from '@tauri-apps/api/core'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useEffect, useRef } from 'react'
import { keys, useBoot } from './data'
import type { AppRecord } from '../portable'
export const appKey = ['portable-apps'] as const
export function useApps(monitor = false) {
  const enabled = !!useBoot().data?.preview_23
  const client = useQueryClient()
  const data = useQuery({
    queryKey: appKey,
    enabled,
    queryFn: () => invoke<AppRecord[]>('portable_list'),
    retry: false,
    staleTime: 15000,
    refetchOnWindowFocus: monitor ? 'always' : false,
    refetchInterval: monitor ? (q) => (q.state.data?.some((a) => a.status === 'running') ? 8000 : false) : false,
  })
  const last = useRef<string | undefined>(undefined)
  useEffect(() => {
    if (!monitor || !data.data) return
    const stamp = JSON.stringify(data.data.map((a) => [a.revision, a.token, a.status]))
    if (last.current && (stamp !== last.current || data.data.some((a) => a.status === 'running')))
      void client.invalidateQueries({ queryKey: keys.frameworks })
    last.current = stamp
  }, [data.data, data.dataUpdatedAt, monitor, client])
  return { ...data, enabled }
}
