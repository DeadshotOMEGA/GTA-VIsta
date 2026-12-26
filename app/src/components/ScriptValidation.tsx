import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { ArrowLeft, Braces, ChevronRight, FileCheck2, RefreshCw, Search } from 'lucide-react'
import { fileName, filterFindings, pathKey, type ScriptRow, type ScriptStatus } from '../diagnostics'
import type { Scripts } from '../hooks/diagnostics'
import { CheckBadge, CheckedAt, FindingDetail, RunProgress, SeveritySelect, type Level } from './CheckDetails'
import { Dialog } from './Dialog'

export function BatchActions({ scripts }: { scripts: Scripts }) {
  const { t } = useTranslation()
  const { rows, job, view, validate } = scripts
  if (!rows.length) return null
  return <>
    {rows.some(s => s.check) && <button type="button" className="btn-link small" onClick={() => view({})}>
      <Braces size={15} />{t('checks.batchTitle')}
    </button>}
    <button type="button" className="btn-secondary" disabled={job.disabled} onClick={() => validate({})}>
      <FileCheck2 size={16} />{t('checks.batch')}
    </button>
  </>
}

export function ValidateScript({ row, scripts, showName }: { row: ScriptRow; scripts: Scripts; showName: boolean }) {
  const { t } = useTranslation()
  const { path, check, status } = row
  const badge = <CheckBadge value={status} />
  return <div className="check-script">
    {showName && <span className="path">{fileName(path)}</span>}
    {check ? <button type="button" className="check-inspect" aria-label={t('checks.inspect', { name: fileName(path) })}
      title={t('checks.details')} onClick={() => scripts.view({ path })}>
      {badge}<ChevronRight size={14} />
    </button> : badge}
    <button type="button" className="btn-link small" disabled={scripts.job.disabled} title={fileName(path)}
      onClick={() => scripts.validate({ path })}>
      <FileCheck2 size={15} />{t('checks.validate')}
    </button>
  </div>
}

function BatchResults({ scripts }: { scripts: Scripts }) {
  const { t } = useTranslation()
  const [query, setQuery] = useState('')
  const [level, setLevel] = useState<'all' | ScriptStatus>('all')
  const counts = new Map<ScriptStatus, number>()
  const rows = scripts.rows.filter(row => {
    counts.set(row.status, 1 + (counts.get(row.status) ?? 0))
    return (level === 'all' || row.status === level) && (row.path.toLowerCase().includes(query.trim().toLowerCase()) ||
      filterFindings(row.check?.findings ?? [], query, 'all', f => f.title).length > 0)
  })
  return <>
    <p>{t('checks.scope')}</p>
    <div className="check-chips">
      <button type="button" className={'chip' + (level === 'all' ? ' on' : '')} aria-pressed={level === 'all'}
        onClick={() => setLevel('all')}>{t('checks.allScripts')} <b>{scripts.rows.length}</b></button>
      {[...counts].map(([status, count]) => <button key={status} type="button" data-check={status}
        className={'chip' + (level === status ? ' on' : '')} aria-pressed={level === status}
        onClick={() => setLevel(status)}>{t('checks.status.' + status)} <b>{count}</b></button>)}
    </div>
    <SearchScripts query={query} setQuery={setQuery} />
    {!rows.length && <p role="status">{t('frameworks.empty')}</p>}
    <ul className="check-scripts">
      {rows.map(({ path, status, check }) => <li key={path}>
        <button type="button" disabled={!check} onClick={() => scripts.view({ path, fromBatch: true })}>
          <Braces size={17} />
          <div><strong>{fileName(path)}</strong>{check && <CheckedAt time={check.checked_at} />}</div>
          <CheckBadge value={status} /><ChevronRight size={15} />
        </button>
      </li>)}
    </ul>
    <small className="muted">{t('checks.passedHint')}</small>
  </>
}

function SearchScripts({ query, setQuery }: { query: string; setQuery: (query: string) => void }) {
  const { t } = useTranslation()
  return <label className="search-wrap"><Search size={16} />
    <input value={query} onChange={e => setQuery(e.target.value)} className="search" type="search"
      aria-label={t('checks.search')} placeholder={t('checks.search')} />
  </label>
}

function ScriptDetails({ row }: { row: ScriptRow }) {
  const { t } = useTranslation()
  const [query, setQuery] = useState('')
  const [level, setLevel] = useState<Level>('all')
  const { check, status, path } = row
  const findings = filterFindings(check?.findings ?? [], query, level, f => t('checks.status.' + f.severity))
  return <>
    <div className="check-file">
      <div><strong>{fileName(path)}</strong>{check && <CheckedAt time={check.checked_at} />}</div>
      <CheckBadge value={status} />
    </div>
    {check?.stale && <p role="status">{t('checks.stale')}</p>}
    {check?.findings.length ? <>
      <div className="row"><SearchScripts query={query} setQuery={setQuery} />
        <SeveritySelect value={level} onChange={setLevel} />
      </div>
      <div className="check-findings">
        {findings.map(f => <FindingDetail key={f.id} finding={f} stale={check.stale} />)}
      </div>
      {!findings.length && <p role="status">{t('frameworks.empty')}</p>}
    </> : status === 'passed' && <p>{t('checks.nothing')}</p>}
  </>
}

export function ScriptDialog({ scripts }: { scripts: Scripts }) {
  const { t } = useTranslation()
  const { job, selection, view, close, validate, byPath, rows } = scripts
  if (job.task) return <RunProgress job={job} />
  if (!selection) return null
  const row = selection.path && byPath.get(pathKey(selection.path))
  return <Dialog open title={t(selection.path ? 'checks.script' : 'checks.batchTitle')} key={selection.path}
    onClose={close} actions={<>
      {selection.fromBatch && <button type="button" className="btn-link small check-back" onClick={() => view({})}>
        <ArrowLeft size={14} />{t('checks.allScripts')}
      </button>}
      <button className="btn-secondary" type="button" disabled={job.disabled || !rows.length || (!!selection.path && !row)}
        onClick={() => validate(selection)}><RefreshCw size={15} />{t('checks.runAgain')}</button>
      <button className="btn-primary" type="button" onClick={close}>{t('common.close')}</button>
    </>}>
    <div className="script-dialog">
      <small>{['VISE ' + (job.data?.vise || t('frameworks.unknown')), job.data?.build].filter(Boolean).join(' · ')}</small>
      {job.message && <span role="status" className="warn-text">{job.message}</span>}
      {selection.path ? (row ? <ScriptDetails row={row} /> : <p>{t('checks.stale')}</p>)
        : <BatchResults scripts={scripts} />}
    </div>
  </Dialog>
}
