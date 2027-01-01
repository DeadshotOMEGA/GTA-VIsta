import { useEffect, useState } from 'react'
import { listen } from '@tauri-apps/api/event'
import { useTranslation } from 'react-i18next'
import { Check, FileArchive, FolderOpen } from 'lucide-react'
import { sourceDisplay, type CatalogMod, type Fit } from '../api'
import { networkMessage, showApiUsage } from '../network'
import type { DownloadNotice, DownloadState } from '../hooks/downloads'
import { releaseSteps } from '../library'
import { Dialog } from './Dialog'
import { ErrorIcon, Loading } from './Visuals'
import './DownloadAction.css'

function DownloadProgress({ label }: { label: string }) {
  const { t } = useTranslation()
  const [progress, setProgress] = useState<number | null>(null)
  useEffect(() => {
    const unlisten = listen<[number, number | null]>('download-progress', (e) => {
      const [done, total] = e.payload
      setProgress(total ? Math.round((done / total) * 100) : null)
    }).catch(() => null)
    return () => {
      void unlisten.then(stop => stop?.())
    }
  }, [])
  return (
    <>
      <p>{label}</p>
      <Loading label={progress === null ? t('common.loading') : t('dialogs.downloading', { percent: progress })} />
      {progress !== null && (
        <div className="progress" role="progressbar" aria-label={label} aria-valuenow={progress} aria-valuemin={0} aria-valuemax={100}>
          <div style={{ width: `${progress}%` }} />
        </div>
      )}
    </>
  )
}

export function DownloadFeedback({ notice, onClose }: { notice: DownloadNotice | null; onClose: () => void }) {
  const { t, i18n } = useTranslation()
  if (!notice) return null
  const network = !notice.busy && networkMessage(t, notice.error, i18n.language)
  return (
    <Dialog open title={notice.title} required={notice.busy} onClose={onClose}
      illustration={notice.busy ? undefined : <ErrorIcon />}
      actions={!notice.busy && <>
        {notice.redownload && <button type="button" className="btn-secondary" onClick={notice.redownload}>{t('library.redownload')}</button>}
        {notice.local && <button type="button" className="btn-secondary" onClick={notice.local}>
          {t(notice.filename?.toLowerCase().endsWith('.zip') ? 'download.importZip' : 'download.local')}
        </button>}
        <button type="button" className="btn-primary" onClick={onClose}>{t('common.close')}</button>
      </>}>
      {notice.busy ? <DownloadProgress label={notice.label} /> : (
        <div role="alert">
          <p>{notice.label}</p>
          {network && <>
            <p>{network}</p>
            <button type="button" className="btn-link" onClick={() => { onClose(); showApiUsage() }}>{t('usage.view')}</button>
          </>}
          {notice.filename && <p>{t('download.localHelp', { filename: notice.filename })}</p>}
          {notice.error?.limit_mib && <p>{t('download.tooLarge', { limit: notice.error.limit_mib })}</p>}
          {!network && !notice.error?.limit_mib && notice.detail && (
            <details>
              <summary>{t('common.showDetails')}</summary>
              <pre className="error-details">{sourceDisplay(notice.detail)}</pre>
            </details>
          )}
        </div>
      )}
    </Dialog>
  )
}

export function DownloadAction({ mod, fit, state, onGuide, compact = false }: {
  mod: CatalogMod; fit: Fit; state: DownloadState; onGuide: () => void; compact?: boolean
}) {
  const { t } = useTranslation()
  const { version, current, openDownload, openStaging } = state
  const { final, reason, downloaded, staged, review } = releaseSteps(state, fit.fit, compact)
  if (state.importProjectZip) {
    return <>
      {!compact && <p className="muted small">{t('download.projectZipHelp')}</p>}
      <div className="import-zip project-zip-actions">
        <button type="button" className="btn-secondary" onClick={state.importProjectZip}>
          <FileArchive size={15} aria-hidden /> {t('download.importZip')}
        </button>
        {downloaded && !staged && <button type="button" className="btn-secondary" onClick={state.stage}>{t('library.stage')}</button>}
        {staged && <button type="button" className="btn-secondary" onClick={onGuide}>{t('library.guide')}</button>}
        {!compact && current && <span className="muted small">{current.filename}</span>}
      </div>
    </>
  }
  if (state.portableApplication && state.appOwner === 'application' && state.installed !== undefined) {
    return <div className="download-folders">
      <button type="button" className="btn-secondary" onClick={onGuide}>{t('release.applicationDetails')}</button>
    </div>
  }
  const step = (id: 'download' | 'stage' | 'install', click: () => void, complete: boolean, disabled?: string) => {
    const label = t('library.' + (id === 'install' ? final : id))
    const info = complete ? 'done' : disabled || (id === 'install' ? 'guide' : id === 'stage' && current?.stage_error ? 'retry' : '')
    const tip = info ? t('library.' + info) : ''
    const title = [label, tip, version].filter(Boolean).join(' · ')
    // Disabled native buttons cannot receive keyboard focus. Keep their explanation
    // in the tab order and show it above the row, including on narrow cards.
    return <span className="step-wrap" tabIndex={disabled && !complete ? 0 : undefined}
      aria-label={disabled && !complete ? title : undefined} title={title}>
      <button type="button" data-step={id} data-complete={complete} data-update={id === 'install' && final === 'update'}
        disabled={complete || !!disabled} onClick={click} title={title}
        aria-label={title + ' · ' + mod.entry.name}>
        {complete && <Check size={14} strokeWidth={2.5} aria-hidden />}
        {label}
      </button>
      {tip && disabled && !complete && <span aria-hidden className="step-hint">{tip}</span>}
    </span>
  }
  return <>
    <div className="download-actions">
      {step('download', state.download, downloaded, !version ? 'noRelease' : undefined)}
      {step('stage', state.stage, staged, !version ? 'noRelease' : !downloaded ? 'downloadFirst' : undefined)}
      {step('install', onGuide, false, reason)}
    </div>
    {!compact && <>
      {(openDownload || openStaging) && <div className="download-folders">
        {openDownload && <button type="button" className="btn-link small" onClick={openDownload}>
          <FolderOpen size={12} />{t('download.openDownloads')}
        </button>}
        {openStaging && <button type="button" className="btn-link small" style={{gridColumn: 2}} onClick={openStaging}>
          <FolderOpen size={12} />{t('download.openStaging')}
        </button>}
      </div>}
      {state.zip && <div className="import-zip">
        <button type="button" className="btn-secondary small" onClick={state.zip.pick}
          title={t('download.localHelp', { filename: state.zip.filename })}>
          <FileArchive size={15} aria-hidden />{t('download.importZip')}
        </button>
        <span className="muted small selectable">{state.zip.filename}</span>
      </div>}
      {review && <p className="muted small">{t('library.review')}</p>}
      {state.saved.some(p => p.version === version && p !== current)
        && <p className="muted small">{t('library.otherAsset')}</p>}
    </>}
  </>
}
