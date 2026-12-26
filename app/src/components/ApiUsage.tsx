import { useEffect, useReducer } from 'react'
import { useTranslation } from 'react-i18next'
import { Activity, Clock3 } from 'lucide-react'
import { sourceDisplay, toUiError } from '../api'
import { useNetworkState } from '../hooks/data'
import { countdown, hasCurrentQuota, localTime, quotaStatus, serviceName, unixNow, type ApiUsage as UsageRow, type PendingRefresh } from '../network'
import { ErrorBox } from './ErrorBox'
import { GithubConnection } from './GithubConnection'
import './ApiUsage.css'

const tone = {
  limited: 'unverified', unavailable: 'unverified', low: 'untested',
  healthy: 'works', available: 'accent', unknown: '',
}

/** Repaint local countdowns without asking the service for its quota. */
function useClock(until: number) {
  const [, tick] = useReducer(n => n + 1, 0)
  useEffect(() => {
    if (!until || until <= unixNow()) return
    const id = window.setInterval(() => {
      tick()
      if (unixNow() >= until) window.clearInterval(id)
    }, 1000)
    return () => window.clearInterval(id)
  }, [until])
  return unixNow()
}

export function ApiUsage() {
  const { t, i18n } = useTranslation()
  const state = useNetworkState()
  const rows = state.data?.usage ?? []
  const pending = state.data?.pending ?? []
  const now = useClock(Math.max(0, ...rows.map(r => Math.max(r.reset_at ?? 0, r.retry_at ?? 0)), ...pending.map(r => r.retry_at)))
  return (
    <section className="panel api-usage" id="api-usage" aria-labelledby="api-usage-title" tabIndex={-1}>
      <div className="row">
        <h2 id="api-usage-title"><Activity size={19} />{t('usage.title')}</h2>
        <span className="badge plain">{t(rows.some(r => r.authenticated) ? 'usage.signedIn' : 'usage.anonymous')}</span>
      </div>
      <p className="muted small">{t('usage.description')}</p>
      {state.isError && <ErrorBox error={toUiError(state.error)} compact />}
      {!rows.length && !state.isError && <p>{t(state.isPending ? 'common.loading' : 'usage.noData')}</p>}
      <GithubConnection />
      <ul className="api-list">
        {rows.map(row => <Provider key={row.host + '/' + row.resource} row={row} now={now}
          pending={pending.filter(p => p.host === row.host && p.resource === row.resource)} />)}
      </ul>
      {pending.length > 0 && (
        <details className="api-queue small">
          <summary>{t('usage.queue', { count: pending.length })}</summary>
          <ul>
            {pending.map((p, i) => (
              <li key={i}>
                <span>{serviceName(t, p.host, p.resource)} · {sourceDisplay(p.label)}</span>
                <span>{p.retry_at > now ? t('usage.retryAt', { time: localTime(p.retry_at, i18n.language) }) : t('usage.due')}</span>
              </li>
            ))}
          </ul>
        </details>
      )}
    </section>
  )
}

function Provider({ row, pending, now }: { row: UsageRow; pending: PendingRefresh[]; now: number }) {
  const { t, i18n } = useTranslation()
  const status = quotaStatus(row, now)
  const time = (n: number | null) => n ? localTime(n, i18n.language) : '—'
  const fresh = hasCurrentQuota(row, now)
  const retry = row.retry_at && row.retry_at > now ? row.retry_at : null
  const reset = row.reset_at && fresh ? row.reset_at : null
  const deadline = retry ?? reset
  return (
    <li className={'api-row ' + status}>
      <div>
        <h3>{serviceName(t, row.host, row.resource)}</h3>
        <span className={'badge ' + tone[status]}>{t('usage.' + status)}</span>
      </div>
      <div className="api-quota">
        {fresh && row.remaining != null && row.limit ? (
          <>
            <strong>{t('usage.remaining', { remaining: row.remaining, limit: row.limit })}</strong>
            <div className="api-meter" aria-hidden="true">
              <div style={{ width: Math.min(100, 100 * row.remaining / row.limit) + '%' }} />
            </div>
          </>
        ) : !row.observed_at || !fresh ? <span>{t('usage.noData')}</span>
          : row.remaining != null ? <strong>{t('usage.balance', { remaining: row.remaining })}</strong>
          : row.limit != null ? <strong>{t('usage.limit', { limit: row.limit })}</strong>
          : <span>{t('usage.noQuota')}</span>}
        {fresh && row.used != null && <span>{t('usage.used', { used: row.used })}</span>}
        {pending.length > 0 && <span className="warn-text">{t('usage.queued', { count: pending.length })}</span>}
      </div>
      <div className="api-times">
        {deadline && (
          <strong><Clock3 size={13} />
            {t(retry ? 'usage.retryAt' : 'usage.resetAt', { time: time(deadline) })}
            <span role="timer">{countdown(deadline - now)}</span>
          </strong>
        )}
        {retry && reset && retry !== reset && <span>{t('usage.resetAt', { time: time(reset) })}</span>}
        <span>{t('usage.success', { time: time(row.last_success) })}</span>
        <span>{t('usage.observed', { time: time(row.observed_at) })}</span>
      </div>
    </li>
  )
}
