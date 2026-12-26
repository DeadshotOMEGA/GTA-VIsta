import { useEffect, useReducer } from 'react'
import { unixNow } from '../network'

/** A provider cooldown may expire even with no queued work or new network observations. */
export function useDeadline(times: (number | null | undefined)[]) {
  const [, wake] = useReducer(n => n + 1, 0)
  const now = unixNow()
  const next = times.reduce<number>((n, time) => time && time > now ? Math.min(n, time) : n, Infinity)
  useEffect(() => {
    if (!Number.isFinite(next)) return
    const timer = window.setTimeout(wake, Math.min(2_147_483_647, next * 1000 - Date.now() + 50))
    return () => window.clearTimeout(timer)
  }, [next])
  return now
}
