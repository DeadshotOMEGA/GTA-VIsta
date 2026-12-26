import { invoke } from '@tauri-apps/api/core'
import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { TriangleAlert } from 'lucide-react'
import { toUiError } from '../api'
import type { InventoryFile, PluginConflict } from '../frameworks'
import { useGameScan, useInstalled, useRefresh } from '../hooks/data'
import { useProjectFiles } from '../hooks/inventory'
import { useInstallation } from '../hooks/useInstallation'
import { Dialog } from './Dialog'

export function ScanWarnings() {
  const { t } = useTranslation()
  const scan = useGameScan()
  const warnings = scan.data?.inventory?.warnings ?? []
  if (!warnings.length) return null
  return <details className="inventory-warning banner warn">
    <summary>{t('preview.incomplete')} · {warnings.length}</summary>
    {warnings.map(w => <div className="path" key={w}>{w}</div>)}
  </details>
}

export function FileLocation({ file }: { file: InventoryFile }) {
  const { t } = useTranslation()
  return <div className="file-location">
    <span>{t('preview.loaders.' + file.loader)} · {t('preview.roles.' + file.role)} · {t(!file.enabled ? 'common.off' : file.eligible ? 'preview.ready' : 'preview.inactive')}</span>
    <span className="path">{file.location}</span>
  </div>
}

function Review({ conflict, files }: { conflict: PluginConflict; files: InventoryFile[] }) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const [confirm, setConfirm] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const scan = useGameScan()
  const installed = useInstalled(false)
  const tracking = useInstallation()
  const refresh = useRefresh()
  const game = scan.data?.install_id
  const pair = files.filter(f => f.path === conflict.a || f.path === conflict.b)
  const label = t('preview.' + conflict.kind)
  const disabled = !game || busy || tracking.locked || scan.isError || scan.isFetching || pair.length !== 2
  const close = () => { setOpen(false); setConfirm(false); setError('') }
  const save = async (action: 'keep' | 'disable' | 'reopen') => {
    if (disabled) return
    setBusy(true)
    try {
      await invoke('review_duplicate', { installId: game, id: conflict.id, action })
      close()
    } catch (e) {
      setError(toUiError(e).detail)
      setConfirm(false)
    } finally {
      refresh()
      setBusy(false)
    }
  }
  return <>
    <button className="btn-link conflict-review" type="button" onClick={() => setOpen(true)}>
      <TriangleAlert size={15} /><span>{label} · {pair[0]?.name}</span> {t('preview.review')}
    </button>
    {open && <Dialog open title={confirm ? t('preview.confirm') : label} onClose={close} required={busy} actions={<>
      <button className="btn-ghost" disabled={busy} onClick={close}>{t('common.cancel')}</button>
      {confirm ? <button className="btn-primary danger confirm-disable" disabled={disabled}
        onClick={() => void save('disable')}>{t('preview.disable')}</button>
        : conflict.reviewed ? <button className="btn-secondary reopen-conflict" disabled={disabled}
          onClick={() => void save('reopen')}>{t('preview.reopen')}</button> : <>
          <button className="btn-secondary keep-both" disabled={disabled} onClick={() => void save('keep')}>{t('preview.keep')}</button>
          {conflict.disable && <button className="btn-primary disable-copy" disabled={disabled || !!installed.data?.state.safe_mode}
            onClick={() => setConfirm(true)}>{t('preview.disable')}</button>}
        </>}
    </>}>
      <div className="conflict-compare">
        {pair.map(file => <div className="conflict-copy" key={file.path} data-extra={file.path === conflict.disable}>
          {conflict.disable && <span className="eyebrow">{t(file.path === conflict.disable ? 'preview.extra' : 'preview.retain')}</span>}
          <strong>{file.name} · {file.version || t('manage.unknown')}</strong>
          <FileLocation file={file} />
          <small className="path">{file.project ?? file.owner ?? t('preview.local')}</small>
          <small className="path">SHA-256 · {file.sha256 ?? t('manage.unknown')}</small>
          {file.evidence.map(e => <small key={e}>{e}</small>)}
        </div>)}
        {confirm ? <><p>{t('preview.confirmHelp')}</p><strong className="path">{pair.find(f => f.path === conflict.disable)?.location}</strong></>
          : <>{conflict.disable && <p>{t(pair.find(f => f.path === conflict.disable)?.loader === 'vicehook'
            ? 'preview.keepVise' : 'preview.disableHelp')}</p>}<p className="muted">{t('preview.keepHelp')}</p></>}
        {error && <p role="alert">{error}</p>}
      </div>
    </Dialog>}
  </>
}

export function Conflicts({ items, reviewed = false }: { items: PluginConflict[]; reviewed?: boolean }) {
  const { t } = useTranslation()
  const files = useGameScan().data?.inventory?.files
  if (!files || !items.length) return null
  const render = (item: PluginConflict) => <Review key={item.id} conflict={item} files={files} />
  const kept = items.filter(c => c.reviewed)
  return <div className="conflict-list">
    {items.filter(c => !c.reviewed).map(render)}
    {reviewed && kept.length > 0 && <details className="reviewed-conflicts">
      <summary>{t('preview.reviewed')} · {kept.length}</summary>
      {kept.map(render)}
    </details>}
  </div>
}

export function ProjectFiles({ projectKey }: { projectKey: string }) {
  const { i18n } = useTranslation()
  const { conflicts, files } = useProjectFiles(projectKey)
  if (!conflicts.length && !files.length) return null
  return <section className="panel project-inventory" data-detail="conflicts" tabIndex={-1}>
    <Conflicts items={conflicts} reviewed />
    <details className="pd-files">
      <summary>{i18n.language==='nl'?'Geïnstalleerde bestanden':'Installed files'} ({files.length})</summary>
    {files.map(file => <div key={file.path} className="project-inventory-file">
      <strong>{file.name}{file.version && ' · ' + file.version}</strong>
      <FileLocation file={file} />
    </div>)}
    </details>
  </section>
}
