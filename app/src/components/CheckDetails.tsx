import { useTranslation } from 'react-i18next'
import type { ReactNode } from 'react'
import { CheckCircle2, CircleAlert, CircleDashed, CircleOff, Clock3, Info, LoaderCircle, TriangleAlert } from 'lucide-react'
import { fileName, severities, sourceSpan, type Finding, type ScriptStatus, type Severity } from '../diagnostics'
import type { Checks } from '../hooks/diagnostics'
import { Dialog } from './Dialog'
import './Diagnostics.css'

const icons = {
  passed: CheckCircle2, ok: CheckCircle2, error: CircleAlert, warning: TriangleAlert,
  review: TriangleAlert, info: Info, unchecked: CircleDashed, stale: Clock3, unavailable: CircleOff,
}

export function CheckBadge({ value, count }: { value: Severity | ScriptStatus; count?: number }) {
  const { t } = useTranslation()
  const Icon = icons[value] ?? CircleDashed
  return <span className="check-badge" data-check={value}>
    <Icon size={14} />{t('checks.status.' + value)}{count && count > 1 ? ' × ' + count : ''}
  </span>
}

export function CheckedAt({ time }: { time: string }) {
  const { t, i18n } = useTranslation()
  const date = new Date(time)
  if (Number.isNaN(date.getTime())) return null
  return <time dateTime={time}>{t('checks.checked', { time: date.toLocaleString(i18n.language, {
    dateStyle: 'medium', timeStyle: 'short',
  }) })}</time>
}

export function RunProgress({ job }: { job: Checks }) {
  const { t } = useTranslation()
  const { task, progress, data, stopping } = job
  if (!task) return null
  const title = task.kind === 'doctor' ? t('checks.running') : task.kind === 'script'
    ? t('checks.checking', { name: fileName(task.path) }) : t('checks.checkingAll', { count: data?.eligible.length ?? 0 })
  return <Dialog open title={title} required actions={
    <button className="btn-secondary" type="button" disabled={stopping} onClick={() => void job.cancel()}>
      {t(stopping ? 'checks.cancelling' : 'checks.cancel')}
    </button>
  }>
    <div className="check-progress" role="status">
      <progress aria-label={title} value={progress?.done} max={progress?.total} />
      <div className="row"><LoaderCircle size={16} className="spin" />
        {progress ? t('checks.progress', { done: progress.done, total: progress.total }) : t('checks.offline')}
      </div>
      {job.stopError && <p className="warn-text" role="alert">{job.stopError}</p>}
    </div>
  </Dialog>
}

export function CheckNotice({ job }: { job: Checks }) {
  const { t } = useTranslation()
  if (!job.message) return null
  return <div className="check-notice" role="alert">
    <CircleAlert size={16} /><span>{job.message}</span>
    <button className="btn-link small" type="button" onClick={job.retry}>{t('checks.retry')}</button>
  </div>
}

export type Level = Severity | 'all'
export function SeveritySelect({ value, onChange }: { value: Level; onChange: (s: Level) => void }) {
  const { t } = useTranslation()
  return <select className="select" aria-label={t('checks.severity')} value={value} onChange={e => onChange(e.target.value as Level)}>
    <option value="all">{t('checks.all')}</option>
    {severities.map(s => <option key={s} value={s}>{t('checks.status.' + s)}</option>)}
  </select>
}

export function FindingDetail({ finding: f, children, stale }: { finding: Finding; children?: ReactNode; stale?: boolean }) {
  const { t, i18n } = useTranslation()
  const rule = f.id.split(':')[0]
  const variant = f.id.split(':')[1]
  const titleKey = rule === 'log.warn' ? rule + ':' + variant : f.line ? variant : rule
  const title = i18n.language === 'nl'
    ? t('checks.titles.' + titleKey?.replace(/[.:]/g, '_'), { defaultValue: f.title })
    : f.title
  const span = f.excerpt && !stale ? sourceSpan(f.excerpt, f.column) : null
  return <article className="check-finding" data-check={f.severity}>
    <div className="check-title"><CheckBadge value={f.severity} count={f.count} /><h3>{title}</h3></div>
    {f.line != null ? <div className="check-source">
      <div><code>{rule}</code><span>{t('checks.line', { line: f.line })}
        {f.column != null && ' · ' + t('checks.column', { column: f.column })}</span></div>
      {span && <pre>{span.start}<mark>{span.focus}</mark>{span.end}</pre>}
    </div> : f.path && <div className="path">{f.path}</div>}
    {f.detail && <p>{f.detail}</p>}
    {f.action && <p className="check-action">{f.action}</p>}
    {!!f.evidence.length && <details className="check-evidence">
      <summary>{t('checks.evidence')} · {f.evidence.length}</summary>
      <ul className="selectable">{f.evidence.map((line, index) => <li key={index}>{line}</li>)}</ul>
    </details>}
    {children}
  </article>
}
