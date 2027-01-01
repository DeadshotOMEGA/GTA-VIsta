import {SourceRow} from '../components/SourceReview'
import {useWords} from '../hooks/projectText'
import {sourceNeedsReview} from '../review'
import {IssueButton,ReviewHistory} from '../components/ProjectReview'
import { usePortWatch } from '../hooks/portwatch'
import { lookup } from '../preview22'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useDeferredValue, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { CloudOff, Gamepad2, Plus, RefreshCw, Rss, TriangleAlert } from 'lucide-react'
import { api, sourceDisplay, sourceError, toUiError, tr, type Boot, type Catalog, type CatalogMod, type Fit } from '../api'
import { EmptyIcon, Loading } from '../components/Visuals'
import { ModCover } from '../components/ModCover'
import { RenameButton } from '../components/ModAppearance'
import { useAppearance, useAppearances } from '../hooks/appearance'
import { ErrorBox } from '../components/ErrorBox'
import { buildName, keys, modFit, unavailable, useBoot, useCatalog, useInstalled, useSources } from '../hooks/data'
import { librarySort, librarySorts, sortLibrary } from '../library'
import { catalogStatus, canManageGame } from '../availability'
import { DownloadAction } from '../components/DownloadAction'
import type { Downloads } from '../hooks/downloads'
import { useInventoryIncomplete, useProjectConflicts } from '../hooks/inventory'
import { useSourceRefresh } from '../hooks/sourceRefresh'
import { showApiUsage } from '../network'
import { releaseState } from '../releases'
import { discoverStatus, emptyCounts, inventoryState, type StatusFilter } from '../discoverStatus'
import { ReleaseBadge, StatusFilters, VersionPair, type ReleaseView } from './DiscoverVersions'

interface DiscoverProps {
  query: string
  downloads: Downloads
  onOpen: (key: string, section?: 'guide' | 'conflicts' | 'requirements' | 'review') => void
  onAddGame: () => void
  onAddSource: () => void
  onClear: () => void
}

