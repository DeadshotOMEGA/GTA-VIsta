import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { FolderOpen } from 'lucide-react'
import { sourceDisplay, toUiError } from '../api'
import { readyFolders, type FolderChoice } from '../destinations'
import type { Inventory, Rules } from '../frameworks'
import { tracking, type TrackingStarted } from '../installation'
import { Dialog } from './Dialog'
import { CopyPath } from './Recovery'

export function TrackingReady({ start, installId, inventory, rules, runner, close }: {
  start: TrackingStarted
  installId: string
  inventory?: Inventory
  rules?: Rules
  runner?: string
  close: () => void
}) {
  const { t } = useTranslation()
  const [folders] = useState(() => readyFolders(start, inventory, rules, runner))
  const [pending, setPending] = useState(folders.automatic.length > 0)
  const [opening, setOpening] = useState('')
  const [errors, setErrors] = useState<Record<string, string>>({})
  const initial = useRef(false)

  async function open(folder: FolderChoice) {
    const { target } = folder
    const id = start.record?.id
    if (!id) return
    setOpening(target.kind)
    setErrors(previous => ({ ...previous, [target.kind]: '' }))
    try {
      await tracking.openFolder(installId, id, target)
    } catch (error) {
      setErrors(previous => ({ ...previous, [target.kind]: sourceDisplay(toUiError(error).detail) }))
    } finally {
      setOpening('')
    }
  }

  useEffect(() => {
    if (initial.current) return
    initial.current = true
    void (async () => {
      for (const folder of folders.automatic) await open(folder)
      setPending(false)
    })()
  })

  const busy = pending || !!opening
  function folderRow(folder: FolderChoice) {
    const { kind } = folder.target
    const error = errors[kind]
    return <li key={kind} className="install-ready-folder">
      <strong>{t('installation.folder.' + kind)}</strong>
      <button type="button" className="btn-secondary small" disabled={busy} onClick={() => void open(folder)}>
        <FolderOpen size={15} aria-hidden="true" />
        {t(opening === kind ? 'installation.openingFolder' : error ? 'installation.retry' : 'installation.openFolder')}
      </button>
      {folder.path && <div className="install-ready-path">
        <code>{folder.path}</code>
        <CopyPath path={folder.path} />
      </div>}
      {error && <small role="alert">{error}</small>}
    </li>
  }

  return <Dialog open title={t('installation.ready')} onClose={close} required={busy}
    actions={<button type="button" className="btn-primary" disabled={busy} onClick={close}>{t('installation.done')}</button>}>
    <div className="installation-editor install-ready">
      <p role="status">{t(folders.installer ? 'installation.readyInstaller' : 'installation.readyCopy')}</p>
      {folders.automatic.length > 0 && <ul>{folders.automatic.map(folderRow)}</ul>}
      {folders.needsChoice && <p>{t('installation.chooseDestination')}</p>}
      {folders.choices.length > 0 && <ul>{folders.choices.map(folderRow)}</ul>}
    </div>
  </Dialog>
}
