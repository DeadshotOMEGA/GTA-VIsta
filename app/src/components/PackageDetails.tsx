import { useState } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { ExternalLink, FolderOpen, RotateCw } from 'lucide-react'
import { api, tr, sourceDisplay, toUiError, type PackageInfo } from '../api'
import { keys, useCatalog } from '../hooks/data'
import { useInstallation } from '../hooks/useInstallation'
import { checkTransferredGuide } from '../hooks/refresh'
import { repositoryRoot } from '../manage'
import {packageChange} from '../review'
import { matchesAsset } from '../library'
import { useLargeStage } from '../hooks/useLargeStage'
import { StageSummary } from './InstallGuide'
import { Dialog } from './Dialog'

/** Versions kept in storage are independent of what is installed in the active game. */
export function PackageDetails({ packages, installer }: { packages: PackageInfo[]; installer?: string | null }) {
  const { t, i18n } = useTranslation()
  const client = useQueryClient()
  const reviewStage = useLargeStage()
  const catalog = useCatalog()
  const tracking = useInstallation()
  const [confirmClear, setConfirmClear] = useState(false)
  const [selected, setSelected] = useState('')
  const [corrupt, setCorrupt] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const pkg = packages.find(p => p.id === selected) ?? packages[0]
  const current=catalog.data?.mods.find(m=>m.key===pkg.key)?.entry.versions.find(v=>v.version===pkg.version)
  const change=current&&packageChange(pkg,current)
  const staged = pkg.status === 'staged'
  const release = corrupt === pkg.id && catalog.data?.mods.find(m => m.key === pkg.key)?.entry.versions
    .find(v => v.available !== false && matchesAsset(pkg, pkg.key, v))
  const run = async (action: () => Promise<unknown>) => {
    setError('')
    setBusy(true)
    try {
      await action()
    } catch (e) {
      const failure = toUiError(e)
      if (failure.kind === 'download_corrupt') setCorrupt(pkg.id)
      setError(sourceDisplay(failure.detail))
    } finally {
      setBusy(false)
      void client.invalidateQueries({ queryKey: keys.packages })
    }
  }
  const retry = async (download = false) => {
    const transfer = download && release
      ? await api.downloadMod(pkg.key, release.version, release.asset, release.identity)
      : await api.stageDownload(pkg.id)
    setCorrupt('')
    const result = await reviewStage(transfer)
    if (!result) return
    const origin = catalog.data?.mods.find(m=>m.key===pkg.key)?.entry
    const project = repositoryRoot(origin?.homepage??result.project??'')
    const log=origin?.versions.find(v=>matchesAsset(result,pkg.key,v))?.changelog
    if(project) void checkTransferredGuide(client,project,result,log?tr(log,i18n.language):'').catch(()=>undefined)
    if (result.stage_error) setError(sourceDisplay(result.stage_error))
    void tracking.rescan()
    void client.invalidateQueries({ queryKey: keys.manage })
    void client.invalidateQueries({ queryKey: keys.frameworks })
  }
  const scan = staged && pkg.inspection
  const files = scan ? [...scan.installers, ...scan.payloads] : pkg.files
  const types = [...new Set(files.map(path => path.split('.').pop()?.toUpperCase()))].join(' / ')
  return (
    <section className="package-details">
      {change==='replaced'&&<strong className="warn-text">{i18n.language==='nl'?'Vorige uitgave':'Previous release'}</strong>}
      {change==='uncertain'&&<strong className="warn-text">{t('release.review')}</strong>}
      <div className="package-summary">
        <span className={'badge ' + (staged ? 'accent' : 'untested')}>{t('download.' + pkg.status)}</span>
        {packages.length > 1 ? (
          <select className="select" value={pkg.id} aria-label={t('packages.savedVersion')}
            onChange={e => { setSelected(e.target.value); setError('') }}>
            {packages.map(p => <option key={p.id} value={p.id}>{p.version} · {p.filename}</option>)}
          </select>
        ) : <strong>{pkg.version}</strong>}
      </div>
      {pkg.downloaded_at && <small className="muted">{t('download.downloaded')} · {new Date(pkg.downloaded_at).toLocaleString(i18n.language)}</small>}
      {staged && (
        <div className="package-method">
          {scan ? <StageSummary scan={scan} /> : <><strong>{t('packages.' + pkg.method)}</strong>{types && <span>{types}</span>}</>}
        </div>
      )}
      {pkg.fallback_used && <small className="muted">{t('repos.downloadedFrom', { project: sourceDisplay(pkg.fallback_used).replace('https://', '') })}</small>}
      <details>
        <summary>{pkg.filename}</summary>
        {files.length > 0 && <ul>{files.map(f => <li key={f}>{f}</li>)}</ul>}
        {pkg.stage_error && <p className="managed-warning">{sourceDisplay(pkg.stage_error)}</p>}
      </details>
      <div className="managed-links">
        {staged ? (
          <button type="button" className="btn-link" disabled={busy} onClick={() => void run(() => api.openPackage(pkg.id, 'staging'))}>
            <FolderOpen size={15} />{t('settings.staging')}
          </button>
        ) : (
          <button type="button" className="btn-link" disabled={busy} onClick={() => void run(retry)}>
            <RotateCw size={15} />{busy ? t('download.staging') : t(pkg.stage_error ? 'download.retry' : 'library.stage')}
          </button>
        )}
        {release && <button type="button" className="btn-link" disabled={busy} onClick={() => void run(() => retry(true))}>
          {t('library.redownload')}
        </button>}
        {pkg.downloads && <button type="button" className="btn-link" disabled={busy} onClick={() => void run(() => api.openPackage(pkg.id, 'downloads'))}>
          <FolderOpen size={15} />{t('settings.downloads')}
        </button>}
        {pkg.installer_url && pkg.installer_url !== installer && (
          <button type="button" title={pkg.installer_url} className="btn-link" onClick={() => void run(() => api.openLink(pkg.installer_url!))}>
            {t('packages.external')}<ExternalLink size={13} />
          </button>
        )}
      </div>
      <button type="button" className="btn-link danger" disabled={busy || tracking.locked}
        onClick={() => { setError(''); setConfirmClear(true) }}>
        Delete all downloads and staged files
      </button>
      {confirmClear && <Dialog open title="Delete project packages?" required={busy}
        onClose={() => setConfirmClear(false)} actions={<>
          <button type="button" className="btn-ghost" disabled={busy} onClick={() => setConfirmClear(false)}>Cancel</button>
          <button type="button" className="btn-link danger" disabled={busy} onClick={() => void run(async () => {
            const result = await api.clearProjectPackages(pkg.id)
            setConfirmClear(false)
            setError(result.warnings.map(sourceDisplay).join(' '))
            void tracking.rescan()
          })}>Delete all</button>
        </>}>
        <p>Delete verified downloads and staged files for every saved version of {pkg.name}. Installed mod files stay in place.</p>
        {error && <small className="managed-warning" role="alert">{error}</small>}
      </Dialog>}
      {error && !confirmClear && <small className="managed-warning" role="alert">{error}</small>}
    </section>
  )
}

