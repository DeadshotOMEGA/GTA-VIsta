import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useQueryClient } from '@tanstack/react-query'
import { ChevronRight, Compass, Gamepad2, Layers, ListChecks, Play, Search, Settings as SettingsIcon, ShieldOff } from 'lucide-react'
import { api, toUiError } from './api'
import { Loading } from './components/Visuals'
import { ErrorBox } from './components/ErrorBox'
import { Dialog } from './components/Dialog'
import { TitleBar } from './components/TitleBar'
import { ModLists } from './components/ModLists'
import { FlowProvider } from './flow/Flow'
import { useFlow } from './flow/context'
import { listen } from '@tauri-apps/api/event'
import { canManageGame } from './availability'
import { parseLink } from './links'
import { keys, modStatus, useBoot, useCatalog, useInstalled } from './hooks/data'
import { resolveLanguage, setLanguage } from './i18n'
import { Discover } from './screens/Discover'
import { ModPage } from './screens/ModPage'
import { MyMods } from './screens/MyMods'
import { Settings, Sources } from './screens/Settings'
import { Wizard } from './screens/Wizard'

type Tab = 'discover' | 'mymods' | 'lists' | 'settings'
type View = { name: Tab } | { name: 'mod'; key: string; from: 'discover' | 'mymods' } | { name: 'addgame' }

