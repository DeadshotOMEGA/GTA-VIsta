import type { TFunction } from 'i18next'

// All timestamps cross the desktop boundary in Unix seconds.
export interface NetworkError {
  kind: string
  host: string
  resource: string
  status: number | null
  retry_at: number | null
  detail: string
}

export interface ApiUsage {
  host: string
  resource: string
  limit: number | null
  remaining: number | null
  used: number | null
  reset_at: number | null
  retry_at: number | null
  last_success: number | null
  observed_at: number | null
  last_error: string | null
  authenticated: boolean
}

export interface PendingRefresh {
  label: string
  host: string
  resource: string
  retry_at: number
  source_id?: string
}

export interface SourceReview {
  problem:string | null; failures:number; missing:number; occurrence:number
  last_release?:string | null; dismissed?:string | null; reviewed?:string | null
}
export interface SourceStatus {
  review?:SourceReview
  source_id: string
  checked_at: number | null
  next_due_at: number | null
  stale: boolean
}

export function showApiUsage() {
  window.dispatchEvent(new Event('show-api-usage'))
}

export const unixNow = () => Math.floor(Date.now() / 1000)

export function countdown(seconds: number) {
  const total = Math.max(0, Math.ceil(seconds))
  const hours = Math.floor(total / 3600)
  const pad = (n: number) => String(n).padStart(2, '0')
  return (hours ? hours + ':' : '') + pad(Math.floor(total / 60) % 60) + ':' + pad(total % 60)
}

export function localTime(seconds: number, lang?: string) {
  const date = new Date(seconds * 1000)
  const today = new Date().toDateString() === date.toDateString()
  return date.toLocaleString(lang, { dateStyle: today ? undefined : 'short', timeStyle: 'medium' })
}

/** Match the native ledger while Settings is open and no new response has arrived. */
export function hasCurrentQuota(row: ApiUsage, now: number) {
  if (row.reset_at && row.reset_at <= now) return false
  return !(row.remaining === 0 && row.retry_at && row.retry_at <= now)
}

/** Never infer a balance from the number of requests the app made. Other clients may share the IP. */
export function quotaStatus(row: ApiUsage, now = unixNow()) {
  if (row.retry_at && row.retry_at > now) return 'limited'
  if (row.last_error && !['rate_limited', 'forbidden', 'not_found', 'invalid_response'].includes(row.last_error)) {
    return 'unavailable'
  }
  if (!hasCurrentQuota(row, now)) return 'unknown'
  if (row.remaining === 0) return 'limited'
  if (row.limit && row.remaining != null) {
    return row.remaining * 4 <= row.limit ? 'low' : 'healthy'
  }
  if (row.last_error === 'rate_limited') return 'unknown'
  return row.last_success || row.last_error ? 'available' : 'unknown'
}

export function serviceName(t: TFunction, host: string, resource: string) {
  if (host === 'api.github.com') return t(resource === 'search' ? 'usage.githubSearch' : 'usage.githubCore')
  if (host === 'git.gtahub.st') return 'GTA Hub'
  return host && /^[a-z0-9.-]+$/i.test(host) ? host : t('usage.remote')
}

/** Translate only known error kinds. Never interpolate URLs, server bodies or raw error details. */
export function networkMessage(t: TFunction, error: unknown, lang?: string): string | undefined {
  if (!error || typeof error !== 'object') return
  const outer = error as Partial<NetworkError> & { network?: NetworkError | null }
  const info = outer.network ?? outer
  const kind = info.kind
  if (!kind || !['rate_limited', 'forbidden', 'not_found', 'server', 'timeout', 'network', 'invalid_response'].includes(kind)) return
  // Untyped local lookups also use not_found.
  if (!info.host && kind === 'not_found') return
  const parts = []
  if (info.host) parts.push(serviceName(t, info.host, info.resource ?? ''))
  if (info.status) parts.push('HTTP ' + info.status)
  parts.push(t('usage.' + kind))
  if (info.retry_at) {
    parts.push(info.retry_at > unixNow()
      ? t('usage.resume', { time: localTime(info.retry_at, lang) })
      : t('usage.canRetry'))
  }
  return parts.join(' · ')
}
