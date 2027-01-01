import { GameLocations } from '../components/GameLocations'
import { Compare, CopyPath } from '../components/Recovery'
import { PortWatch } from '../components/PortWatch'
import { catalogStatus } from '../availability'
import { useState } from 'react'
import {BindingBackups} from '../components/BindingTools'
import { useTranslation } from 'react-i18next'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import { CircleAlert, FolderOpen, RefreshCw } from 'lucide-react'
import { api, sourceDisplay, sourceError, toUiError, type Boot, type SourceView, type UiError, type StorageFolder, type StorageInfo } from '../api'
import wordmark from '../assets/brand/wordmark.png'
import { ErrorBox } from '../components/ErrorBox'
import { Toggle } from '../components/Toggle'
import { Dialog } from '../components/Dialog'
import { RepositoryButton } from '../components/RepositoryButton'
import { keys, useBoot, useCatalog, useRepositories, useSources } from '../hooks/data'
import { SourceHistory,LinkSource } from '../components/SourceReview'
import { useSourceRefresh } from '../hooks/sourceRefresh'
import { appKey, useApps } from '../hooks/portable'
import { application, isPortableMethod, type Method } from '../portable'
import { repositoriesFor } from '../manage'
import { ApiUsage } from '../components/ApiUsage'

function bytes(n: number, lang: string): string {
  const units = ['B', 'KB', 'MB', 'GB']
  let i = 0
  let v = n
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024
    i++
  }
  return `${v.toLocaleString(lang, { maximumFractionDigits: i ? 1 : 0 })} ${units[i]}`
}

export function Settings({ boot, onAddGame, onOpen, frameworks }: { boot: Boot; onOpen: (key: string) => void; frameworks: () => void; onAddGame: () => void }) {
  const { t, i18n } = useTranslation()
  const qc = useQueryClient()
  const setBoot = (b: Boot) => {
    qc.setQueryData(keys.boot, b)
    void qc.invalidateQueries({ queryKey: keys.installed })
    void qc.invalidateQueries({ queryKey: keys.frameworks })
    void qc.invalidateQueries({ queryKey: keys.catalog })
  }
  const [error, setError] = useState<UiError | null>(null)
  const selected = boot.installs.find(i => i.id === boot.active)
  const release = boot.vodka_release
  const [confirmRemove, setConfirmRemove] = useState<string | null>(null)
  const guard = async (f: () => Promise<void>) => {
    setError(null)
    try {
      await f()
    } catch (e) {
      setError(toUiError(e))
    }
  }

  return (
    <div className="page settings">
      <h1>{t('settings.title')}</h1>
      {error && <ErrorBox error={error} compact />}

      <section className="panel">
        <h2>{t('settings.games')}</h2>
        {release && selected?.build_id === 'vodka' && selected.exe.toLowerCase() !== release.exe.toLowerCase() &&
          <section className="recovery-box">
            <strong>Americas Launcher · {release.label} {release.version}</strong>
            <span className="path">{release.exe}</span>
            <span>{i18n.language === 'nl' ? 'Selecteer deze runner en vergelijk de profielen. Je bestaande bestanden blijven staan.' : 'Use this runner and compare profiles. Your current files will stay in place.'}</span>
            <button className="btn-secondary small use-release" type="button" onClick={() => void guard(async () => setBoot(await api.selectRelease(selected.id, release.exe)))}>
              {i18n.language === 'nl' ? 'Deze runner gebruiken' : 'Use this runner'}</button>
          </section>}
        <ul className="mod-list">
          {boot.installs.map((i) => (
            <li key={i.id} className="mod-row">
              <div className="mod-row-main static">
                <strong>{i.label}</strong>
                <span className="path">{i.exe}</span>
              </div>
              {boot.active === i.id ? (
                <span className="badge works">{t('settings.active')}</span>
              ) : (
                <button type="button" className="btn-secondary small" onClick={() => void guard(async () => setBoot(await api.setActive(i.id)))}>
                  {t('settings.use')}
                </button>
              )}
              <button type="button" className="btn-link danger" onClick={() => setConfirmRemove(i.id)}>
                {t('settings.removeGame')}
              </button>
            </li>
          ))}
        </ul>
        <button type="button" className="btn-secondary" onClick={onAddGame}>
          + {t('settings.addGame')}
        </button>
        <Dialog
          open={!!confirmRemove}
          title={t('settings.removeGame')}
          onClose={() => setConfirmRemove(null)}
          actions={
            <>
              <button type="button" className="btn-secondary" onClick={() => setConfirmRemove(null)}>
                {t('common.cancel')}
              </button>
              <button
                type="button"
                className="btn-primary"
                onClick={() => {
                  const id = confirmRemove
                  setConfirmRemove(null)
                  if (id) void guard(async () => setBoot(await api.removeInstall(id)))
                }}
              >
                {t('common.remove')}
              </button>
            </>
          }
        >
          <p>{t('settings.removeGameConfirm', { name: boot.installs.find((i) => i.id === confirmRemove)?.label ?? '' })}</p>
        </Dialog>
      </section>

      {boot.preview_22 && boot.active && <>
        <Compare key={'compare-' + boot.active} boot={boot} onOpen={onOpen} frameworks={frameworks} />
        <GameLocations key={boot.active} installId={boot.active} add={onAddGame} />
      </>}
      <section className="panel">
        <h2>{t('settings.appearance')}</h2>
        <div className="two-col">
        <label>
          <span>{t('settings.theme')}</span>
          <select
            className="select"
            value={boot.theme === 'light' ? 'light' : 'dark'}
            onChange={(e) =>
              void guard(async () => {
                document.documentElement.dataset.theme = e.target.value
                setBoot(await api.setPrefs({ theme: e.target.value }))
              })
            }
          >
            <option value="dark">{t('settings.dark')}</option>
            <option value="light">{t('settings.light')}</option>
          </select>
        </label>
        </div>
      </section>

      <Sources />
      <ApiUsage />
      <Storage lang={i18n.language} boot={boot} />

      <section className="panel">
        <h2>{t('settings.help')}</h2>
        <Diagnostics />
      </section>

      <section className="panel about">
        <h2>{t('settings.about')}</h2>
        <img src={wordmark} alt="GTA VIsta" className="about-logo" />
        <p>GTA VIsta {boot.version}</p>
        <p>{t('settings.openSource')}</p>
        <p className="disclaimer">{t('settings.disclaimer')}</p>
        <button type="button" className="btn-link" onClick={() => void api.openLink('https://github.com/DeadshotOMEGA/GTA-VIsta')}>
          github.com/DeadshotOMEGA/GTA-VIsta ↗
        </button>
      </section>
    </div>
  )
}

