import { OpenLauncher } from './components/GameLocations'
import './styles/recovery.css'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useQueryClient } from '@tanstack/react-query'
import { ChevronRight, Compass, Keyboard, Boxes, Gamepad2, Layers, PackageSearch, Play, Search, Settings as SettingsIcon, ShieldOff } from 'lucide-react'
import { api, toUiError, type Boot } from './api'
import { Loading } from './components/Visuals'
import { ErrorBox } from './components/ErrorBox'
import { Dialog } from './components/Dialog'
import { TitleBar } from './components/TitleBar'
import { useDownloads } from './hooks/downloads'
import { DownloadFeedback } from './components/DownloadAction'
import { ProjectDrawer, type Selection, type Section } from './components/ProjectDrawer'
import './preview.css'
import { InstallationBanner, InstallationProvider } from './components/Installation'
import { LargeStageProvider } from './components/LargeStage'
import { useInstallation } from './hooks/useInstallation'
import { FlowProvider } from './flow/Flow'
import { useFlow } from './flow/context'
import { listen } from '@tauri-apps/api/event'
import { canManageGame } from './availability'
import { parseLink } from './links'
import { useNetworkScheduler } from './hooks/refresh'
import { keys, modStatus, useBindings, useBoot, useCatalog, useFrameworks, useInstalled } from './hooks/data'
import { Frameworks } from './screens/Frameworks'
import { Discover } from './screens/Discover'
import { Manage } from './screens/Manage'
import { KeyBindings, BindingDrawer } from './screens/KeyBindings'
import { MyMods } from './screens/MyMods'
import { Settings, Sources } from './screens/Settings'
import { Wizard } from './screens/Wizard'

type Tab = 'discover' | 'frameworks' | 'manage' | 'mymods' | 'bindings' | 'settings'
type View = { name: Tab; focus?: string } | { name: 'addgame' }

export default function App() {
  const { t } = useTranslation()
  const boot = useBoot()

  useEffect(() => {
    if (!boot.data) return
    document.documentElement.dataset.theme = boot.data.theme === 'light' ? 'light' : 'dark'
  }, [boot.data])

  let body
  if (boot.isPending) body = <Loading label={t('common.loading')} />
  else if (boot.isError) body = <ErrorBox error={toUiError(boot.error)} action={() => void boot.refetch()} />
  else
    return (
      <FlowProvider>
        <InstallationProvider installId={boot.data?.active}>
          <LargeStageProvider>
            <Shell />
          </LargeStageProvider>
        </InstallationProvider>
      </FlowProvider>
    )
  return (
    <div className="app">
      <TitleBar />
      {body}
    </div>
  )
}

