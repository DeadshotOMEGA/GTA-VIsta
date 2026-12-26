import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { ArrowRight, CircleAlert, FileBox, History, Link2, Network } from 'lucide-react'
import type { InstallFile, InstallRecord } from '../installation'
import { formatTime } from '../hooks/installationView'

export function Warnings({ warnings }: { warnings?: string[] }) {
  if (!warnings?.length) return null
  return <div className="install-warnings" role="status">
    <CircleAlert size={16} /><div>{warnings.map((line, i) => <div key={i}>{line}</div>)}</div>
  </div>
}

export function Confidence({ record }: { record: InstallRecord }) {
  const { t } = useTranslation()
  return <span className="install-confidence" data-confidence={record.confidence}>
    {t('installation.confidence.' + record.confidence, { defaultValue: t('installation.confidence.unconfirmed') })}
  </span>
}

export function RecordInfo({ record, brief = false }: { record: InstallRecord; brief?: boolean }) {
  const { t, i18n } = useTranslation()
  const format = (date: string) => formatTime(date, i18n.language, t('installation.localDate'))
  const time = record.installed_at
  return <>
    <dl className="install-info">
      {!brief && <><dt>{t('installation.version')}</dt><dd>{record.version || t('manage.unknown')}</dd></>}
      {record.previous_version && <><dt>{t('installation.previous')}</dt><dd>{record.previous_version}</dd></>}
      {record.started_at && <><dt>{t('installation.started')}</dt><dd>{format(record.started_at)}</dd></>}
      {time && <><dt>{t(record.started_at ? 'installation.finished' : 'installation.installed')}</dt><dd>{format(time)}</dd></>}
      {!time && !record.started_at && <><dt>{t('installation.installed')}</dt><dd>{t('installation.unknownDate')}</dd></>}
      {!brief && record.recorded_at && <><dt>{t('installation.recorded')}</dt><dd>{format(record.recorded_at)}</dd></>}
      {!brief && <><dt>{t('installation.method')}</dt><dd>{t('installation.methods.' + record.method, { defaultValue: record.method })}
        {record.installer && <span className="path">{record.installer}</span>}</dd></>}
      <dt>{t('installation.source')}</dt><dd>{record.source==='Verified reinstall'
        ? (i18n.language==='nl'?'Door jou gemelde herinstallatie · Bestanden geverifieerd · Geen wijzigingen gevonden':'Reinstall reported by you · Files verified · No changes detected')
        : record.source}</dd>
      {!brief && record.project && <><dt>{t('installation.linkedProject')}</dt>
        <dd>{record.project.replace(/^https:\/\//, '')}</dd></>}
    </dl>
    <Warnings warnings={record.warnings} />
  </>
}

interface Selection {
  paths: Set<string>
  change: (files: InstallFile[], checked: boolean) => void
}

function FileRow({ item, selection }: { item: InstallFile; selection?: Selection }) {
  const { t } = useTranslation()
  const hash = item.sha256 ?? item.previous_sha256
  return <li className="install-file" data-shared={item.shared} data-linkable={!!item.linkable}>
    <label>
      {selection ? <input type="checkbox" checked={selection.paths.has(item.path)}
        onChange={event => selection.change([item], event.target.checked)} /> : <FileBox size={14} />}
      <span className="path" title={hash || undefined}>
        {item.from && <><span>{item.from}</span><ArrowRight size={12} aria-hidden /></>}{item.path}
      </span>
      {item.shared && <small><Network size={12} />{t('installation.shared')}</small>}
      {selection && item.linkable && !item.shared && selection.paths.has(item.path) &&
        <small className="install-linkable"><Link2 size={12} />{t('installation.canLink')}</small>}
    </label>
  </li>
}

function ChangeList({ files, selection, kind }: { files: InstallFile[]; selection?: Selection; kind: string }) {
  const { t } = useTranslation()
  const [limit, setLimit] = useState(40)
  const all = selection && files.every(f => selection.paths.has(f.path))
  return <details className="install-change-list" data-change={kind} open={files.length <= 12}>
    <summary>{t('installation.change.' + kind, { defaultValue: kind })}<b>{files.length}</b></summary>
    {selection && files.length > 1 && <button type="button" className="btn-link small"
      onClick={() => selection.change(files, !all)}>{t(all ? 'installation.clear' : 'installation.select')}</button>}
    <ul>{files.slice(0, limit).map(file => <FileRow key={file.path} item={file} selection={selection} />)}</ul>
    {files.length > limit && <button className="btn-link small" type="button"
      onClick={() => setLimit(limit + 60)}>{t('installation.showMore')}</button>}
  </details>
}

export function FileGroups({ record, selection }: { record: InstallRecord; selection?: Selection }) {
  const { t } = useTranslation()
  const [filter, setFilter] = useState('')
  const term = filter.trim().toLowerCase()
  const groups = new Map<string, InstallFile[]>()
  for (const item of record.files) {
    if (term && !item.path.toLowerCase().includes(term) && !item.from?.toLowerCase().includes(term)) continue
    const group = groups.get(item.change)
    if (group) group.push(item)
    else groups.set(item.change, [item])
  }
  if (!record.files.length) return <p role="status">{t('installation.empty')}</p>
  return <div className="install-groups">
    <div className="install-selection">
      {selection ? <strong>{t('installation.selected', { count: selection.paths.size })}</strong>
        : <strong>{t('installation.files')} · {record.files.length}</strong>}
      {record.files.length > 12 && <input type="search" className="search" aria-label={t('installation.search')}
        placeholder={t('installation.search')} value={filter} onChange={e => setFilter(e.target.value)} />}
    </div>
    {!groups.size && <p role="status">{t('installation.noMatches')}</p>}
    {[...groups].map(([kind, files]) => <ChangeList key={kind} files={files} kind={kind} selection={selection} />)}
  </div>
}

export function HistoryEntry({ entry, pending, review, disabled }: {
  entry: InstallRecord; pending: boolean; review: (id: string) => void; disabled: boolean
}) {
  const { t, i18n } = useTranslation()
  const date = pending ? entry.installed_at : entry.recorded_at
  return <details className="install-entry">
    <summary>
      <span><strong>{entry.name}</strong>{entry.version && <b>{entry.version}</b>}</span>
      {(pending || entry.current === 'current') && <Confidence record={entry} />}
      {date && <small><History size={12} />{formatTime(date, i18n.language, t('installation.localDate'))}</small>}
      {!pending && entry.current && <small data-current={entry.current}>
        {t('installation.current.' + entry.current, { defaultValue: entry.current })}
      </small>}
    </summary>
    <div className="install-entry-content">
      {!pending && entry.current !== 'current' && <span><Confidence record={entry} /></span>}
      <RecordInfo record={entry} />
      {(pending || entry.current === 'current') && <button type="button" className="btn-secondary small install-import" disabled={disabled}
        onClick={() => review(entry.id)}>{t(pending ? 'installation.review' : 'installation.correct')}</button>}
      <FileGroups record={entry} />
    </div>
  </details>
}
