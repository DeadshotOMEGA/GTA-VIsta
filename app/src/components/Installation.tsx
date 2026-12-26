import { useEffect, useRef, useState, type ReactNode } from 'react'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { listen } from '@tauri-apps/api/event'
import { useTranslation } from 'react-i18next'
import { CheckCircle2, CircleAlert, FolderOpen, History, ScanLine, X } from 'lucide-react'
import { api, sourceDisplay, toUiError } from '../api'
import { tracking, type InstallDraft, type ReleaseRetention, type TrackingState } from '../installation'
import { Context, useInstallation, type InstallationContext, type Panel } from '../hooks/useInstallation'
import { recordsFor, type TrackTarget, type RecordFilter } from '../hooks/installationView'
import { useGameScan, useInstalled, useRefresh, useRepositories, useRules } from '../hooks/data'
import { Dialog } from './Dialog'
import { Confidence, HistoryEntry, RecordInfo, Warnings } from './InstallationFiles'
import { ReviewInstallation, StartTracking, type PreparingStep } from './InstallationEditor'
import { TrackingReady } from './TrackingReady'
import './Installation.css'

function message(e: unknown) {
  return sourceDisplay(toUiError(e).detail)
}

export function InstallationProvider({ installId, children }: { installId?: string | null; children: ReactNode }) {
  const { t } = useTranslation()
  const client = useQueryClient()
  const refreshMods = useRefresh()
  const [panel, setPanel] = useState<Panel>(null)
  const [busy, setBusy] = useState(false)
  const [preparing, setPreparing] = useState<PreparingStep>('validating')
  const [error, setError] = useState('')
  const [saved, setSaved] = useState('')
  const [retention, setRetention] = useState<ReleaseRetention | null>(null)
  const [expected, setExpected] = useState<string | null>(null)
  const active = useRef(installId)
  useEffect(() => { active.current = installId }, [installId])
  // Reset before rendering the next game's shell, without remounting navigation.
  const [sessionGame, setSessionGame] = useState(installId)
  if (sessionGame !== installId) {
    setSessionGame(installId)
    setPanel(null)
    setError('')
    setSaved('')
    setRetention(null)
    setExpected(null)
    setBusy(false)
  }
  const options = { enabled: !!installId, staleTime: Infinity, gcTime: 0, retry: false }
  const stateKey = ['installation-state', installId]
  const status = useQuery({ ...options, queryKey: stateKey, queryFn: () => tracking.state(installId!) })
  const scan = useGameScan()
  const game = useInstalled().data
  const rules = useRules().data
  const inventory = scan.data?.inventory
  const fallback = useQuery({ ...options, enabled: !!installId && scan.isSuccess && !inventory,
    queryKey: ['installation-report', installId], queryFn: () => tracking.report(installId!) })
  const report = scan.isSuccess && !inventory ? fallback : {
    ...scan, data: inventory?.installation ?? undefined,
    isError: scan.isError || inventory?.installation === null,
    status: inventory?.installation === null ? 'error' as const : scan.status,
    error: scan.error ?? { kind: 'other', detail: inventory?.warnings.join(' · ') },
  }
  const state = status.data
  const record = state?.record
  const locked = busy || state?.phase === 'watching' || state?.phase === 'review'
  const dismiss = () => { setError(''); setSaved(''); setRetention(null) }
  const show = (next: Panel) => { dismiss(); setPanel(next) }
  const close = () => show(null)
  async function rescan() {
    if (installId) await report.refetch({ cancelRefetch: false })
  }
  async function refresh() {
    if (installId) await Promise.all([status.refetch(), rescan()])
  }

  useEffect(() => {
    if (!installId || state?.phase !== 'watching') return
    const unlisten = listen<{ install_id: string; events: number }>('installation-progress', ({ payload }) => {
      if (payload.install_id !== installId) return
      client.setQueryData<TrackingState>(['installation-state', installId], old =>
        old?.phase === 'watching' ? { ...old, events: Math.max(old.events, payload.events) } : old)
    })
    return () => { void unlisten.then(stop => stop()) }
  }, [installId, state?.phase, client])

  useEffect(() => {
    if (!installId) return
    const unlisten = listen<{ install_id: string; step: PreparingStep }>('installation-preparing', ({ payload }) => {
      if (payload.install_id === installId) setPreparing(payload.step)
    })
    return () => { void unlisten.then(stop => stop()) }
  }, [installId])

  async function transition<T extends TrackingState>(action: (game: string) => Promise<T>, after?: (next: T) => Panel) {
    if (!installId || busy) return
    setBusy(true)
    dismiss()
    try {
      await client.cancelQueries({ queryKey: stateKey })
      if (active.current !== installId) return
      const next = await action(installId)
      if (active.current !== installId) return
      setExpected(state?.phase === 'watching' && next.phase === 'review' ? state.record?.version ?? null : null)
      client.setQueryData(stateKey, next)
      setPanel(next.phase === 'review' ? { kind: 'review' } : after?.(next) ?? null)
      if (state?.phase === 'watching') {
        refreshMods()
        void rescan()
      }
    } catch (e) {
      if (active.current === installId) setError(message(e))
    } finally {
      if (active.current === installId) setBusy(false)
    }
  }

  function save(draft: InstallDraft, paths: string[], link: boolean, reviewed?: string) {
    if (!record) return
    void transition(async game => {
      const result = await tracking.save(game, record.id, draft, paths, link, reviewed)
      if (active.current === game) {
        setSaved(result.record.name)
        setRetention(result.retention)
        refreshMods()
        void rescan()
      }
      return { phase: 'idle', record: null, events: 0 }
    })
  }

  const value: InstallationContext = {
    locked, enabled: !!installId, records: report.isError ? undefined : report.data, reportStatus: report.status, state,
    rescan, refresh, show, busy, error: panel ? '' : error, saved, retention, dismiss,
    finish: () => void transition(tracking.finish),
    review: id => void transition(game => tracking.review(game, id)),
    openStage: id => {
      setError('')
      void api.openPackage(id, 'staging').catch(e => {
        if (active.current === installId) setError(message(e))
      })
    },
  }
  return <Context.Provider value={value}>
    {children}
    {panel?.kind === 'start' && <StartTracking target={panel.target} close={close} busy={busy} step={preparing} error={error}
      begin={draft => {
        setPreparing('validating')
        void transition(game => tracking.start(game, draft), start => start.phase === 'watching' ? { kind: 'ready', start } : null)
      }} />}
    {panel?.kind === 'ready' && installId && state?.phase === 'watching' && <TrackingReady
      start={panel.start} installId={installId} inventory={scan.isError ? undefined : inventory}
      rules={rules} runner={game?.build_id} close={close} />}
    {state?.phase === 'review' && record && <ReviewInstallation key={record.id} open={panel?.kind === 'review'}
      record={record} state={state} expected={expected} close={close} busy={busy} error={error} save={save}
      discard={() => show({ kind: 'discard', resume: true })} />}
    {panel?.kind === 'discard' && <Dialog open title={t('installation.discardTitle')} required={busy}
      onClose={() => show(panel.resume ? { kind: 'review' } : null)}
      actions={<>
        <button className="btn-secondary" disabled={busy} onClick={() => show(panel.resume ? { kind: 'review' } : null)}>
          {t('installation.keep')}
        </button>
        <button className="btn-primary danger install-discard-confirm" disabled={busy}
          onClick={() => void transition(tracking.cancel)}>{t('installation.discard')}</button>
      </>}>
      <p>{t('installation.discardText')}</p>
      {error && <p role="alert">{error}</p>}
    </Dialog>}
    {panel?.kind === 'history' && <HistoryPanel filter={panel.filter} close={close} error={error}
      loading={report.isFetching} failed={report.isError ? message(report.error) : ''} />}
  </Context.Provider>
}

