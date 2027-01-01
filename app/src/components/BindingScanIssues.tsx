import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Dialog } from './Dialog'
import type { BindingReport } from '../keyBindings'

export function ScanIssuesButton({ report, scan }: {
  report: BindingReport
  scan: { busy: boolean; rescan: () => void }
}) {
  const { t, i18n } = useTranslation()
  const [open, setOpen] = useState(false)
  const title = t(report.complete ? 'bindings.coverage' : 'bindings.showIssues')
  const issues = report.scan_issues ?? []
  const stamp = new Date(report.scanned_at).toLocaleTimeString(i18n.language)
  const retry = issues.some(({ reason }) => reason === 'changed')

  return (
    <>
      <button className="btn-link" type="button" onClick={() => setOpen(true)}>{title}</button>
      <Dialog open={open} title={title} onClose={() => setOpen(false)} actions={
        <>
          {retry && <button className="btn-secondary" type="button" disabled={scan.busy} onClick={scan.rescan}>
            {t('bindings.scanAgain')}
          </button>}
          <button className="btn-primary" type="button" onClick={() => setOpen(false)}>
            {t('bindings.closeIssues')}
          </button>
        </>
      }>
        {open && (
          <div className="kb-scan-details">
            <p>{t('bindings.local')} · {stamp} · {t('bindings.checked', { count: report.checked })}</p>
            <p>{t('bindings.scope')}</p>
            <p>{t('bindings.summary', { visited: report.visited, bytes: Math.ceil(report.bytes / 1024), skipped: report.skipped })}</p>
            {issues.length > 0 ? (
              <ul>
                {issues.map(({ reason, scope, source, path, count }) => {
                  const help = t(
                    ['bindings.scanHelp.' + reason + '-' + scope, 'bindings.scanHelp.' + reason],
                    { defaultValue: '' },
                  )
                  return (
                    <li key={JSON.stringify([reason, scope, source, path])}>
                      <strong>
                        {t('bindings.scanScope.' + scope)} ? {t('bindings.' + reason)}
                        {count > 1 && ` (${count})`}
                      </strong>
                      {source && <code>{path ? `${source}/${path}` : source}</code>}
                      {help && <p>{help}</p>}
                    </li>
                  )
                })}
              </ul>
            ) : (
              Object.entries(report.warnings).filter(([reason]) => reason !== 'storage').map(([reason, count]) => (
                <p key={reason}>{t('bindings.' + reason)} ({count})</p>
              ))
            )}
            {report.uncertain.length > 0 && (
              <>
                <h3>{t('bindings.unresolved')}</h3>
                {report.uncertain.map((path) => <code key={path}>{path}</code>)}
              </>
            )}
            {report.unknown.length > 0 && (
              <>
                <h3>{t('bindings.unknown')} ({report.unknown.length})</h3>
                <p>{t('bindings.unknownHelp')}</p>
                {report.unknown.map((path) => <code key={path}>{path}</code>)}
              </>
            )}
          </div>
        )}
      </Dialog>
    </>
  )
}