export function Sources({ onAdded }: { onAdded?: () => void }) {
  const { t } = useTranslation()
  const qc = useQueryClient()
  const sources = useSources()
  const game = useBoot().data?.active
  const repos = useRepositories().data
  const apps = useApps()
  const [savingType, setSavingType] = useState<string>()
  const catalog = useCatalog(!onAdded)
  const refresh = useSourceRefresh(catalog.data)
  const [url, setUrl] = useState('')
  const [key, setKey] = useState('')
  const [error, setError] = useState<UiError | null>(null)
  const [busy, setBusy] = useState(false)
  const set = (s: SourceView[]) => {
    qc.setQueryData(keys.sources, s)
    void qc.invalidateQueries({ queryKey: keys.frameworks })
    void qc.invalidateQueries({ queryKey: keys.catalog })
  }
  const watch = /^https:\/\/portwatch-vi\.xyz\/mods\/?#/i.test(url.trim())
  const isList = sourceDisplay(url.trim()).toLowerCase().endsWith('.json')
  const add = async () => {
    setBusy(true)
    setError(null)
    try {
      set(await api.addSource(url, isList ? key : undefined))
      setUrl('')
      setKey('')
      onAdded?.()
    } catch (e) {
      setError(sourceError(e))
    } finally {
      setBusy(false)
    }
  }
  async function setProjectType(source: SourceView, method: Method) {
    if (!source.project) return
    const project = repositoriesFor(repos, source.project)?.primary_url ?? source.project
    const app = application(apps.data, project)
    setSavingType(source.id)
    setError(null)
    try {
      await invoke('portable_change', {
        request: {
          action: 'preferences', project, game: game ?? null, revision: app?.revision, method,
          owner: !app && isPortableMethod(method) ? 'application' : undefined,
        },
      })
      await qc.invalidateQueries({ queryKey: appKey })
    } catch (e) {
      setError(toUiError(e))
    } finally {
      setSavingType(undefined)
    }
  }
  const label = (s: SourceView) =>
    ({
      official: t('settings.sourceOfficial'),
      github: t('settings.sourceGithub'),
      gitea: t('settings.sourceGitea'),
      registry: t('settings.sourceList'),
      registry_signed: t('settings.sourceListSigned'),
    })[s.kind]

  return (
    <section className={onAdded ? 'source-dialog' : 'panel'}>
      {!onAdded && <>
        <h2>{t('settings.sources')}</h2>
        <div className="catalog-check">
          <strong>{catalog.isPending ? t('common.loading') : t('discover.' + (catalog.data ? catalogStatus(catalog.data) : 'unavailable'))}</strong>
          <span>{t('preview.official')}</span>
        </div>
      </>}
      <p className="muted">{t('settings.sourcesHelp')}</p>
      <p className="muted small">PortWatch · https://portwatch-vi.xyz/mods/#extendedshops</p>
      <ul className="mod-list source-rows">
        {!onAdded && (sources.data ?? []).map((s) => {
          const source = refresh.status(s.id, s.kind)
          const project = s.project && (repositoriesFor(repos, s.project)?.primary_url ?? s.project)
          const app = application(apps.data, project)
          const type = isPortableMethod(app?.method) ? app!.method : 'auto'
          const refreshLabel = t('usage.refresh', { name: sourceDisplay(s.name) })
          return <li key={s.id} className={s.enabled ? 'mod-row' : 'mod-row off'}>
            <Toggle
              checked={s.enabled}
              label={sourceDisplay(s.name)}
              disabled={!s.removable}
              onChange={(on) => void api.setSource(s.id, on).then(set).catch((e) => setError(sourceError(e)))}
            />
            <div className="mod-row-main static">
              <strong>{sourceDisplay(s.name)}</strong>
              <span className="muted small">
                {label(s)} · {sourceDisplay(s.detail)}
              </span>
              {s.enabled&&s.project&&(source.problem||source.noPackage)&&<LinkSource source={s}/>}
              {s.enabled && <span className={source.cached || source.queued ? 'warn-text small' : 'muted small'}>{source.info}</span>}
            </div>
            {s.enabled && (
              <button type="button" className="btn-icon" title={refreshLabel} aria-label={refreshLabel}
                disabled={refresh.busy !== null || source.blocked} onClick={() => void refresh.retry(s.id)}>
                <RefreshCw size={16} className={refresh.busy === s.id ? 'spin' : undefined} />
              </button>
            )}
            {(s.kind === 'github' || s.kind === 'gitea') && s.project && (
              <RepositoryButton primary={s.project} compact />
            )}
            {(s.kind === 'github' || s.kind === 'gitea') && project && apps.enabled && (
              <select className="select source-type" value={type}
                aria-label={t('settings.projectTypeFor', { name: sourceDisplay(s.name) })}
                disabled={!apps.data || !!savingType || !!app?.pending}
                onChange={(e) => void setProjectType(s, e.target.value as Method)}>
                <option value="auto" disabled={!!app?.active}>{t('settings.projectTypeAuto')}</option>
                <option value="portable">{t('settings.projectTypePortable')}</option>
                <option value="portable_plugins">{t('settings.projectTypePortablePlugins')}</option>
              </select>
            )}
            {s.removable && (
              <button type="button" className="btn-link danger" onClick={() => void api.setSource(s.id, null, true).then(set).catch((e) => setError(sourceError(e)))}>
                {t('common.remove')}
              </button>
            )}
            {s.enabled && source.message && (
              <span className={source.noPackage ? 'source-issue muted small' : 'source-issue warn-text small'}>
                {!source.noPackage && <CircleAlert size={14} />}
                {source.noPackage ? t('download.projectZipHelp') : source.message}
              </span>
            )}
          </li>
        })}
      </ul>
      {!onAdded&&<SourceHistory sources={sources.data??[]} refresh={refresh}/>}
      {sources.isError && <ErrorBox error={sourceError(sources.error)} compact />}
      {refresh.error && <ErrorBox error={refresh.error} compact />}
      <form
        className="row add-source"
        onSubmit={(e) => {
          e.preventDefault()
          if (url.trim() && !watch) void add()
        }}
      >
        <input type="url" autoFocus={!!onAdded} className="search" placeholder={t('settings.addSourcePlaceholder')} aria-label={t('settings.sources')} value={url} onChange={(e) => setUrl(e.target.value)} />
        {isList && <input className="search" placeholder={t('settings.sourceKey')} aria-label={t('settings.sourceKey')} value={key} onChange={(e) => setKey(e.target.value)} />}
        {!watch && <button type="submit" className="btn-primary" disabled={busy || !url.trim()}>
          {t('settings.addSource')}
        </button>}
      </form>
      {watch && <PortWatch source={url.trim()} key={url} done={() => { setUrl(''); onAdded?.() }} />}
      {error && <ErrorBox error={error} compact />}
    </section>
  )
}