export function VersionDialog({ name, version, onSave, onClose }: {
  name: string
  version: string | null
  onSave: (version: string | null) => Promise<void>
  onClose: () => void
}) {
  const { t } = useTranslation()
  const [text, setText] = useState(version ?? '')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const save = async (value: string | null) => {
    setBusy(true)
    try {
      await onSave(value)
      onClose()
    } catch (e) {
      setBusy(false)
      setError(toUiError(e).detail)
    }
  }
  return (
    <Dialog open required={busy} title={t('packages.setVersion')} onClose={onClose} actions={
      <>
        {version && <button type="button" className="btn-link danger" disabled={busy} onClick={() => void save(null)}>{t('packages.clear')}</button>}
        <button type="button" className="btn-ghost" disabled={busy} onClick={onClose}>{t('common.cancel')}</button>
        <button type="submit" form="version-form" className="btn-primary" disabled={busy || !text.trim()}>{t('common.save')}</button>
      </>
    }>
      <form id="version-form" onSubmit={e => { e.preventDefault(); if (text.trim() && !busy) void save(text.trim()) }}>
        <strong>{name}</strong>
        <p>{t('packages.versionHelp')}</p>
        <label>{t('matchDialog.installedVersion')}
          <input type="text" className="search" required autoFocus maxLength={100} value={text} onChange={e => setText(e.target.value)} />
        </label>
        {error && <p className="danger" role="alert">{error}</p>}
      </form>
    </Dialog>
  )
}
