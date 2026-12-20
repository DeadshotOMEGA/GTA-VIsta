import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { api, toUiError, tr, type InstalledMod, type UiError } from '../api'
import { EmptyIcon, Loading, ModArt } from '../components/Visuals'
import { Download, FolderOpen, History, MoreHorizontal, Play, Trash2, Wrench } from 'lucide-react'
import { ErrorBox } from '../components/ErrorBox'
import { Toggle } from '../components/Toggle'
import { useFlow } from '../flow/context'
import { modStatus, useCatalog, useInstalled, useRefresh } from '../hooks/data'

export function MyMods({
  onOpen,
  onChooseAgain,
  onDiscover,
}: {
  onOpen: (key: string) => void
  onChooseAgain: () => void
  onDiscover: () => void
}) {
  const { t, i18n } = useTranslation()
  const installed = useInstalled()
  const catalog = useCatalog()
  const flow = useFlow()
  const refresh = useRefresh()
  const [menu, setMenu] = useState<string | null>(null)

  if (installed.isPending) return <Loading label={t('common.loading')} />
  if (installed.isError) return <ErrorBox error={toUiError(installed.error)} action={() => void installed.refetch()} />
  const data = installed.data
  if (!data) return null

  if (data.repair.roots_missing) {
    return (
      <div className="page">
        <ErrorBox error={{ kind: 'folder_missing', detail: data.mods_dir }} action={onChooseAgain} actionLabel={t('mymods.chooseAgain')} />
      </div>
    )
  }

  const mods = Object.values(data.state.mods).sort((a, b) => Number(a.kind === 'framework') - Number(b.kind === 'framework') || a.name.localeCompare(b.name))
  const catalogMod = (m: InstalledMod) => catalog.data?.mods.find((c) => c.key === m.key)
  const updatable = mods.filter((m) => {
    const c = catalogMod(m)
    return c && modStatus(c, data) === 'update'
  })
  const problems = data.repair.problems
  // One mod that can't be updated doesn't stop the others; "Try again" only retries the ones that failed.
  const updateAll = () => {
    let left = updatable.map((m) => ({ key: m.key, name: m.name }))
    flow.run(t('common.loading'), async () => {
      const failed: { key: string; name: string; error: UiError }[] = []
      for (const m of left) {
        try {
          await api.updateMod(m.key)
        } catch (e) {
          failed.push({ ...m, error: toUiError(e) })
        }
      }
      left = failed
      if (failed.length > 0) {
        throw { kind: failed[0].error.kind, detail: failed.map((f) => `${f.name}: ${f.error.detail}`).join('\n') } satisfies UiError
      }
    }, t('common.done'))
  }

  return (
    <div className="page my-mods">
      <header className="page-head">
        <div>
          <span className="eyebrow">{data.build_name}</span>
          <h1>{t('mymods.title')}</h1>
        </div>
        <div className="row">
          <button type="button" className="btn-secondary" onClick={() => void api.openModsFolder()}>
            <FolderOpen size={16} />
            {t('mymods.showFolder')}
          </button>
          {updatable.length > 0 && (
            <button type="button" className="btn-primary" onClick={updateAll}>
              <Download size={16} />
              {t('mymods.updateAll')} ({updatable.length})
            </button>
          )}
        </div>
      </header>

      {mods.length + data.foreign.length > 0 && (
        <div className="stat-row">
          <div className="stat">
            <b>{mods.length + data.foreign.length}</b>
            <span>{t('mymods.stats_total')}</span>
          </div>
          <div className="stat">
            <b>{mods.filter((m) => m.enabled).length + data.foreign.filter((f) => f.enabled).length}</b>
            <span>{t('mymods.stats_on')}</span>
          </div>
          <div className="stat">
            <b>{updatable.length}</b>
            <span>{t('mymods.stats_updates')}</span>
          </div>
        </div>
      )}

      {data.state.safe_mode && (
        <div className="banner info" role="status">
          <span>{t('mymods.safeModeBanner')}</span>
          <button type="button" className="btn-primary" onClick={() => flow.run(t('common.loading'), () => api.safeMode(false))}>
            {t('mymods.safeModeOn')}
          </button>
        </div>
      )}

      {problems.length > 0 && (
        <div className="banner warn" role="alert">
          <div>
            <strong>{t('mymods.problemsTitle')}</strong>
            <ul>
              {problems.slice(0, 5).map((p) => (
                <li key={p.path}>
                  {p.name}: <span className="path">{p.path}</span>
                </li>
              ))}
            </ul>
          </div>
          <button
            type="button"
            className="btn-primary"
            onClick={() =>
              flow.run(t('common.loading'), async () => {
                for (const key of new Set(problems.map((p) => p.key))) await api.fix(key)
              }, t('common.done'))
            }
          >
            <Wrench size={16} />
            {t('mymods.repair')}
          </button>
        </div>
      )}

      {mods.length + data.foreign.length === 0 ? (
        <div className="empty">
          <EmptyIcon />
          <p>{t('mymods.empty')}</p>
          <button type="button" className="btn-primary" onClick={onDiscover}>
            {t('nav.discover')}
          </button>
        </div>
      ) : (
        <ul className="mod-list">
          {mods.map((m) => {
            const c = catalogMod(m)
            const hasUpdate = c && modStatus(c, data) === 'update'
            return (
              <li key={m.key} className={m.enabled ? 'mod-row' : 'mod-row off'}>
                <div className="row-thumb">
                  {c?.entry.images[0] ? <img src={c.entry.images[0]} alt="" className="card-img" /> : <ModArt name={m.name} />}
                </div>
                <button type="button" className="mod-row-main" onClick={() => c && onOpen(m.key)} disabled={!c}>
                  <strong>{m.name}</strong>
                  <span className="muted small">
                    {m.version}
                    {data.state.pinned?.includes(m.key) && ` · ${t('mymods.kept')}`}
                    {m.kind === 'framework' && ` · ${t('discover.helper')}`}
                    {m.host && ` · ${t('mymods.runsOn', { host: data.state.mods[m.host.key]?.name ?? m.host.key })}`}
                    {!m.enabled && m.off_for && ` · ${t('mymods.offFor', { host: data.state.mods[m.off_for]?.name ?? m.off_for })}`}
                    {m.source !== 'official' && ` · ${t('mymods.fromSource', { source: c?.source_name ?? m.source })}`}
                  </span>
                </button>
                {hasUpdate && (
                  <button type="button" className="btn-primary small" onClick={() => flow.update(m.key, m.name)}>
                    {t('discover.update')}
                  </button>
                )}
                {m.enabled &&
                  (m.programs ?? []).map((p, i) => (
                    <button
                      key={p.path}
                      type="button"
                      className="btn-secondary small"
                      title={tr(p.label, i18n.language)}
                      onClick={() => flow.run(t('common.loading'), () => api.launchProgram(m.key, i))}
                    >
                      <Play size={14} />
                      {tr(p.label, i18n.language)}
                    </button>
                  ))}
                {m.installer ? (
                  <span className="muted small" title={t('mod.ownInstaller')}>
                    {t('mymods.ownInstaller')}
                  </span>
                ) : (
                  <Toggle checked={m.enabled} label={m.name} onChange={(on) => flow.setEnabled(m.key, m.name, on)} />
                )}
                <div className="menu-wrap">
                  <button type="button" className="btn-icon" aria-label={t('mymods.menu')} aria-expanded={menu === m.key} onClick={() => setMenu(menu === m.key ? null : m.key)}>
                    <MoreHorizontal size={18} />
                  </button>
                  {menu === m.key && (
                    <div className="menu" role="menu" onMouseLeave={() => setMenu(null)}>
                      <button type="button" role="menuitem" onClick={() => (setMenu(null), flow.restorePrevious(m.key, m.name))}>
                        <History size={15} />
                        {t('mymods.restorePrevious')}
                      </button>
                      <button type="button" role="menuitem" onClick={() => (setMenu(null), void api.openModsFolder())}>
                        <FolderOpen size={15} />
                        {t('mymods.showFolder')}
                      </button>
                      <button type="button" role="menuitem" className="danger" onClick={() => (setMenu(null), flow.remove(m.key, m.name))}>
                        <Trash2 size={15} />
                        {t('mod.remove')}
                      </button>
                    </div>
                  )}
                </div>
              </li>
            )
          })}
        </ul>
      )}

      {data.foreign.length > 0 && (
        <section className="manual">
          <h2>{t('mymods.manual')}</h2>
          <p className="muted">{t('mymods.manualHelp')}</p>
          {(() => {
            // While a mod runs ViceHook mods on its own copy (VISE), ViceHook is off and no longer loads
            // plugins placed by hand in the mods folder.
            // The same for the game's own copy (VIctory Bogdy's ViceHook.dll).
            const host = Object.values(data.state.mods).find((m) => m.off_for && !m.enabled)
            const own = data.foreign.find((f) => f.off_for)
            const by = host?.off_for ? data.state.mods[host.off_for]?.name : own?.off_for
            const helper = host?.name ?? own?.name.replace(/\.dll$/i, '')
            const loose = data.foreign.filter((f) => f.enabled && /^\{mods\}\/[^/]+\.asi$/i.test(f.path))
            return by && helper && loose.length > 0 ? (
              <p className="note">{t('dialogs.hostLoose', { host: by, helper, files: loose.map((f) => f.name).join(', ') })}</p>
            ) : null
          })()}
          <ul className="mod-list">
            {data.foreign.map((f) => (
              <li key={f.path} className={f.enabled ? 'mod-row' : 'mod-row off'}>
                
                <div className="mod-row-main static">
                  <strong>{f.name}</strong>
                  <span className="path">
                    {f.path}
                    {f.off_for ? ` · ${t('mymods.offFor', { host: f.off_for })}` : ''}
                  </span>
                </div>
                <Toggle
                  checked={f.enabled}
                  label={f.name}
                  onChange={(on) => {
                    const host = on && f.off_for ? Object.values(data.state.mods).find((m) => m.name === f.off_for) : undefined
                    if (host) return flow.ownOffFor(f.name, host.key, host.name)
                    void api
                      .setForeignEnabled(f.path, on)
                      .then(() => refresh())
                      .catch((e) => flow.run('', () => Promise.reject(e)))
                  }}
                />
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  )
}