export function TrackButton({ compact, onOpen, label, disabled, ...target }: TrackTarget & { label?: string; disabled?: boolean; compact?: boolean; onOpen?: () => void }) {
  const { t } = useTranslation()
  const { enabled, locked, show } = useInstallation()
  if (!enabled) return null
  const manual = !target.pkg && !target.name && !target.project
  return <button type="button" className={ (compact ? 'btn-link small ' : 'btn-secondary ') + (manual ? 'track-manual' : 'track-start') }
    disabled={locked || disabled} onClick={() => { onOpen?.(); show({ kind: 'start', target }) }}>
    <ScanLine size={16} />{label ?? t(manual ? 'installation.manual' : 'installation.track')}
  </button>
}

function formatRetentionBytes(bytes: number) {
  const [unit, divisor] = bytes >= 1_000_000
    ? ['megabyte', 1_000_000]
    : bytes >= 1_000 ? ['kilobyte', 1_000] : ['byte', 1]
  return new Intl.NumberFormat('en', { maximumFractionDigits: 1, style: 'unit', unit }).format(bytes / divisor)
}

export function InstallationBanner() {
  const { t } = useTranslation()
  const { state, show, busy, finish, openStage, saved, retention, error, dismiss } = useInstallation()
  const watching = state?.phase === 'watching'
  const record = state?.record
  return <>
    {(saved || error) && <div className="install-notice" role={error ? 'alert' : 'status'}>
      {error ? <CircleAlert size={16} /> : <CheckCircle2 size={16} />}
      <div>
        <span>{error || t('installation.saved') + ' · ' + saved}</span>
        {!!retention?.reclaimed_bytes && <p className="small">{t('installation.retentionRemoved', {
          size: formatRetentionBytes(retention.reclaimed_bytes),
        })}</p>}
        {!!retention?.removed_versions.length && <p className="small">
          {t('installation.retentionVersions', { versions: retention.removed_versions.join(', ') })}
        </p>}
        {!!retention?.warnings.length && <details className="small">
          <summary>{t('installation.retentionWarnings')}</summary>
          <ul>{retention.warnings.map((warning, index) => <li key={index}>{warning}</li>)}</ul>
        </details>}
      </div>
      <button className="btn-ghost" aria-label={t('common.close')} onClick={dismiss}><X size={16} /></button>
    </div>}
    {record && (watching || state.phase === 'review') && <aside className="install-watch">
      <div>
        <strong><ScanLine size={17} />{watching ? t('installation.tracking', { name: record.name }) : record.name}</strong>
        {record.version && <span>{record.version}</span>}
        {watching && <small>{t('installation.events', { count: state.events })}</small>}
        {watching && <p>{t('installation.wait')}</p>}
        {watching && !!record.warnings.length && <details className="install-watch-warnings">
          <summary>{t('installation.warnings')} · {record.warnings.length}</summary>
          <Warnings warnings={record.warnings} />
        </details>}
      </div>
      <div className="row">
        {watching && record.package_id && <button className="btn-link" disabled={busy} onClick={() => openStage(record.package_id!)}>
          <FolderOpen size={15} />{t('download.openStaging')}
        </button>}
        <button type="button" className="btn-ghost install-discard" disabled={busy}
          onClick={() => show({ kind: 'discard', resume: false })}>{t(watching ? 'common.cancel' : 'installation.discard')}</button>
        {watching ? <button className="btn-primary install-finish" onClick={finish} disabled={busy}>
          {t(busy ? 'installation.finishing' : 'installation.finish')}
        </button> : <button className="btn-primary install-resume" disabled={busy} onClick={() => show({ kind: 'review' })}>
          {t('installation.resume')}
        </button>}
      </div>
    </aside>}
  </>
}