export default function App() {
  const { t } = useTranslation()
  const boot = useBoot()

  useEffect(() => {
    if (!boot.data) return
    setLanguage(resolveLanguage(boot.data.language))
    document.documentElement.dataset.theme = boot.data.theme === 'light' ? 'light' : 'dark'
  }, [boot.data])

  let body
  if (boot.isPending) body = <Loading label={t('common.loading')} />
  else if (boot.isError) body = <ErrorBox error={toUiError(boot.error)} action={() => void boot.refetch()} />
  else
    return (
      <FlowProvider>
        <Shell />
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
  const { t } = useTranslation()
  const boot = useBoot().data!
  const installed = useInstalled()
  const qc = useQueryClient()
  const flow = useFlow()
  const [view, setView] = useState<View>({ name: 'discover' })
  const [query, setQuery] = useState('')
  const [notice, setNotice] = useState<string | null>(null)
  const [importText, setImportText] = useState<string | null>(null)

  const [addingSource, setAddingSource] = useState(false)
  const searchField = useRef<HTMLInputElement>(null)
  const returnView = useRef<View>({ name: 'discover' })

  useEffect(() => {
    const focusSearch = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.key.toLowerCase() === 'k' && searchField.current && !document.querySelector('dialog[open]')) {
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
        else if (l.kind === 'mod') setView({ name: 'mod', key: l.id, from: 'discover' })
        else {
          setImportText(l.text)
          setView({ name: 'lists' })
        }
      }
    }
    void api.takeLinks().then(handle)
    const un = listen('links', () => void api.takeLinks().then(handle))
    return () => void un.then((f) => f())
  }, [t])

  const nav = (name: Tab) => {
    setQuery('')
    setImportText(null)
    setView({ name })
  }
  const addGame = () => {
    returnView.current = view
    setView({ name: 'addgame' })
  }
  const tab = view.name === 'mod' ? view.from : view.name
  const mods = Object.values(installed.data?.state.mods ?? {})
  const catalog = useCatalog()
  const updates = (catalog.data?.mods ?? []).filter((m) => modStatus(m, installed.data) === 'update').length
  // Files placed by hand (e.g. a mod you are making yourself) count as well.
  const onCount = mods.filter((m) => m.enabled).length + (installed.data?.foreign ?? []).filter((f) => f.enabled).length
  const safe = !!installed.data?.state.safe_mode

  const playable = canManageGame(installed) && !!installed.data?.can_play

  const startGame = async () => {
    const started = await api.play()
    setNotice(started ? t('dialogs.playStarted') : t('dialogs.playUnknown'))
  }
  const play = (withoutMods: boolean) =>
    flow.run(t('common.loading'), async () => {
      if (withoutMods) await api.safeMode(true)
      await startGame()
    })

  const switchGame = (id: string) =>
    void api.setActive(id).then((b) => {
      qc.setQueryData(keys.boot, b)
      void qc.invalidateQueries({ queryKey: keys.installed })
      void qc.invalidateQueries({ queryKey: keys.catalog })
    }).catch((e) => flow.run('', () => Promise.reject(e)))

  const search = (
    <label className="search-wrap">
      <Search size={17} />
      <input
        ref={searchField}
        type="search"
        className="search"
        placeholder={t('discover.search')}
        aria-label={t('discover.search')}
        value={query}
        onChange={(e) => {
          setQuery(e.target.value)
          if (view.name !== 'discover') setView({ name: 'discover' })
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
    { id: 'mymods', icon: Layers, count: mods.length || undefined, updates: updates || undefined },
    { id: 'lists', icon: ListChecks },
  ]

  const needsGame = (section: 'mymods' | 'lists') => (
    <div className="page">
      <h1>{t(`nav.${section}`)}</h1>
      <section className="empty">
        <div className="state-icon accent"><Gamepad2 size={30} /></div>
        <h2>{t('nav.noGame')}</h2>
        <p>{t(section === 'mymods' ? 'mymods.addFirst' : 'lists.addFirst')}</p>
        <button type="button" className="btn-primary" onClick={addGame}>{t('settings.addGame')}</button>
      </section>
    </div>
  )

  return (
    <div className="app">
      <TitleBar>{search}</TitleBar>
      <div className="shell">
        <nav className="sidebar" aria-label="GTA VIsta">
          <div className="nav-label">{t('nav.menu')}</div>
          <ul>
            {items.map(({ id, icon: Icon, count, updates }) => (
              <li key={id}>
                <button
                  type="button"
                  className={tab === id ? 'nav-item on' : 'nav-item'}
                  aria-current={tab === id ? 'page' : undefined}
                  onClick={() => nav(id)}
                >
                  <Icon size={18} />
                  {t(`nav.${id}`)}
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
            <div className="game-card">
              <span className="eyebrow">{t('nav.game')}</span>
              <select className="select" value={boot.active ?? ''} onChange={(e) => switchGame(e.target.value)} aria-label={t('nav.game')}>
                {boot.installs.map((i) => (
                  <option key={i.id} value={i.id}>
                    {i.label}
                  </option>
                ))}
              </select>
              <div className="game-meta">
                <span className={safe ? 'status-dot off' : 'status-dot'} />
                {safe ? t('mymods.safeModeBanner') : t('nav.modsOn', { count: onCount })}
              </div>
              <button type="button" className="btn-play" onClick={() => play(false)} disabled={!playable} title={!playable ? t('dialogs.playUnknown') : undefined}>
                <Play size={18} fill="currentColor" />
                {t('nav.play')}
              </button>
              <button type="button" className="btn-link small play-alt" disabled={!playable} onClick={() => play(true)}>
                <ShieldOff size={14} />
                {t('nav.playWithoutMods')}
              </button>
            </div>
          ) : (
            <button type="button" className="setup-game" onClick={addGame}>
              <Gamepad2 size={21} />
              {t('nav.noGame')}
              <ChevronRight size={16} />
            </button>
          )}
          <div className="sidebar-footer">
            <button type="button" className={tab === 'settings' ? 'nav-item on' : 'nav-item'}
              aria-current={tab === 'settings' ? 'page' : undefined} onClick={() => nav('settings')}>
              <SettingsIcon size={18} />{t('nav.settings')}
            </button>
            <span className="version">v{boot.version}</span>
          </div>
        </nav>
        <main className="content" key={view.name}>
          {installed.isError && (
            <ErrorBox error={toUiError(installed.error)} action={() => void installed.refetch()} compact />
          )}
          {view.name === 'discover' && (
            <Discover query={query} onAddGame={addGame} onAddSource={() => setAddingSource(true)} onClear={() => setQuery('')} onOpen={(key) => setView({ name: 'mod', key, from: 'discover' })} />
          )}
          {view.name === 'mymods' && (!boot.active ? needsGame('mymods') : !installed.isError && (
            <MyMods
              onOpen={(key) => setView({ name: 'mod', key, from: 'mymods' })}
              onChooseAgain={addGame}
              onDiscover={() => nav('discover')}
            />
          ))}
          {view.name === 'lists' && (!boot.active ? needsGame('lists') : !installed.isError && (
            <div className="page">
              <header className="page-head">
                <div>
                  <span className="eyebrow">{installed.data?.build_name}</span>
                  <h1>{t('nav.lists')}</h1>
                </div>
              </header>
              {installed.data?.repair.roots_missing
                ? <ErrorBox error={{ kind: 'folder_missing', detail: installed.data.mods_dir }} action={addGame} actionLabel={t('mymods.chooseAgain')} />
                : installed.data && <ModLists key={boot.active} importText={importText} onImportShown={() => setImportText(null)} />}
            </div>
          ))}
          {view.name === 'mod' && <ModPage key={view.key} modKey={view.key} onAddGame={addGame} onBack={() => setView({ name: view.from })} />}
          {view.name === 'settings' && <Settings boot={boot} onAddGame={addGame} />}
        </main>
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
