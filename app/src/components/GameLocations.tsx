import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import { ExternalLink, FolderOpen, RotateCcw } from 'lucide-react'
import { toUiError, type Boot } from '../api'
import { keys } from '../hooks/data'
import { CopyPath } from './Recovery'
import { ErrorBox } from './ErrorBox'

type Paths = Record<string, string | null>
type Locations = { install_id: string; fingerprint: string; values: Paths; overrides: Paths; runner: string; missing: string[]; save_profiles: string[]; additional?: string }
const locations = (installId: string) => invoke<Locations>('game_locations', { installId })

export function OpenLauncher({ installId, locate }: { installId: string; locate: () => void }) {
  const nl = useTranslation().i18n.language === 'nl'
  const [busy, setBusy] = useState(false)
  const [failed, setFailed] = useState(false)
  async function launch() {
    setBusy(true)
    try {
      const info = await locations(installId)
      if (!info.overrides.launcher || info.missing.some(k => ['working', 'launcher'].includes(k))) { locate(); return }
      await invoke('open_launcher', { installId, fingerprint: info.fingerprint })
      setFailed(false)
    } catch { setFailed(true) } finally { setBusy(false) }
  }
  return <button className="btn-secondary small open-launcher" type="button" disabled={busy} onClick={() => failed ? locate() : void launch()}>
    <ExternalLink size={14} />{failed ? (nl ? 'Launcher zoeken' : 'Locate launcher') : (nl ? 'Launcher openen' : 'Open Launcher')}
  </button>
}

export function GameLocations({ installId, add }: { installId: string; add: () => void }) {
  const nl = useTranslation().i18n.language === 'nl'
  const client = useQueryClient()
  const [error, setError] = useState<unknown>()
  const [busy, setBusy] = useState(false)
  const query = useQuery({ queryKey: ['locations', installId], queryFn: () => locations(installId), retry: false })
  const info = query.data
  const fields = nl
    ? { launcher: 'Launcher-applicatie', working: 'Launchermap', runner: 'Runnermap', game: 'Spelmap', saves: 'Opslagmap', mods: 'Modsmap', plugins: 'Pluginmap', scripts: 'Scriptmap' }
    : { launcher: 'Launcher application', working: 'Launcher folder', runner: 'Runner folder', game: 'Game folder', saves: 'Saves folder', mods: 'Mods folder', plugins: 'Plugins folder', scripts: 'Scripts folder' }
  async function change(key: string, action: 'browse' | 'open' | 'reset' | 'confirm', selected?: string) {
    setBusy(true); setError(null)
    try {
      const args = { installId, key, fingerprint: info?.fingerprint }
      if (action === 'open') return await invoke<void>('open_location', args)
      const path = action === 'browse' ? await open({ directory: key !== 'launcher', multiple: false,
        filters: key === 'launcher' ? [{ name: 'Windows', extensions: ['exe'] }] : undefined }) : selected ?? null
      if (action === 'browse' && !path) return
      const boot = await invoke<Boot>('save_location', { ...args, path })
      client.setQueryData(keys.boot, boot)
      await Promise.all([keys.frameworks, keys.installed, keys.manage, keys.catalog, ['installation-report'], ['comparison'], ['locations']]
        .map(queryKey => client.resetQueries({ queryKey })))
    } catch (e) { setError(e); void query.refetch() } finally { setBusy(false) }
  }
  const browse = nl ? 'Bladeren' : 'Browse'
  const folder = nl ? 'Map openen' : 'Open folder'
  const reset = nl ? 'Herstellen' : 'Reset'
  return <section id="game-locations" className="panel">
    <h2>{nl ? 'Spellocaties' : 'Game locations'}</h2>
    <p className="muted">{nl ? 'Bevestig de launcher voor dit spel. Gebruik Spelen voor de runner. Een andere runner krijgt een eigen profiel.' : 'Confirm a launcher for Open Launcher. Play uses the runner. Browse for another runner to add or select its own profile.'}</p>
    {!!(error || query.error) && <ErrorBox error={toUiError(error || query.error)} compact />}
    {info && Object.entries(fields).map(([key, label]) => {
      const path = key === 'runner' ? info.runner : info.values[key]
      const manual = info.overrides[key]
      const missing = info.missing.includes(key)
      return <div key={key} className="location-row" data-location={key}>
        <div><strong>{label}</strong>
          <small className={missing ? 'warn-text' : 'muted'}>{missing ? (nl ? 'Niet gevonden' : 'Missing · browse to locate') : manual ? (nl ? 'Handmatig' : 'Override') : path ? (nl ? 'Gedetecteerd' : 'Detected') : '—'}</small>
          {path && <span className="path">{path}</span>}
          {key === 'mods' && info.additional && <span className="path">+ {info.additional}</span>}
          {key === 'saves' && !manual && info.save_profiles.map(p => <button key={p} type="button" className="btn-link small" disabled={busy} onClick={() => void change(key, 'confirm', p)}>{nl ? 'Kiezen' : 'Use'} · {p}</button>)}
        </div>
      <div className="recovery-actions">
          {key === 'launcher' && !manual && path && !missing && <button type="button" className="btn-primary small" disabled={busy} onClick={() => void change(key, 'confirm', path)}>{nl ? 'Bevestigen' : 'Confirm'}</button>}
          {path && <CopyPath path={path} />}
          {path && <button type="button" className="btn-icon" title={folder} aria-label={folder} disabled={busy || missing} onClick={() => void change(key, 'open')}><FolderOpen size={16} /></button>}
          <button type="button" className="btn-secondary small" disabled={busy} onClick={() => key === 'runner' ? add() : void change(key, 'browse')}>{browse}</button>
          {manual && <button className="btn-icon" type="button" title={reset} aria-label={reset} disabled={busy} onClick={() => void change(key, 'reset')}><RotateCcw size={15} /></button>}
        </div>
      </div>
    })}
  </section>
}