export function InstallationHistory({ compact, ...filter }: RecordFilter & { compact?: boolean }) {
  const { t } = useTranslation()
  const { enabled, show, busy } = useInstallation()
  if (!enabled) return null
  return <button type="button" className={(compact ? 'btn-link small' : 'btn-secondary') + ' install-history'}
    disabled={busy} onClick={() => show({ kind: 'history', filter })}>
    <History size={15} />{t('installation.history')}
  </button>
}

function useMatches(filter: RecordFilter) {
  const { records } = useInstallation()
  const aliases = useRepositories().data
  return {
    detected: recordsFor(records?.findings ?? [], filter, aliases),
    saved: recordsFor(records?.history ?? [], filter, aliases),
  }
}

export function InstallationDetails(filter: RecordFilter) {
  const { t } = useTranslation()
  const { locked, review } = useInstallation()
  const { detected, saved } = useMatches(filter)
  const entry = detected[0] ?? saved[0]
  if (!entry || !(filter.path || filter.project)) return null
  return <details className="install-details">
    <summary>{t('installation.details')} {detected.length > 0 && <Confidence record={entry} />}</summary>
    <strong>{entry.name}</strong>
    {!detected.length && <small>{t('installation.history')} · {t('installation.current.' + (entry.current ?? 'unknown'))}</small>}
    <RecordInfo record={entry} />
    <div className="row">
      {detected.length > 0 && <button type="button" className="btn-link small install-import" disabled={locked}
        onClick={() => review(entry.id)}>{t('installation.review')}</button>}
      <InstallationHistory compact {...filter} />
    </div>
  </details>
}

function HistoryPanel({ filter, close, loading, failed, error }: {
  filter: RecordFilter; close: () => void; loading: boolean; failed: string; error: string
}) {
  const { t } = useTranslation()
  const { records, locked, review, busy, rescan } = useInstallation()
  const { detected, saved } = useMatches(filter)
  const [pending, setPending] = useState(false)
  const entries = pending ? detected : saved
  return <Dialog open title={t('installation.history')} required={busy} onClose={close} actions={
    <button className="btn-secondary" disabled={busy} onClick={close}>{t('common.close')}</button>
  }>
    <div className="install-history-panel">
      {filter.name && <strong>{filter.name}</strong>}
      <div className="install-tabs">
        <button aria-pressed={!pending} onClick={() => setPending(false)}>{t('installation.history')} · {saved.length}</button>
        <button aria-pressed={pending} className="install-findings" onClick={() => setPending(true)}>
          {t('installation.found')} · {detected.length}
        </button>
      </div>
      {failed && <div role="alert">{t('installation.readError')} · {failed}{' '}
        <button className="btn-link" onClick={() => void rescan()} disabled={loading}>{t('installation.retry')}</button>
      </div>}
      {error && <div role="alert">{error}</div>}
      <Warnings warnings={records?.warnings} />
      {loading && <span role="status">{t('common.loading')}</span>}
      {!loading && !failed && !entries.length && <p>{t(pending ? 'installation.noFindings' : 'installation.noHistory')}</p>}
      {entries.map(entry => <HistoryEntry entry={entry} key={entry.id} pending={pending} review={review} disabled={locked} />)}
    </div>
  </Dialog>
}