export function Discover({ query, downloads, onOpen, onAddGame, onAddSource, onClear }: DiscoverProps) {
  const { t, i18n } = useTranslation()
  const catalog = useCatalog()
  const appearances = useAppearances().data
  const metadata = usePortWatch()
  const displayName = (mod: CatalogMod) => appearances?.[mod.key]?.name || lookup(metadata, mod.entry.homepage)?.name || mod.entry.name
  const installed = useInstalled()
  const boot = useBoot().data
  const active = boot?.active
  const incomplete = useInventoryIncomplete()
  const w=useWords()
  const sources=useSources().data??[]
  const [severity,setSeverity]=useState(true)
  const sourceDates = new Map(sources.map(s => [s.id, s.added_at]))
  const game = canManageGame(installed) ? installed.data : null
  const [filter, setFilter] = useState<StatusFilter>('all')
  const checks = [...downloads.inventory]
  if (active) checks.push(installed.isSuccess && !game ? 'error' : installed.status)
  if (active && incomplete) checks.push('error')
  const inventory = inventoryState(checks)
  const client = useQueryClient()
  const sort = librarySort(boot?.library_sort)
  const preference = useMutation({
    mutationFn: (value: string) => api.setPrefs({ library_sort: librarySort(value) }),
    onSuccess: saved => client.setQueryData<Boot>(keys.boot, prev => prev && ({ ...prev, library_sort: saved.library_sort })),
  })
  const [showAll, setShowAll] = useState(false)
  const q = useDeferredValue(query.trim().toLowerCase())
  const lang = i18n.language
  const buildId = installed.data?.build_id

  const rows: { mod: CatalogMod; name: string; author?: string; release: ReleaseView; fit: Fit }[] = []
  const reviewed:{mod:CatalogMod;name:string;release:ReleaseView;fit:Fit}[]=[]
  const seen=new Set<string>()
  const linkedSources=new Set<string>()
  const reviewMode=filter==='review'
  let hidden = 0
  const heading = filter === 'all' ? t('discover.allMods') : filter === 'portable' ? t('release.portableApplications') : t('release.' + (filter === 'updates' ? 'update' : filter))
  const counts = emptyCounts()
  for (const m of [...catalog.data?.mods ?? [], ...downloads.localProjects.values()]) {
    const localOnly = !m.source_id
    const download = downloads.forMod(m)
    const fit = modFit(m, buildId)
    const excluded=!download.portableApplication&&unavailable(fit)&&!showAll
    if(excluded)hidden++
    if (q && !displayName(m).toLowerCase().includes(q)
      && ![m.entry.name, lookup(metadata, m.entry.homepage)?.author, m.entry.author, tr(m.entry.summary, lang), ...m.entry.category].join(' ').toLowerCase().includes(q)) continue
    const { stale, pinned } = download
    const state = releaseState(download, fit.fit, pinned, stale)
    const { filters, status, local } = discoverStatus(download, state, download.appUnavailable ? 'unavailable' : inventory)
    const review=download.review
    if(localOnly && review?.status?.source_id)linkedSources.add(review.status.source_id)
    if(review&&!seen.has(review.project)){
      if(review.issues.some(i=>i.reviewed))reviewed.push({mod:m,name:displayName(m),fit,release:{state,status,local,stale,download}})
      if(review.outstanding.length&&(!excluded||download.installed!==undefined)){
        seen.add(review.project)
        filters.push('review')
      }
    }
    const inLibrary = !localOnly || !!download.portableApplication
    for (const key of filters) if((inLibrary&&!excluded)||key==='review')counts[key]++
    if (!filters.includes(filter)||(excluded&&!reviewMode)||(!inLibrary&&!reviewMode)) continue
    rows.push({ mod: m, fit, author: lookup(metadata, m.entry.homepage)?.author, name: displayName(m), release: { state, status, local, stale, download } })
  }
  const independent=sources.filter(s=>s.enabled&&!linkedSources.has(s.id)&&sourceNeedsReview(catalog.data?.source_status?.find(st=>st.source_id===s.id))&&!catalog.data?.mods.some(m=>m.source_id===s.id)&&s.name.toLowerCase().includes(q))
  const pending=independent.filter(s=>!catalog.data?.source_status?.find(st=>st.source_id===s.id)?.review?.reviewed)
  counts.review+=pending.length
  const mods = sortLibrary(rows, reviewMode&&severity?'name_asc':sort, lang, sourceDates)
  if(reviewMode&&severity)mods.sort((a,b)=>(a.release.download.review?.outstanding[0]?.severity??4)-(b.release.download.review?.outstanding[0]?.severity??4))

  const refresh = useSourceRefresh(catalog.data)
  const retryInventory = () => {
    if (active && !game) void installed.refetch()
    downloads.rescan()
  }
  const retry = () => {
    retryInventory()
    void refresh.retry()
  }
  const refreshing = catalog.isFetching || refresh.busy !== null
  const empty = !catalog.data?.mods.length && !independent.length && !counts.review && !counts.portable && !reviewed.length && !reviewMode
  const status = catalog.isPending ? 'loading' : !catalog.data ? 'unavailable' : catalogStatus(catalog.data)
  const noSource = status === 'unavailable'
  const build = buildName(catalog.data, buildId)
  return (
    <div className="page discover-page">
      <header className="page-head">
        <h1>{t('nav.discover')}</h1>
        <div className="row">
          <button type="button" className="btn-icon refresh" title={t('discover.refreshHelp')}
            aria-label={t('discover.refresh')} disabled={refreshing} onClick={retry}>
            <RefreshCw size={16} className={refreshing ? 'spin' : undefined} />
          </button>
        </div>
      </header>
      {preference.isError && <ErrorBox error={toUiError(preference.error)} action={() => preference.mutate(preference.variables)} compact />}
      {catalog.isError && <ErrorBox error={sourceError(catalog.error)} action={retry} compact />}
      {refresh.error && <ErrorBox error={refresh.error} compact />}
      {catalog.data && <SourceProblems problems={catalog.data.problems} refresh={refresh} />}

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
          {t('download.noGame')}
          <button type="button" className="btn-secondary small" onClick={onAddGame}>
            <Gamepad2 size={16} />{t('settings.addGame')}
          </button>
        </div>
      )}
      {!empty && inventory === 'unavailable' && (
        <div className="banner inventory-warning" role="status">
          <span>{t('discover.inventoryFailed')}</span>
          <button type="button" className="btn-secondary small" onClick={retryInventory}>{t('common.tryAgain')}</button>
        </div>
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
              {noSource && <button type="button" className="btn-secondary small"
                disabled={refreshing || refresh.status('official').blocked}
                onClick={() => void refresh.retry('official')}>{t('common.tryAgain')}</button>}
              {q && <button type="button" className="btn-link" onClick={onClear}>{t('discover.clear')}</button>}
            </div>
          )}
        </section>
      ) : (
        <>
          <div className="catalog-title">
            <h2>{q ? `“${query.trim()}”` : heading}</h2>
            <button type="button" className="btn-secondary small" onClick={onAddSource}>
              <Rss size={16} />{t('settings.addSource')}
            </button>
            <select value={reviewMode&&severity?'severity':sort} onChange={e => {
              if(reviewMode)setSeverity(e.target.value==='severity')
              if(e.target.value!=='severity')preference.mutate(e.target.value)
            }} disabled={preference.isPending}
              aria-label={t('discover.sort')} className="select">
              {reviewMode&&<option value="severity">{w('Most urgent first','Dringendste eerst')}</option>}
              {librarySorts.map(key => <option key={key} value={key}>{t('library.sort.' + key)}</option>)}
            </select>
          </div>
          <StatusFilters counts={counts} filter={filter} setFilter={setFilter} />
          {reviewMode&&<>
            <div className="review-totals">{mods.length} {w('projects','projecten')} · {pending.length} {w('sources','bronnen')}</div>
            <ReviewHistory entries={reviewed} sources={independent.filter(s=>!pending.includes(s))} refresh={refresh} onOpen={onOpen}/>
          </>}
          {mods.length === 0 ? reviewMode&&pending.length?null:(
            <div className="empty">
              <EmptyIcon />
              <p role="status">{t(inventory === 'checking' && filter !== 'all' ? 'release.checking'
                : filter === 'all' ? 'discover.empty' : 'discover.emptyStatus')}</p>
              <button type="button" className="btn-secondary" onClick={() => { onClear(); setFilter('all') }}>{t('discover.clear')}</button>
            </div>
          ) : (
            <ul className="grid">
              {mods.map(({ mod: m, fit, release }) => (
                <li key={m.key}>
                  {m.source_id ? <ModCard mod={m} fit={fit} release={release} onOpen={onOpen} /> :
                    <div className="review-box review-row">
                      <button className="btn-link" onClick={()=>onOpen(m.key,'review')}>{m.entry.name}</button>
                      <IssueButton review={release.download.review!} onClick={()=>onOpen(m.key,'review')}/>
                    </div>}
                </li>
              ))}
            </ul>
          )}
          {reviewMode&&pending.map(s=><SourceRow key={s.id} refresh={refresh} source={s}/>)}
          {!reviewMode&&(hidden > 0 || showAll) && (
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

/** Keep the grid usable when a host pauses several repositories at once. */
function SourceProblems({ problems, refresh }: { problems: Catalog['problems']; refresh: ReturnType<typeof useSourceRefresh> }) {
  const { t } = useTranslation()
  const w=useWords()
  const sources=useSources().data
  problems=problems.filter(p=>!refresh.status(p.source_id).review?.dismissed)
  if (!problems.length) return null
  const row = (problem: Catalog['problems'][number]) => {
    const id = problem.source_id
    const project=sources?.find(s=>s.id===id)?.project
    const name = sourceDisplay(problem.source_name)
    const source = refresh.status(id)
    return (
      <div className="row" key={id}>
        <div className="source-issue" role="status">
          <strong>{name}</strong>{source.message}
          <div className="small muted">{source.info} {project&&<button className="btn-link small" onClick={()=>void api.openLink(project)}>{w('Open repository','Repository openen')}</button>}</div>
        </div>
        <button type="button" className="btn-secondary small" aria-label={t('common.tryAgain') + ' · ' + name}
          disabled={source.blocked || refresh.busy !== null} onClick={() => void refresh.retry(id)}>
          <RefreshCw size={14} className={refresh.busy === id ? 'spin' : undefined} />{t('common.tryAgain')}
        </button>
        <button type="button" className="btn-icon dismiss-note" aria-label={w('Dismiss notification','Melding verbergen')+' · '+name} disabled={refresh.busy!==null} onClick={()=>void refresh.decide([id],'dismiss')}>×</button>
      </div>
    )
  }
  return (
    <div className="banner warn source-problems">
      {problems.length>1&&<button type="button" disabled={refresh.busy!==null} className="btn-link small clear-notes" onClick={()=>void refresh.decide(problems.map(p=>p.source_id),'dismiss')}>{w('Clear all','Alles wissen')}</button>}
      {row(problems[0])}
      {problems.length > 1 && <details>
        <summary className="small">{t('usage.more', { count: problems.length - 1 })}</summary>
        {problems.slice(1).map(row)}
      </details>}
      <button type="button" className="btn-link small" onClick={showApiUsage}>{t('usage.view')}</button>
    </div>
  )
}

function ModCard({ mod, fit, release, onOpen }: {
  mod: CatalogMod; fit: Fit; release: ReleaseView; onOpen: DiscoverProps['onOpen']
}) {
  const { t } = useTranslation()
  const { name, image, alias, watch } = useAppearance(mod)
  const conflicts = useProjectConflicts(mod.key)
  const off = unavailable(fit)
  const { download } = release
  const needsReview = off || fit.fit === 'made_for' || download.requirementBlocked
  const section = conflicts.length ? 'conflicts' : !download.portableApplication && download.pluginWarning ? 'guide' : needsReview ? 'requirements' : undefined
  const open = () => onOpen(mod.key)
  return (
    <article className={off ? 'card unavailable' : 'card'} data-key={mod.key} data-tone={release.status}>
      <button type="button" className="card-open" onClick={open} aria-label={name} tabIndex={-1}>
        <ModCover name={name} image={image} original={mod.entry.images[0]} className="card-img" />
      </button>
      <ReleaseBadge state={release.status} />
      {section && <button type="button" className="card-alert" data-section={section}
        onClick={() => onOpen(mod.key, section)} title={section === 'guide' ? t('library.plugins') : t('library.' + section)}
        aria-label={t('library.' + section) + ' · ' + name}>
        <TriangleAlert size={16} aria-hidden />
      </button>}
      <div className="card-body">
        <div className="discover-title">
          <h3>
            <button type="button" className="link-title" onClick={open}
              title={alias ? name + ' · ' + mod.entry.name : name}>{name}</button>
          </h3>
          <RenameButton mod={mod} />
        </div>
        <div className="card-meta">
          {download.review&&<IssueButton review={download.review} onClick={()=>onOpen(mod.key,'review')}/>}
          <span className="by" title={watch?.author || mod.entry.author}>{t('discover.by', { author: watch?.author || mod.entry.author })}</span>
        </div>
      </div>
      <VersionPair release={release} />
      <div className="card-foot">
        <DownloadAction state={download} mod={mod} fit={fit} compact onGuide={() => onOpen(mod.key, 'guide')} />
      </div>
    </article>
  )
}