function Shell() {
  const { locked } = useInstallation()
  const { t, i18n } = useTranslation()
  const boot = useBoot().data!
  const installed = useInstalled()
  const report = useFrameworks()
  const bindings = useBindings(report)
  const unresolved = bindings.data?.unresolved ?? 0
  const issues = report.isError ? [] : [...new Map(report.data?.issues.map(i => [i.id, i])).values()].filter(i => i.severity !== 'info')
  const hasErrors = issues.some(i => i.severity === 'error')
  const qc = useQueryClient()
  const flow = useFlow()
  const [view, setView] = useState<View>({ name: 'discover' })
  const [query, setQuery] = useState('')
  const [notice, setNotice] = useState<string | null>(null)
  const downloads = useDownloads(canManageGame(installed) ? installed.data : null)
  const collapsed = !!boot.sidebar_collapsed
  const [drawer, setDrawer] = useState<Selection | null>(null)
  const [wide, setWide] = useState(false)
  const [width, setWidth] = useState(window.innerWidth)
  const overlay = wide || width - (collapsed ? 60 : 230) < 1040
  const origin = useRef<HTMLElement | null>(null)
  const content = useRef<HTMLElement | null>(null)
  const previous = useRef<{ top: number; left: number } | null>(null)
  const openProject = (key: string, section?: Section) => {
    const opener = document.activeElement
    if (!drawer && content.current) previous.current = { top: content.current.scrollTop, left: content.current.scrollLeft }
    if (opener instanceof HTMLElement && content.current?.contains(opener)) origin.current = opener
    setDrawer({ key, section })
  }
  const close = () => {
    setDrawer(null)
    setWide(false)
    requestAnimationFrame(() => {
      const el = origin.current
      const target = el?.isConnected ? el : content.current
      target?.focus({ preventScroll: true })
      origin.current = null
    })
  }
  useEffect(() => {
    const resize = () => setWidth(window.innerWidth)
    window.addEventListener('resize', resize)
    return () => window.removeEventListener('resize', resize)
  }, [])
  const [drawerGame, setDrawerGame] = useState(boot.active)
  if (drawerGame !== boot.active) {
    setDrawerGame(boot.active)
    if (view.name === 'bindings') setQuery('')
    setDrawer(null)
    setWide(false)
  }
  useLayoutEffect(() => {
    const main = content.current
    if (!main) return
    if (drawer && !previous.current) previous.current = { top: main.scrollTop, left: main.scrollLeft }
    if (!drawer && previous.current) {
      main.scrollTo(previous.current)
      previous.current = null
    }
  }, [drawer])
  if (view.name === 'bindings' && drawer && drawerGame === boot.active && !bindings.busy &&
      (bindings.error || (bindings.data && !bindings.data.actions.some(a => a.id === drawer.key || a.stable === drawer.key)))) {
    setDrawer(null)
    setWide(false)
    setNotice(t(bindings.error ? 'bindings.failed' : 'bindings.gone'))
  }
  const toggleRail = () => void api.setPrefs({ sidebar_collapsed: !collapsed })
    .then(b => qc.setQueryData<Boot>(keys.boot, old => old && { ...old, sidebar_collapsed: b.sidebar_collapsed }))
    .catch(e => setNotice(toUiError(e).detail))

  const [addingSource, setAddingSource] = useState(false)
  const searchField = useRef<HTMLInputElement>(null)
  const returnView = useRef<View>({ name: 'discover' })

  useEffect(() => {
    const focusSearch = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.key.toLowerCase() === 'k' && searchField.current && !document.querySelector('dialog:modal')) {
        e.preventDefault()
        searchField.current.focus()
        searchField.current.select()
      }
    }
    window.addEventListener('keydown', focusSearch)
    return () => window.removeEventListener('keydown', focusSearch)
  }, [])

  useEffect(() => {
    const handle = (links: string[]) => {
      for (const raw of links) {
        const l = parseLink(raw)
        if (!l) setNotice(t('links.bad'))
        else if (l.kind === 'mod') {
          setView({ name: 'discover' })
          setWide(false)
          origin.current = null
          setDrawer({ key: l.id })
        }
      }
    }
    void api.takeLinks().then(handle)
    const un = listen('links', () => void api.takeLinks().then(handle))
    return () => void un.then((f) => f())
  }, [t])

  const nav = (name: Tab, focus?: string) => {
    previous.current = null
    origin.current = null
    setQuery('')
    setDrawer(null)
    setWide(false)
    setView({ name, focus })
  }
  const addGame = () => {
    setDrawer(null)
    setWide(false)
    returnView.current = view
    setView({ name: 'addgame' })
  }
  const tab = view.name
  const mods = Object.values(installed.data?.state.mods ?? {})
  const catalog = useCatalog()
  useNetworkScheduler(catalog.data)
  useEffect(() => {
    function showUsage() {
      setAddingSource(false)
      setDrawer(null)
      setWide(false)
      setQuery('')
      setView({ name: 'settings', focus: 'api-usage' })
      requestAnimationFrame(() => {
        const section = document.getElementById('api-usage')
        section?.scrollIntoView({ block: 'center' })
        section?.focus({ preventScroll: true })
      })
    }
    window.addEventListener('show-api-usage', showUsage)
    return () => window.removeEventListener('show-api-usage', showUsage)
  }, [])
  const updates = (catalog.data?.mods ?? []).filter((m) => modStatus(m, installed.data) === 'update').length
  // Files placed by hand (e.g. a mod you are making yourself) count as well.
  const snapshot = report.data?.inventory
  const issueCount = issues.length + (snapshot?.conflicts.filter(c => !c.reviewed).length ?? 0)
  const onCount = snapshot ? snapshot.files.filter(f => f.eligible).length : mods.filter((m) => m.enabled).length + (installed.data?.foreign ?? []).filter((f) => f.enabled).length
  const safe = !!installed.data?.state.safe_mode

  const playable = canManageGame(installed) && !!installed.data?.can_play

  const startGame = async (normal: boolean) => {
    const result = await api.play(normal)
    const [started, issues] = Array.isArray(result) ? result : [result, []]
    if (issues.length) {
      setNotice((i18n.language === 'nl' ? 'Spel aangevraagd. Controleer de apps' : 'Game requested. Check companion apps') + ' · ' + issues.join(', '))
      return
    }
    setNotice(started ? t('dialogs.playStarted') : t('dialogs.playUnknown'))
  }
  const play = (withoutMods: boolean) =>
    flow.run(t('common.loading'), async () => {
      if (withoutMods) await api.safeMode(true)
      await startGame(!withoutMods && !safe)
    })

  const switchGame = (id: string) =>
    void api.setActive(id).then((b) => {
      qc.setQueryData(keys.boot, b)
      if (view.name === 'frameworks' || view.name === 'manage') nav(view.name)
      void qc.invalidateQueries({ queryKey: keys.frameworks })
      void qc.invalidateQueries({ queryKey: keys.installed })
      void qc.invalidateQueries({ queryKey: keys.catalog })
    }).catch((e) => flow.run('', () => Promise.reject(e)))

  const searchLabel = t(tab === 'bindings' ? 'bindings.search' : tab === 'frameworks' ? 'frameworks.search' : tab === 'manage' ? 'manage.search' : 'discover.search')
  const search = (
    <label className="search-wrap">
      <Search size={17} />
      <input
        ref={searchField}
        type="search"
        className="search"
        placeholder={searchLabel}
        aria-label={searchLabel}
        value={query}
        onChange={(e) => {
          setQuery(e.target.value)
          if (view.name !== 'discover' && view.name !== 'manage' && view.name !== 'frameworks' && view.name !== 'bindings') {
            setDrawer(null)
            setView({ name: 'discover' })
          }
        }}
      />
      {!query && <kbd>Ctrl K</kbd>}
    </label>
  )

  if (view.name === 'addgame') {
    return (
      <div className="app">
        <TitleBar />
        <Wizard
          boot={boot}
          onDone={() => {
            void qc.invalidateQueries({ queryKey: keys.boot })
            setView(returnView.current)
          }}
        />
      </div>
    )
  }

  const items: { id: Tab; icon: typeof Compass; count?: number; updates?: number }[] = [
    { id: 'discover', icon: Compass },
    { id: 'frameworks', icon: Boxes },
    { id: 'manage', icon: PackageSearch },
    { id: 'mymods', icon: Layers, count: (snapshot?.files.length ?? mods.length) || undefined, updates: updates || undefined },
    { id: 'bindings', icon: Keyboard },
  ]

  const needsGame = (section: 'mymods' | 'bindings') => (
    <div className="page">
      <h1>{t(`nav.${section}`)}</h1>
      <section className="empty">
        <div className="state-icon accent"><Gamepad2 size={30} /></div>
        <h2>{t('nav.noGame')}</h2>
        <p>{t(`${section}.addFirst`)}</p>
        <button type="button" className="btn-primary" onClick={addGame}>{t('settings.addGame')}</button>
      </section>
    </div>
  )

  return (
    <div className={collapsed ? 'app collapsed' : 'app'}>
      <TitleBar collapsed={collapsed} onCollapse={toggleRail}>{search}</TitleBar>
      <DownloadFeedback notice={downloads.notice} onClose={downloads.close} />
      <div className={drawer && !overlay ? 'shell docked' : 'shell'}>
        <nav className="sidebar" aria-label="GTA VIsta">
          <div className="nav-label">{t('nav.menu')}</div>
          <ul>
            {items.map(({ id, icon: Icon, count, updates }) => (
              <li key={id}>
                <button
                  type="button"
                  className={tab === id ? 'nav-item on' : 'nav-item'}
                  aria-current={tab === id ? 'page' : undefined}
                  title={t(id === 'frameworks' ? 'frameworks.label' : 'nav.' + id)}
                  aria-label={t(id === 'frameworks' ? 'frameworks.label' : 'nav.' + id)}
                  onClick={() => nav(id)}
                >
                  <Icon size={18} />
                  <span className="nav-text">{t(id === 'frameworks' ? 'frameworks.label' : 'nav.' + id)}</span>
                  {id === 'bindings' && unresolved > 0 && (
                    <span className="nav-count issues" role="status" title={t('bindings.badge', { count: unresolved })}
                      aria-label={t('bindings.badge', { count: unresolved })}>{unresolved}</span>
                  )}
                  {id === 'frameworks' && issueCount > 0 && (
                    <span className={'nav-count issues' + (hasErrors ? ' error' : '')} role="status"
                      title={t('frameworks.issueCount', { count: issueCount })}
                      aria-label={t(hasErrors ? 'deps.errorCount' : 'frameworks.issueCount', { count: issueCount })}>
                      {issueCount}
                    </span>
                  )}
                  {updates !== undefined ? (
                    <span className="nav-count update" title={t('mymods.updatesWaiting', { count: updates })}>
                      ↑{updates}
                    </span>
                  ) : (
                    count !== undefined && <span className="nav-count">{count}</span>
                  )}
                </button>
              </li>
            ))}
          </ul>

          {boot.active ? (
            <>
            {collapsed && <div className="rail-game">
              <button type="button" className="nav-item" popoverTarget="game-switcher" aria-label={t('nav.game')} title={t('nav.game')}><Gamepad2 size={19} /></button>
              <button type="button" className="nav-item on" popoverTarget="game-switcher" aria-label={t('nav.play')} title={t('nav.play')}><Play size={17} /></button>
            </div>}
            <div key={String(collapsed)} className="game-card" id="game-switcher" popover={collapsed ? 'auto' : undefined}>
              <span className="eyebrow">{t('nav.game')}</span>
              <select className="select" disabled={locked} value={boot.active ?? ''} onChange={(e) => switchGame(e.target.value)} aria-label={t('nav.game')}>
                {boot.installs.map((i) => (
                  <option key={i.id} value={i.id}>
                    {i.label}
                  </option>
                ))}
              </select>
              <div className="game-meta">
                <span className={safe ? 'status-dot off' : 'status-dot'} />
                {safe ? t('mymods.safeModeBanner') : t(snapshot ? 'preview.eligible' : 'nav.modsOn', { count: onCount })}
              </div>
              {boot.preview_22 && boot.active && <OpenLauncher key={boot.active} installId={boot.active} locate={() => {
                if (collapsed) document.getElementById('game-switcher')?.hidePopover()
                nav('settings')
                requestAnimationFrame(() => document.getElementById('game-locations')?.scrollIntoView())
              }} />}
              <button type="button" className="btn-play" onClick={() => play(false)} disabled={!playable} title={!playable ? t('dialogs.playUnknown') : undefined}>
                <Play size={18} fill="currentColor" />
                {t('nav.play')}
              </button>
              <button type="button" className="btn-link small play-alt" disabled={!playable} onClick={() => play(true)}>
                <ShieldOff size={14} />
                {t('nav.playWithoutMods')}
              </button>
            </div>
            </>
          ) : (
            <button type="button" title={t('settings.addGame')} aria-label={t('settings.addGame')} className="setup-game" onClick={addGame}>
              <Gamepad2 size={21} />
              {!collapsed && <>{t('nav.noGame')}<ChevronRight size={16} /></>}
            </button>
          )}
          <div className="sidebar-footer">
            <button type="button" className={tab === 'settings' ? 'nav-item on' : 'nav-item'}
              title={t('nav.settings') + ' · v' + boot.version} aria-label={t('nav.settings') + (collapsed ? ' · v' + boot.version : '')}
              aria-current={tab === 'settings' ? 'page' : undefined} onClick={() => nav('settings')}>
              <SettingsIcon size={18} /><span className="nav-text">{t('nav.settings')}</span>
            </button>
            <span className="version">v{boot.version}</span>
          </div>
        </nav>
        <main ref={content} tabIndex={-1} className="content" key={view.name}>
          <InstallationBanner />
          {view.name !== 'settings' && boot.vodka_release && boot.installs.some(i => i.id === boot.active && i.build_id === 'vodka' && i.exe.toLowerCase() !== boot.vodka_release!.exe.toLowerCase()) &&
            <div className="banner warn"><span>{i18n.language === 'nl' ? 'Americas Launcher gebruikt een andere VODKA-map.' : 'Americas Launcher is using a different VODKA folder.'}</span>
            <button type="button" className="btn-link" onClick={() => nav('settings')}>{t('nav.settings')}</button></div>}
          {installed.isError && (
            <ErrorBox error={toUiError(installed.error)} action={() => void installed.refetch()} compact />
          )}
          {view.name === 'discover' && (
            <Discover downloads={downloads} query={query} onAddGame={addGame} onAddSource={() => setAddingSource(true)} onClear={() => setQuery('')} onOpen={openProject} />
          )}
          {view.name === 'frameworks' && (
            <Frameworks downloads={downloads} key={boot.active} installId={boot.active} query={query} focusId={view.focus}
              onClear={() => setQuery('')} onAddGame={addGame} onManage={path => nav('manage', path)} />
          )}
          {view.name === 'manage' && (
            <Manage downloads={downloads} key={boot.active + (report.data?.fingerprint ?? '')} focusPath={view.focus} onFramework={id => nav('frameworks', id)} installId={boot.active} query={query} onClear={() => setQuery('')} onAddGame={addGame}
              onOpen={openProject} />
          )}
          {view.name === 'mymods' && (!boot.active ? needsGame('mymods') : !installed.isError && (
            <MyMods
              onFramework={id => nav('frameworks', id)}
              onOpen={openProject}
              onChooseAgain={addGame}
              onDiscover={() => nav('discover')}
            />
          ))}
          {view.name === 'bindings' && (!boot.active ? needsGame('bindings') :
            <KeyBindings key={boot.active} scan={bindings} query={query} onClear={() => setQuery('')} onOpen={openProject} />)}
          {view.name === 'settings' && <Settings boot={boot} onAddGame={addGame} onOpen={key => openProject(key, 'guide')} frameworks={() => nav('frameworks')} />}
        </main>
        {drawer && tab === 'bindings' && bindings.data && <BindingDrawer scan={bindings} selection={drawer}
          overlay={overlay} wide={wide} onResize={() => setWide(!wide)} onClose={close} onOpen={key => setDrawer({ key })} />}
        {drawer && tab !== 'bindings' && <ProjectDrawer key={(boot.active ?? '') + (report.data?.fingerprint ?? '')} selection={drawer} downloads={downloads} overlay={overlay} wide={wide}
          onResize={() => setWide(!wide)} onClose={close} onFramework={id => nav('frameworks', id)} />}
      </div>
      {addingSource && (
        <Dialog open title={t('settings.addSource')} onClose={() => setAddingSource(false)} actions={
          <button type="button" className="btn-ghost" onClick={() => setAddingSource(false)}>{t('common.close')}</button>
        }>
          <Sources onAdded={() => setAddingSource(false)} />
        </Dialog>
      )}
      <Dialog
        open={!!notice}
        title={notice ?? ''}
        onClose={() => setNotice(null)}
        actions={
          <button type="button" className="btn-primary" onClick={() => setNotice(null)} autoFocus>
            {t('common.close')}
          </button>
        }
      />
    </div>
  )
}