function Storage({ lang, boot }: { lang: string; boot: Boot }) {
  const { t } = useTranslation()
  const qc = useQueryClient()
  const storage = useQuery({ queryKey: keys.storage, queryFn: api.storage })
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const run = async (action: () => Promise<StorageInfo | void>) => {
    setBusy(true)
    setError('')
    try {
      const next = await action()
      if (next) qc.setQueryData(keys.storage, next)
    } catch (e) {
      setError(toUiError(e).detail)
    } finally {
      setBusy(false)
    }
  }
  const choose = (folder: StorageFolder) => run(async () => {
    const path = await open({ directory: true, multiple: false, title: t('settings.' + folder) })
    if (path) return api.setStorage(folder, path)
  })
  return (
    <section className="panel">
      <h2>{t('settings.storage')}</h2>
      <p className="muted small">{t('settings.storageHelp')}</p>
      <BindingBackups/>
      <div className="storage-folder auto-stage">
        <div><strong>{t('preview.auto')}</strong><p className="muted small">{t('preview.autoHelp')}</p></div>
        <Toggle label={t('preview.auto')} checked={boot.auto_stage_downloads !== false} disabled={busy}
          onChange={value => void run(async () => {
            const b = await api.setPrefs({ auto_stage_downloads: value })
            qc.setQueryData<Boot>(keys.boot, old => old && { ...old, auto_stage_downloads: b.auto_stage_downloads })
          })} />
      </div>
      <div className="storage-folder">
        <div>
          <label htmlFor="release-retention"><strong>{t('settings.releaseRetention')}</strong></label>
          <p id="release-retention-help" className="muted small">{t('settings.releaseRetentionHelp')}</p>
        </div>
        <select id="release-retention" className="select" aria-describedby="release-retention-help"
          value={boot.release_retention ?? 3} disabled={busy}
          onChange={event => {
            const limit = Number(event.currentTarget.value)
            void run(async () => {
              const b = await api.setPrefs({ release_retention: limit })
              qc.setQueryData<Boot>(keys.boot, old => old && { ...old, release_retention: b.release_retention })
            })
          }}>
          {Array.from({ length: 20 }, (_, index) => index + 1).map(limit => <option key={limit} value={limit}>{limit}</option>)}
          <option value={0}>{t('settings.retentionUnlimited')}</option>
        </select>
      </div>
      {storage.isError && <ErrorBox error={toUiError(storage.error)} compact action={() => void storage.refetch()} />}
      {(boot.preview_22 ? ['downloads', 'staging', 'applications'] as const : ['downloads', 'staging'] as const).map(folder => (
        <div className="storage-folder" key={folder}>
          <div>
            <strong>{t('settings.' + folder)}</strong>
            <span className="path">{storage.data?.[folder] ?? t('common.loading')}</span>
          </div>
          <div className="row">
            {storage.data?.[folder] && <CopyPath path={storage.data[folder]} />}
            <button type="button" className="btn-icon" title={t('settings.openFolder', { name: t('settings.' + folder) })}
              aria-label={t('settings.openFolder', { name: t('settings.' + folder) })} disabled={busy || !storage.data}
              onClick={() => void run(() => api.openStorage(folder))}><FolderOpen size={18} /></button>
            <button type="button" className="btn-secondary small" disabled={busy}
              onClick={() => void choose(folder)}>{t('settings.chooseFolder')}</button>
            <button type="button" className="btn-link small" disabled={busy}
              onClick={() => void run(() => api.setStorage(folder, null))}>{t('settings.defaultFolder')}</button>
          </div>
        </div>
      ))}
      {error && <p className="danger" role="alert">{error}</p>}
      <div className="row">
        <span>{t('settings.storageText', { size: bytes(storage.data?.library_bytes ?? 0, lang) })}</span>
        <button type="button" className="btn-secondary small" disabled={busy} onClick={() => void run(api.cleanUp)}>
          {t('settings.cleanUp')}
        </button>
      </div>
    </section>
  )
}

function Diagnostics() {
  const { t } = useTranslation()
  const [copied, setCopied] = useState(false)
  const copy = async () => {
    const text = await api.diagnostics()
    await navigator.clipboard.writeText(text)
    setCopied(true)
    setTimeout(() => setCopied(false), 2000)
  }
  return (
    <button type="button" className="btn-secondary" onClick={() => void copy()}>
      {copied ? `✓ ${t('common.copied')}` : t('settings.copyDiag')}
    </button>
  )
}
