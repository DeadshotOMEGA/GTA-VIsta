import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { Search } from 'lucide-react'
import { api, toUiError } from '../api'
import type { Component, LogLine } from '../frameworks'
import { LaunchReport } from './LaunchReport'
import type { LaunchReport as Report } from '../portable'
import { Dialog } from './Dialog'
import { Loading } from './Visuals'
import { ErrorBox } from './ErrorBox'

/** Ask for records only while the dialog is open. Filtering never reads paths from user input. */
export function FrameworkLogs({ installId, components, launch, onClose }: { installId: string; launch?: Report; components: Component[]; onClose: () => void }) {
  const { t } = useTranslation()
  const [search, setSearch] = useState('')
  const [source, setSource] = useState('')
  const [warnings, setWarnings] = useState(false)
  const logs = useQuery({
    queryKey: ['framework-logs', installId],
    queryFn: () => api.frameworkLogs(installId),
    retry: false,
    gcTime: 0,
    refetchOnWindowFocus: false,
  })
  // These two summaries are parsed by the active game's scanner. Raw launcher logs contain private paths.
  const rows: LogLine[] = [...(logs.data ?? [])]
  for (const component of components) {
    if (component.id !== 'shvi' && component.id !== 'native') continue
    const source = component.id === 'shvi' ? 'shvi/shvi.log' : 'game.log'
    for (const text of component.evidence) {
      if (text.includes(source + ' (')) rows.push({ source, level: 'info', text })
    }
  }
  const term = search.trim().toLowerCase()
  const matches = rows.filter(line => (!source || source === line.source) &&
    (!warnings || line.level === 'warning' || line.level === 'error') && line.text.toLowerCase().includes(term))

  return (
    <Dialog open title={t('frameworks.logs')} onClose={onClose}
      actions={<button className="btn-secondary" type="button" onClick={onClose}>{t('common.close')}</button>}>
      {launch?.state && <details>
        <summary>{t('frameworks.lastLaunch')}</summary>
        <LaunchReport report={launch} />
      </details>}
      <div className="fw-logs">
        {logs.isPending ? <Loading label={t('common.loading')} /> : logs.isError ? (
          <ErrorBox compact error={toUiError(logs.error)} action={() => void logs.refetch()} />
        ) : !rows.length ? <p>{t('frameworks.noLogs')}</p> : (
          <>
            <p className="small">{t('frameworks.logHelp')}</p>
            <div className="row">
              <label className="search-wrap">
                <Search size={16} />
                <input className="search" type="search" value={search} placeholder={t('frameworks.logSearch')}
                  aria-label={t('frameworks.logSearch')} onChange={e => setSearch(e.target.value)} />
              </label>
              <select className="select" value={source} onChange={e => setSource(e.target.value)} aria-label={t('frameworks.logFile')}>
                <option value="">{t('frameworks.allLogs')}</option>
                {[...new Set(rows.map(r => r.source))].map(file => <option key={file} value={file}>{file}</option>)}
              </select>
              <button className={'chip' + (warnings ? ' on' : '')} type="button" aria-pressed={warnings}
                onClick={() => setWarnings(!warnings)}>{t('frameworks.warningsOnly')}</button>
            </div>
            <span role="status" className="small muted">{t('frameworks.lines', { count: matches.length })}</span>
            <div className="fw-log-output selectable" tabIndex={0} role="region" aria-label={t('frameworks.logs')}>
              {!matches.length && <p>{t('frameworks.empty')}</p>}
              {matches.map(({ source, text, level }, i) => {
                const index = text.toLowerCase().indexOf(term)
                const end = index + term.length
                return (
                  <div key={i} data-level={level}>
                    <span>{source} · {level}</span>{' '}
                    {term ? <>{text.slice(0, index)}<mark>{text.slice(index, end)}</mark>{text.slice(end)}</> : text}
                  </div>
                )
              })}
            </div>
          </>
        )}
      </div>
    </Dialog>
  )
}
