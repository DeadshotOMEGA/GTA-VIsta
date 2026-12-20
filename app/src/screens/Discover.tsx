import { useDeferredValue, useMemo, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { ArrowRight, CheckCircle2, CircleAlert, CloudOff, Download, Gamepad2, Plus, RefreshCw, Rss, ShieldCheck } from 'lucide-react'
import { latestVersion, toUiError, tr, type CatalogMod, type Installed } from '../api'
import { EmptyIcon, Loading, ModArt } from '../components/Visuals'
import { ErrorBox } from '../components/ErrorBox'
import { buildName, modFit, modStatus, popularity, unavailable, useBoot, useCatalog, useInstalled } from '../hooks/data'
import { PopularityLine } from '../components/Popularity'
import { catalogStatus, canManageGame } from '../availability'
import { useFlow } from '../flow/context'

const CATEGORIES = ['all', 'gameplay', 'characters', 'vehicles', 'music', 'camera', 'coop', 'menus', 'tools'] as const
type Sort = 'popular' | 'new' | 'updated'


interface DiscoverProps {
  query: string
  onOpen: (key: string) => void
  onAddGame: () => void
  onAddSource: () => void
  onClear: () => void
}

export function Discover({ query, onOpen, onAddGame, onAddSource, onClear }: DiscoverProps) {
  const { t, i18n } = useTranslation()
  const catalog = useCatalog()
  const installed = useInstalled()
  const active = useBoot().data?.active
  const flow = useFlow()
  const [cat, setCat] = useState<(typeof CATEGORIES)[number]>('all')
  const [sort, setSort] = useState<Sort>('popular')
  const [showAll, setShowAll] = useState(false)
  const q = useDeferredValue(query.trim().toLowerCase())
  const lang = i18n.language
  const buildId = installed.data?.build_id

  const { mods, hidden } = useMemo(() => {
    let hidden = 0
    const list = (catalog.data?.mods ?? []).filter((m) => {
      if (unavailable(modFit(m, buildId)) && !showAll) {
        hidden++
        return false
      }
      if (cat !== 'all' && !m.entry.category.includes(cat)) return false
      if (!q) return true
      return [m.entry.name, m.entry.author, tr(m.entry.summary, lang), ...m.entry.category].join(' ').toLowerCase().includes(q)
    })
    const released = (m: CatalogMod) => latestVersion(m.entry)?.released ?? ''
    const created = (m: CatalogMod) => m.entry.repo_created ?? m.entry.versions.map((v) => v.released).sort()[0] ?? ''
    const rank = (m: CatalogMod) => (unavailable(modFit(m, buildId)) ? 1 : 0)
    const sorted = list.sort((a, b) => {
      if (rank(a) !== rank(b)) return rank(a) - rank(b)
      if (sort === 'new') return created(b).localeCompare(created(a))
      if (sort === 'updated') return released(b).localeCompare(released(a))
      const trust = (m: CatalogMod) => (m.trust === 'checked' ? 0 : m.trust === 'signed' ? 1 : 2)
      return (
        popularity(b.entry).score - popularity(a.entry).score || trust(a) - trust(b) || a.entry.name.localeCompare(b.entry.name)
      )
    })
    return { mods: sorted, hidden }
  }, [catalog.data, q, cat, sort, lang, buildId, showAll])

  const retry = () => void catalog.refetch()
  const canManage = canManageGame(installed)
  const empty = !catalog.data?.mods.length
  const status = catalog.isPending ? 'loading' : !catalog.data ? 'unavailable' : catalogStatus(catalog.data)
  const noSource = status === 'unavailable'
  const StatusIcon = status === 'cached' ? CloudOff : status === 'verified' ? ShieldCheck : CircleAlert
  const build = buildName(catalog.data, buildId)
  // Featured: the most downloaded checked mod (not a helper) the player does not have yet.
  const featured =
    !q && cat === 'all'
      ? mods.find((m) => m.trust === 'checked' && m.entry.kind === 'mod' && !unavailable(modFit(m, buildId)) && modStatus(m, installed.data) === 'none') ??
        mods.find((m) => m.trust === 'checked' && m.entry.kind === 'mod' && !unavailable(modFit(m, buildId)))
      : undefined

  return (
    <div className="page discover-page">
      <header className="page-head">
        <h1>{t('nav.discover')}</h1>
        <div className="row">
          {status !== 'loading' && (
            <span className={`catalog-state ${status}`} role="status">
              <StatusIcon size={16} />
              {t(`discover.${status}`)}
            </span>
          )}
          <button type="button" className="btn-icon refresh" title={t('discover.refreshHelp')}
            aria-label={t('discover.refresh')} disabled={catalog.isFetching} onClick={retry}>
            <RefreshCw size={16} className={catalog.isFetching ? 'spin' : undefined} />
          </button>
        </div>
      </header>
      {catalog.isError && <ErrorBox error={toUiError(catalog.error)} action={retry} compact />}
      {catalog.data && catalog.data.problems.length > 0 && (
        <details className="banner warn">
          <summary>{t('errors.sources')}</summary>
          <ul>
            {catalog.data.problems.map((p) => (
              <li key={p.source_id}>
                <strong>{p.source_name}</strong>: {t(`errors.${p.kind}`, { defaultValue: t('errors.other') })}
              </li>
            ))}
          </ul>
        </details>
      )}

      {empty && (
        <section className="welcome">
          <div className="welcome-copy">
            <span className="eyebrow">{t('discover.welcome')}</span>
            <h2>GTA <em>VI</em>sta</h2>
            <p>{t(active ? 'discover.ready' : 'discover.start')}</p>
            <div className="row">
              {!active && (
                <button type="button" className="btn-primary" onClick={onAddGame}>
                  <Gamepad2 size={19} />{t('settings.addGame')}
                </button>
              )}
              <button type="button" className={active ? 'btn-primary' : 'btn-secondary'} onClick={onAddSource}>
                <Plus size={18} />{t('settings.addSource')}
              </button>
            </div>
          </div>
        </section>
      )}
      {!empty && !active && (
        <div className="banner info">
          {t('discover.noGame')}
          <button type="button" className="btn-secondary small" onClick={onAddGame}>
            <Gamepad2 size={16} />{t('settings.addGame')}
          </button>
        </div>
      )}
      {featured && (
        <section className="hero" aria-label={t('discover.featured')}>
          <div className="hero-art">
            {featured.entry.images[0] ? <img src={featured.entry.images[0]} alt="" /> : <ModArt name={featured.entry.name} />}
          </div>
          <div className="hero-body">
            <span className="eyebrow">{t('discover.featured')}</span>
            <h2>{featured.entry.name}</h2>
            <p>{tr(featured.entry.summary, lang)}</p>
            <TrustBadges mod={featured} buildId={buildId} build={build} />
            <div className="row">
              {canManage && modStatus(featured, installed.data) === 'none' && (
                <button type="button" className="btn-primary big" onClick={() => flow.install(featured)}>
                  <Download size={18} />
                  {t('discover.install')}
                </button>
              )}
              <button type="button" className="btn-secondary big" onClick={() => onOpen(featured.key)}>
                {t('discover.view')}
                <ArrowRight size={18} />
              </button>
            </div>
          </div>
        </section>
      )}

      {empty ? (
        <section className="catalog-empty">
          <div className="catalog-title">
            <h2>{t('discover.catalog')}</h2>
          </div>
          {catalog.isPending ? <Loading label={t('common.loading')} /> : (
            <div className="empty">
              {noSource ? <CloudOff size={34} /> : <EmptyIcon />}
              <h3>{t(noSource ? 'discover.unavailable' : 'discover.noMods')}</h3>
              <p>{t(noSource ? 'discover.retryHelp' : q ? 'discover.noSearch' : 'discover.noModsHelp')}</p>
              {noSource && <button type="button" className="btn-secondary small" onClick={retry}>{t('common.tryAgain')}</button>}
              {q && <button type="button" className="btn-link" onClick={onClear}>{t('discover.clear')}</button>}
            </div>
          )}
        </section>
      ) : (
        <>
          <div className="catalog-title">
            <h2>{q ? `“${query.trim()}”` : t('discover.allMods')}</h2>
            <button type="button" className="btn-secondary small" onClick={onAddSource}>
              <Rss size={16} />{t('settings.addSource')}
            </button>
            <select value={sort} onChange={(e) => setSort(e.target.value as Sort)} aria-label={t('discover.sort')} className="select">
              <option value="popular">{t('discover.sortPopular')}</option>
              <option value="new">{t('discover.sortNew')}</option>
              <option value="updated">{t('discover.sortUpdated')}</option>
            </select>
          </div>
          <div className="toolbar">
            <div className="chips" role="radiogroup" aria-label={t('discover.categories')}>
              {CATEGORIES.map((c) => (
                <button key={c} type="button" role="radio" aria-checked={cat === c} className={cat === c ? 'chip on' : 'chip'} onClick={() => setCat(c)}>
                  {t(`categories.${c}`)}
                </button>
              ))}
            </div>
          </div>
          {mods.length === 0 ? (
            <div className="empty">
              <EmptyIcon />
              <p>{t('discover.empty')}</p>
              <button type="button" className="btn-secondary" onClick={() => { onClear(); setCat('all') }}>{t('discover.clear')}</button>
            </div>
          ) : (
            <ul className="grid">
              {mods.map((m) => (
                <li key={m.key}>
                  <ModCard mod={m} installed={canManage ? installed.data : null} build={build} onOpen={() => onOpen(m.key)} />
                </li>
              ))}
            </ul>
          )}
          {(hidden > 0 || showAll) && (
            <div className="show-all">
              <button type="button" className="btn-ghost" onClick={() => setShowAll((s) => !s)}>
                {showAll ? t('discover.hideUnavailable', { build }) : t('discover.showUnavailable', { count: hidden, build })}
              </button>
            </div>
          )}
        </>
      )}
    </div>
  )
}

export function TrustBadges({ mod, buildId, build }: { mod: CatalogMod; buildId?: string; build: string }) {
  const { t } = useTranslation()
  const f = modFit(mod, buildId)
  return (
    <div className="badges">
      {f.fit === 'works' && <span className="badge works">{t('fit.works', { build })}</span>}
      {f.fit === 'likely' && (
        <span className="badge likely" title={t('fit.likelyHelp', { via: f.via, build })}>
          {t('fit.likely', { via: f.via })}
        </span>
      )}
      {build && f.fit === 'untested' && <span className="badge untested">{t('fit.untested', { build })}</span>}
      {f.fit === 'made_for' && <span className="badge untested">{t('fit.madeFor', { builds: f.builds.join(', ') })}</span>}
      {f.fit === 'broken' && <span className="badge unverified">{t('fit.broken', { build })}</span>}
      {f.fit === 'impossible' && <span className="badge unverified">{t('fit.impossible', { build })}</span>}
      {mod.trust === 'signed' && <span className="badge accent">{t('discover.signed')}</span>}
      {mod.trust === 'checked' && <span className="badge accent">{t('discover.checked')}</span>}
      {mod.trust === 'unverified' && <span className="badge unverified">{t('discover.unverified')}</span>}
      {mod.entry.kind === 'framework' && <span className="badge plain">{t('discover.helper')}</span>}
    </div>
  )
}

function ModCard({ mod, installed, build, onOpen }: { mod: CatalogMod; installed: Installed | null | undefined; build: string; onOpen: () => void }) {
  const { t, i18n } = useTranslation()
  const flow = useFlow()
  const status = modStatus(mod, installed)
  const image = mod.entry.images[0]
  const off = unavailable(modFit(mod, installed?.build_id))
  return (
    <article className={off ? 'card unavailable' : 'card'}>
      <button type="button" className="card-open" onClick={onOpen} aria-label={mod.entry.name} tabIndex={-1}>
        {image ? <img src={image} alt="" loading="lazy" className="card-img" /> : <ModArt name={mod.entry.name} className="card-img" />}
      </button>
      <div className="card-body">
        <h3>
          <button type="button" className="link-title" onClick={onOpen}>
            {mod.entry.name}
          </button>
        </h3>
        <span className="by">{t('discover.by', { author: mod.entry.author })}</span>
        <p className="summary">{tr(mod.entry.summary, i18n.language)}</p>
        <TrustBadges mod={mod} buildId={installed?.build_id} build={build} />
      </div>
      <div className="card-foot">
        <PopularityLine entry={mod.entry} />
        {!installed && <button type="button" className="btn-secondary small" onClick={onOpen}>{t('discover.view')}</button>}
        {installed && status === 'none' && !off && (
          <button type="button" className="btn-primary" onClick={() => flow.install(mod)}>
            {t('discover.install')}
          </button>
        )}
        {status === 'installed' && (
          <span className="installed-mark">
            <CheckCircle2 size={15} />
            {t('discover.installed')}
          </span>
        )}
        {status === 'update' && (
          <button type="button" className="btn-primary" onClick={() => flow.update(mod.key, mod.entry.name)}>
            {t('discover.update')}
          </button>
        )}
      </div>
    </article>
  )
}
