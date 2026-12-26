import { useQuery } from '@tanstack/react-query'
import { invoke } from '@tauri-apps/api/core'
import { useBoot } from './data'
import type { WatchView } from '../preview22'

export function usePortWatch() {
  const enabled = !!useBoot().data?.preview_22
  return useQuery({
    queryKey: ['portwatch'], queryFn: () => invoke<WatchView>('portwatch_view', { url: null, refresh: true }),
    staleTime: 600_000, retry: false, enabled,
  }).data
}

export function useWatchImage(url?: string) {
  const image = useQuery({
    queryKey: ['watch-image', url], queryFn: () => invoke<string>('portwatch_image', { url }),
    enabled: !!url, staleTime: Infinity, retry: false, gcTime: 60_000,
  })
  return url ? image.data : undefined
}
