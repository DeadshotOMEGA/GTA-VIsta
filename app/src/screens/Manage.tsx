import { IssueButton } from '../components/ProjectReview'
import { displayRelease, isUpdate, releaseDate, releaseState } from '../releases'
import { pluginChecks, portableVersion } from '../portable'
import { useApps } from '../hooks/portable'
import { LaunchReport } from '../components/LaunchReport'
import { ModPrograms, Shortcuts } from '../components/Portable'
import { usePortWatch, useWatchImage } from '../hooks/portwatch'
import { displayOverrides, lookup } from '../preview22'
import { Repairs } from '../components/Recovery'
import { Conflicts, ScanWarnings } from '../components/Inventory'
import { useProjectFiles, useProjectKey } from '../hooks/inventory'
import { InstallationDetails, InstallationHistory, TrackButton } from '../components/Installation'
import { useInstallation } from '../hooks/useInstallation'
import { verifiedFinding } from '../installation'
import { useProjectCheck } from '../hooks/refresh'
import { networkMessage, showApiUsage } from '../network'
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { ChevronDown, ExternalLink, Files, Link2, Pencil, RefreshCw, RotateCw, X } from 'lucide-react'
import { api, latestVersion, sourceDisplay, toUiError, type ManagedItem, type ModVersion, type RepositoryLinks } from '../api'
import { EmptyIcon, Loading } from '../components/Visuals'
import { ModCover } from '../components/ModCover'
import { useAppearances, useModImage } from '../hooks/appearance'
import { manageAppearances, matchesAppearance, type CardAppearance } from './manageAppearance'
import { ErrorBox } from '../components/ErrorBox'
import { Dialog } from '../components/Dialog'
import { Requirements } from '../components/Requirements'
import { BatchActions, ScriptDialog, ValidateScript } from '../components/ScriptValidation'
import { useScripts } from '../hooks/diagnostics'
import { CheckNotice } from '../components/CheckDetails'
import { pathKey } from '../diagnostics'
import { RepositoryButton } from '../components/RepositoryButton'
import { MatchDialog } from '../components/MatchDialog'
import { PackageDetails, VersionDialog } from '../components/PackageDetails'
import { keys, modStatus, repositoriesFor, useCatalog, useFrameworks, useInstalled, useManagedFiles, usePackages, useRepositories, useRules, useSources } from '../hooks/data'
import { isNewerRelease, matchProject, repositoryRoot } from '../manage'
import { fileCard, matchesQuery, priority, projectCards, type Card, type ProjectDetails } from './manageProjects'
import './Manage.css'

const methods = {
  manual: 'matchDialog.methodManual', archive: 'matchDialog.methodArchive', bat: 'matchDialog.methodBat',
  cmd: 'installation.methods.cmd', ps1: 'installation.methods.ps1', msi: 'installation.methods.msi',
  script: 'installation.methods.script', unknown: 'installation.methods.unknown',
  exe: 'matchDialog.methodExe', mixed: 'manage.mixedMethod',
}
const filters = ['all', 'saved', 'installed', 'review', 'linked', 'updates', 'unmatched'] as const
type Filter = typeof filters[number]
function include(card: Card, filter: Filter): boolean {
  if (filter === 'review' && card.review?.outstanding.length) return true
  if (card.portable && (filter==='linked'||(filter==='installed'&&card.portable.status!=='missing'&&card.portable.status!=='incomplete'))) return true
  if (card.members && filter !== 'updates') return filter !== 'unmatched' && card.members.some(c => include(c, filter))
  switch (filter) {
    case 'review': return ['suggested', 'changed', 'unreadable'].includes(card.status)
    case 'saved': return !!card.packages?.length
    case 'installed': return !!(card.item || card.owned || card.version)
    case 'linked': return !!card.owned || !!card.item?.project_link || !!card.item?.link
    case 'unmatched': return card.status === 'unmatched'
    case 'updates': return card.status === 'update'
    case 'all': return true
  }
}

function ModCard({ onOpen, card, appearance, showFilename, focus, onFramework, links, featured, onEdit, onChecked, onVersion, validation, children, reveal, release, onRemove }: {
  onOpen: (key: string) => void
  children?: ReactNode
  reveal?: string
  card: Card
  appearance?: CardAppearance
  showFilename: boolean
  validation: ReactNode
  focus: boolean
  onFramework: (id?: string) => void
  links?: RepositoryLinks
  featured: boolean
  onEdit: () => void
  onVersion?: () => void
  release?: ModVersion
  onRemove?: () => void
  onChecked: (url: string, version: string | null) => void
}) {
  const { t, i18n } = useTranslation()
  const { title, subtitle, status, version, latest, item, members } = card
  const nl = i18n.language === 'nl'
  const name = appearance?.alias ?? title
  const latestDate = release?.version === latest ? releaseDate(release, i18n.language) : undefined
  const removeLabel = nl ? `Verwijder ${name}` : `Remove ${name}`
  const watch = lookup(usePortWatch(), links?.primary_url ?? card.project)
  const remote = useWatchImage(!appearance?.revision ? watch?.banner || watch?.icon : undefined)
  const image = useModImage(appearance?.key, appearance?.revision) || remote
  const [opened, setOpened] = useState<{ reveal?: string; value: boolean }>()
  const expanded = !!members && (opened && opened.reveal === reveal ? opened.value : !!reveal)
  const files = members?.filter(m => m.item || m.owned) ?? []
  const count = files.length
  const project = links?.primary_url ?? card.project
  const resolve = useProjectKey()
  const targetKey = project ? resolve(project) : card.key
  const { conflicts, inventory, launch, files: linkedFiles } = useProjectFiles(targetKey, item?.path)
  const checks = pluginChecks(card.portable, inventory, card.game)
  const launchPaths = [...linkedFiles.map(f => f.path), ...checks.flatMap(c => c.file ? [c.file.path] : [])]
  const hasLaunch = [launch?.last?.events, launch?.events, launch?.previous?.events]
    .some(events => events?.some(e => launchPaths.includes(e.path)))
  const staged = card.packages?.find(pkg => pkg.status === 'staged')
  const fallback = links?.fallback_url
  const ref = useRef<HTMLLIElement>(null)
  useEffect(() => {
    if (focus && ref.current) {
      ref.current.focus({ preventScroll: true })
      ref.current.scrollIntoView({ block: 'center' })
    }
  }, [focus])
  const [error, setError] = useState('')
  const link = item?.project_link ?? item?.link
  const visit = (url: string) => {
    setError('')
    void api.openLink(url).catch(e => setError(sourceDisplay(toUiError(e).detail)))
  }
  const { check, checking, failure, info, blocked } = useProjectCheck(project ?? link?.url ?? '', data => {
    if (project && (link || members)) onChecked(project, data.version)
  })
  const warning = networkMessage(t, failure) ?? (failure ? t('manage.checkFailed')
    : info && !info.version ? t('manage.noRelease') : undefined)
  const action = !item ? 'details' : status === 'suggested' || status === 'changed' ? 'review' : link ? 'edit' : 'link'
  const badge = ['update', 'changed', 'unreadable'].includes(status) ? 'untested' : status === 'suggested' ? 'accent' : status === 'linked' ? 'works' : ''
  const installer = links ? links.installer_url : card.details?.installerUrl ?? link?.installer_url
  const method = card.details?.method ?? link?.method
  const checkButton = (link || members) && <button type="button" className="btn-link small" disabled={checking || blocked}
    onClick={() => { setError(''); void check() }}>
    <RotateCw size={14} />{checking ? t('manage.checking') : t('manage.check')}
  </button>
  return (
    <li ref={ref} tabIndex={focus ? -1 : undefined} data-project={members ? project : undefined}
      className={'card managed-card ' + status + (featured ? ' featured' : '') + (members ? ' project-card' : '') + (expanded ? ' expanded' : '')}
      data-removable={!!onRemove || undefined}>
      {onRemove && <button type="button" className="btn-icon managed-remove" aria-label={removeLabel} title={removeLabel} onClick={onRemove}>
        <X size={15} />
      </button>}
      <div className="managed-cover">
        <ModCover name={name} image={image} />
        {status !== 'saved' && <span className={'badge ' + badge}>{t(card.review?.replacement ? 'release.replacement' : card.review?.current && status === 'linked' ? 'release.current' : status === 'source' ? 'release.source' : 'manage.' + status)}</span>}
        {card.review && <IssueButton review={card.review} onClick={()=>onOpen(appearance?.key ?? targetKey)}/>}
        {!members && (card.packages || (!item && !card.owned)) && include(card, 'installed') && <span className="badge works">{t('manage.installed')}</span>}
        {!card.enabled && <span className="badge plain">{t('common.off')}</span>}
      </div>
      <div className="card-body">
        <h3 title={appearance?.alias ? title : undefined}>{project || appearance?.key
          ? <button className="link-title detail-trigger" title={t('manage.details')} onClick={() => onOpen(appearance?.key ?? targetKey)}>{showFilename ? title : name}</button>
          : showFilename ? title : name}</h3>
        {card.portable?.active && <Shortcuts app={card.portable}/>}
        {hasLaunch && <details>
          <summary>{t('frameworks.lastLaunch')}</summary>
          <LaunchReport report={launch} paths={launchPaths} />
        </details>}
        {card.portable && checks.some(c=>c.state!=='match')&&
          <button className="btn-link small warn-text" onClick={()=>onOpen(appearance?.key??targetKey)}>{t('library.plugins')}</button>}
        {card.portable?.pending && <button className="btn-link small" onClick={()=>onOpen(appearance?.key??targetKey)}>{t('manage.review')}</button>}
        <Conflicts items={conflicts.filter(c => !c.reviewed)} />
        {showFilename && name !== title && <span className="by">{name}</span>}
        <span className="by">{members ? t('manage.fileCount', { count, active: files.filter(f => f.enabled).length }) : subtitle}</span>
        {project && <button type="button" className="btn-link managed-url" title={project} onClick={() => visit(project)}>
          <span>{project.replace(/^https:\/\//, '')}</span><ExternalLink size={13} />
        </button>}
        {fallback && <button type="button" className="btn-link managed-url" title={fallback} onClick={() => visit(fallback)}>
          <span>{t('repos.fallbackLink')} · {fallback.replace('https://', '')}</span><ExternalLink size={13} />
        </button>}
        {!project && !!item?.candidates.length && <small>{t('manage.multiple', { count: item.candidates.length })}</small>}
        {(version || latest || link || item || members || card.portable?.active) && (
          <dl className="managed-versions">
            {card.component && <div><dt>{card.component.name}</dt><dd>{card.component.version ?? t('manage.unknown')}</dd></div>}
            {card.portable?.active && <div><dt>{nl ? 'Appversie' : 'App version'}</dt>
              <dd>{portableVersion(card.portable) || t('manage.unknown')}</dd></div>}
            {(!card.portable || item || members || card.owned) && <div>
              <dt>{card.portable ? (nl ? 'Spelbestanden' : 'Game files') : t(card.component ? 'manage.projectVersion' : 'manage.installed')}</dt>
              <dd>{card.mixed ? t('manage.mixed') : version || t(item || members ? 'manage.unknown' : 'packages.notDetected')}</dd>
            </div>}
            {latest && <div className="managed-latest"><dt>{t('manage.latest')}{latestDate && <time dateTime={release?.released}> · {latestDate}</time>}</dt><dd title={latest}>{displayRelease(latest)}</dd></div>}
            {(members || method) && <div className="project-method">
              <dt>{t('matchDialog.installMethod')}</dt>
              <dd>{method ? t(methods[method]) : t('manage.unknown')}
                {card.details?.installer && <span className="path">{card.details.installer}</span>}
              </dd>
            </div>}
          </dl>
        )}
        {!card.portable && !members && version && (item?.evidence === 'recorded' || (!item && !card.owned)) && <small className="muted">{t('matchDialog.evidenceRecorded')}</small>}
        {onVersion && !card.portable && <button type="button" className="btn-link small version-entry" onClick={onVersion}>
          {t(version ? 'packages.editVersion' : 'packages.setVersion')}
        </button>}
        {item?.evidence === 'manifest_mismatch' && <small className="managed-warning">{t('manage.mismatch')}</small>}
        {status === 'unreadable' && <small className="managed-warning">{t('manage.retryFile')}</small>}
        {project && <div className="managed-links">
          {members && checkButton}
          <RepositoryButton compact primary={project} installer={installer ?? card.packages?.[0]?.installer_url} />
          <button className="btn-link small" type="button" title={project + '/releases'} onClick={() => visit(project + '/releases')}>
            {t('manage.releases')}<ExternalLink size={13} />
          </button>
          {installer && <button className="btn-link small" type="button" title={installer} onClick={() => visit(installer)}>
            {t('manage.installer')}{link && ['exe', 'bat'].includes(link.method) && ' (.' + link.method + ')'}<ExternalLink size={13} />
          </button>}
        </div>}
        {!members && <Requirements path={item?.path ?? card.key} project={project} onFramework={onFramework} />}
        <InstallationDetails project={project} path={item?.path} name={title} />
        {staged && !card.portable && <TrackButton compact name={title} project={project} pkg={staged} />}
        {validation}
        {card.packages && <PackageDetails packages={card.packages} installer={installer} />}
        {(error || warning) && <small className="managed-warning" role="alert">{error || warning}
          {failure && <button type="button" className="btn-link small" onClick={showApiUsage}>{t('usage.view')}</button>}
        </small>}
      </div>
      {(item || card.owned || members) && <div className="card-foot">
        {members ? !!card.details?.files.length && <button type="button" className="btn-secondary edit-project" onClick={onEdit}>
          <Pencil size={14} />{t('manage.editProject')}
        </button> : checkButton}
        {members ? <button type="button" className="btn-secondary project-toggle" aria-expanded={expanded}
          onClick={() => setOpened({ reveal, value: !expanded })}>
          <Files size={15} />{t('manage.files', { count })}<ChevronDown size={15} />
        </button> : <button type="button" className={action === 'review' ? 'btn-primary' : 'btn-secondary'} onClick={onEdit} disabled={status === 'unreadable'}>
          {item && <Link2 size={15} />}{t('manage.' + action)}
        </button>}
      </div>}
      {expanded && children}
    </li>
  )
}

interface Props {
  downloads: import('../hooks/downloads').Downloads
  focusPath?: string
  onFramework: (id?: string) => void
  installId: string | null
  onAddGame: () => void
  query: string
  onClear: () => void
  onOpen: (key: string) => void
}

export function Manage({ downloads, focusPath, onFramework, installId, query, onClear, onOpen, onAddGame }: Props) {
  const { t, i18n } = useTranslation()
  const nl = i18n.language === 'nl'
  const tracking = useInstallation()
  const installed = useInstalled()
  const catalog = useCatalog()
  const sources = useSources()
  const appearances = displayOverrides(catalog.data?.mods ?? [], useAppearances().data, usePortWatch())
  const client = useQueryClient()
  const repositories = useRepositories().data
  const [byProject, setByProject] = useState(true)
  const frameworks = useFrameworks()
  const rules = useRules()
  const [filter, setFilter] = useState<Filter>('all')
  const [editing, setEditing] = useState<ManagedItem | null>(null)
  const [editingProject, setEditingProject] = useState<ProjectDetails | null>(null)
  const [recording, setRecording] = useState<Card | null>(null)
  const [removing, setRemoving] = useState<{ name: string; sourceId: string | null; packageId: string | null } | null>(null)
  const [removeBusy, setRemoveBusy] = useState(false)
  const [removeError, setRemoveError] = useState('')
  // An explicit project check is local to this screen. It never subscribes Discover to a new source.
  const [checked, setChecked] = useState<Record<string, string | null>>({})
  const projectKey = (url: string) => (repositoryRoot(repositoriesFor(repositories, url)?.primary_url ?? url) ?? url).toLowerCase()
  const directSources = (sources.data ?? []).filter(s => s.removable && s.project)
  const catalogEntry = (card: Pick<Card, 'key' | 'project'>) => catalog.data?.mods.find(m =>
    m.key === card.key || !!card.project && projectKey(m.entry.homepage) === projectKey(card.project))
  async function removeProject() {
    if (!removing || removeBusy) return
    setRemoveBusy(true)
    setRemoveError('')
    try {
      const result = await api.removeUninstalledProject(removing.sourceId, removing.packageId)
      await Promise.all([keys.sources, keys.catalog, keys.packages, keys.frameworks].map(queryKey => client.invalidateQueries({ queryKey })))
      if (result.warnings.length) setRemoveError(result.warnings.map(sourceDisplay).join(' '))
      else setRemoving(null)
    } catch (error) {
      setRemoveError(sourceDisplay(toUiError(error).detail))
    } finally {
      setRemoveBusy(false)
    }
  }
  const onChecked = (url: string, version: string | null) => {
    const key = projectKey(url)
    setChecked(old => old[key] === version ? old : { ...old, [key]: version })
  }
  const scan = useManagedFiles()
  const packages = usePackages()
  const apps = useApps(true)
  const scripts = useScripts(installId)
  const game = installed.isError || installed.data?.repair.roots_missing ? null : installed.data
  const rescan = async () => {
    if(apps.enabled)void apps.refetch()
    void packages.refetch()
    if (!frameworks.data?.inventory) {
      void tracking.rescan()
      void client.invalidateQueries({ queryKey: keys.frameworks })
    }
    if (!installId) return
    const result = await installed.refetch()
    if (result.isSuccess && result.data && !result.data.repair.roots_missing) await scan.refetch()
  }
  if (packages.isPending || (installId && installed.isPending) || (game && scan.isPending)) return <Loading label={t('manage.scanning')} />
  const files = game && !scan.isError ? scan.data ?? [] : []
  const report = !frameworks.isError && frameworks.data?.install_id === installId ? frameworks.data : undefined
  const cards = files.map(f => {
    const link = f.project_link ?? f.link
    const card = fileCard(f, link ? checked[projectKey(link.url)] : undefined, repositories)
    // A shared component can have its own version within the linked release.
    const component = report?.components.find(c => c.path && pathKey(c.path) === pathKey(f.path))
    if (component && !component.project && !component.parent) card.component = component
    return card
  })
  for (const m of Object.values(game?.state.mods ?? {})) {
    const entry = catalog.data?.mods.find(c => c.key === m.key)
    cards.push({
      key: m.key, owned: true, title: m.name, project: entry?.entry.homepage, subtitle: 'GTA VIsta', enabled: m.enabled, version: m.version,
      latest: entry && latestVersion(entry.entry)?.version,
      status: entry && modStatus(entry, installed.data) === 'update' ? 'update' : 'linked',
    })
  }
  // Keep a single card for all versions, even if the original source has since been removed.
  const grouped = new Map<string, Card>()
  for (const pkg of packages.data ?? []) {
    let card = grouped.get(pkg.key)
    if (!card) {
      const match = matchProject(pkg.project, files, repositories)
      const recorded = game?.package_versions?.[pkg.key] ?? verifiedFinding(tracking.records, pkg.project, repositories)?.version ?? null
      const entry = catalog.data?.mods.find(c => c.key === pkg.key)
      const latest = entry && latestVersion(entry.entry)?.version
      card = cards.find(c => c.owned && c.key === pkg.key) ?? (match && cards.find(c => c.item === match))
      if (!card) {
        card = { key: pkg.key, title: pkg.name, subtitle: '', project: pkg.project ?? undefined,
          enabled: true, version: recorded, latest, status: isNewerRelease(latest ?? null, recorded) ? 'update' : 'saved' }
        cards.push(card)
      }
      grouped.set(pkg.key, card)
    }
    card.packages ??= []
    card.packages.push(pkg)
  }
  // Moving or deleting the original archive must not orphan a manually recorded install.
  for (const [key, version] of Object.entries(game?.package_versions ?? {})) {
    if (grouped.has(key) || game?.state.mods[key]) continue
    const entry = catalog.data?.mods.find(c => c.key === key)
    if (entry && matchProject(entry.entry.homepage, files, repositories)) continue
    const latest = entry && latestVersion(entry.entry)?.version
    cards.push({ key, title: entry?.entry.name ?? key, project: entry?.entry.homepage, subtitle: '', enabled: true, version, latest,
      status: isNewerRelease(latest ?? null, version) ? 'update' : 'saved' })
  }
  const term = query.trim().toLowerCase()
  const display = byProject ? projectCards(cards, {
    rules: rules.data, report,
    links: repositories, mods: catalog.data?.mods, checked,
  }) : cards
  for (const card of display) {
    if (card.owned || card.mixed || card.status === 'changed' || card.status === 'unreadable') continue
    const finding = verifiedFinding(tracking.records, card.project, repositories)
    if (!finding) continue
    if (!card.version && finding.version) {
      card.version = finding.version
      if (card.latest && isNewerRelease(card.latest, card.version)) card.status = 'update'
    }
    // A file-level link's default "manual" is weaker than the installer's
    // receipt. Preserve explicit project-level choices and mixed methods.
    const details = card.details
    if (details && !details.saved && (!details.method || details.method === 'manual' || details.method === 'unknown') &&
      finding.method !== 'unknown' && Object.hasOwn(methods, finding.method) &&
      (!card.version || card.version.replace(/^v/i, '') === finding.version?.replace(/^v/i, ''))) {
      details.method = finding.method as keyof typeof methods
      details.installer = finding.installer ?? undefined
    }
  }
  for (const app of apps.data??[]) {
    if(!app.project||!app.active&&!app.pending)continue
    const canonical=projectKey(app.project)
    const entry=catalog.data?.mods.find(m=>m.entry.homepage && projectKey(m.entry.homepage)===canonical)
    const existing=display.find(c=>c.project&&projectKey(c.project)===canonical)
    const latest=entry&&latestVersion(entry.entry)?.version
    const appVersion=portableVersion(app)
    const download=entry&&downloads.forMod(entry)
    const update=!!download&&isUpdate(releaseState(download,'untested',download.pinned,download.stale))
    if(existing){
      existing.portable=app
      existing.game=installId??undefined
      if (latest) existing.latest = latest
      if (update) existing.status = 'update'
      else if (existing.status === 'update' || existing.status === 'saved') existing.status = 'linked'
    }else display.push({key:entry?.key??app.project,project:app.project,title:entry?.entry.name??app.project.split('/').pop()!,subtitle:'',portable:app,game:installId??undefined,enabled:true,version:appVersion,latest,status:update?'update':'linked'})
  }
  for (const source of directSources) {
    const project = source.project!
    if (display.some(c => c.project && projectKey(c.project) === projectKey(project))) continue
    const entry = catalogEntry({ key: source.id, project })
    display.push({ key: entry?.key ?? source.id, project, title: entry?.entry.name ?? source.name,
      subtitle: entry?.entry.author ?? '', enabled: true, version: null,
      latest: entry && latestVersion(entry.entry)?.version, status: 'source' })
  }
  if (byProject) for (const card of display) {
    if (!card.project) continue
    const download = downloads.forMod(downloads.projectMod(card.project))
    const review = download.review
    if (!review?.ready || review.installed === undefined) continue
    card.review = review
    if (download.portableApplication) continue
    if (!card.portable && !card.component) {
      card.mixed = review.mixed
      card.version = review.installed
    }
    if (card.status === 'unreadable' || card.status === 'changed') continue
    if (review.replacement) card.status = 'update'
    else if (review.mixed || review.current || review.uncertain) {
      if (card.status === 'update') card.status = 'linked'
    } else if (review.latest && isNewerRelease(review.latest.version, review.installed)) card.status = 'update'
  }
  const appearance = manageAppearances(display, catalog.data?.mods ?? [], repositories, appearances)
  const hasInstallation = (c: Card): boolean =>
    !!(c.item || c.owned || c.version || c.portable || c.mixed || c.members?.some(hasInstallation))
  function removalFor(c: Card) {
    if (tracking.locked || hasInstallation(c) ||
      (installId && (!game || scan.isError || !scan.isSuccess || apps.isError))) return
    const canonical = c.project && projectKey(c.project)
    if (canonical && [...cards, ...display].some(other =>
      other.project && projectKey(other.project) === canonical && hasInstallation(other))) return
    const source = directSources.find(s => canonical && projectKey(s.project!) === canonical)
    const pkg = c.packages?.[0]
    if (!source && !pkg) return
    return { name: appearance.get(c)?.alias ?? c.title, sourceId: source?.id ?? null, packageId: pkg?.id ?? null }
  }
  const sortName = (c: Card) => !byProject && c.item ? c.title : appearance.get(c)?.alias ?? c.title
  const results = display.filter(c => matchesQuery(c, term, repositories) || matchesAppearance(appearance.get(c), term))
  const visible = results.filter(c => include(c, filter)).sort((a, b) => Number(!!b.packages) - Number(!!a.packages) ||
    Number(!!b.members) - Number(!!a.members) || priority[a.status] - priority[b.status] || sortName(a).localeCompare(sortName(b)))

  const focused = (c: Card) => !!focusPath && (pathKey(focusPath) === pathKey(c.key) || !!c.packages?.some(p => p.key === focusPath) ||
    !!game?.state.mods[c.key]?.files.some(f => pathKey(f.path) === pathKey(focusPath)))
  const editable = (c: Card) => game && !c.item?.project_link && !c.owned && c.status !== 'unreadable' && c.item?.evidence !== 'hash' && c.item?.evidence !== 'manifest'
  const validate = (c: Card) => c.enabled && (c.item ? [c.item] : game?.state.mods[c.key]?.files)?.map(({ path }) => {
    const row = scripts.byPath.get(pathKey(path))
    return row && <ValidateScript key={path} row={row} scripts={scripts} showName={!!c.owned} />
  })
  const edit = (c: Card, group?: Card) => {
    if (c.details) return setEditingProject(c.details)
    if (!c.item) return onOpen(c.key)
    // Offer a recognized project for review without writing a link on expand.
    if (group?.project && !c.item.project_link && !c.item.link && !c.item.candidates.length) {
      setEditing({ ...c.item, candidates: [{ url: group.project, installer_url: null, reason: 'file', version: group.latest ?? null }] })
    } else setEditing(c.item)
  }

  return (
    <div className="page manage-page">
      <header className="page-head">
        <div>
          <span className="eyebrow">{game?.build_name ?? t('settings.storage')}</span>
          <h1>{t('nav.manage')}</h1>
        </div>
        <div className="row">
          {game && <BatchActions scripts={scripts} />}
          <button type="button" className="btn-secondary" onClick={() => void rescan()} disabled={scan.isFetching || installed.isFetching}>
            <RefreshCw size={16} />{scan.isFetching ? t('manage.scanning') : t('manage.rescan')}
          </button>
        </div>
      </header>
      <Repairs />
      {apps.enabled && <ModPrograms apps={apps.data ?? []} />}
      {apps.isError&&<ErrorBox error={toUiError(apps.error)} action={()=>void apps.refetch()} compact/>}
      {!installId && <div className="banner info">{t('manage.addFirst')}<button type="button" className="btn-secondary small" onClick={onAddGame}>{t('settings.addGame')}</button></div>}
      {installed.data?.repair.roots_missing && <ErrorBox error={{ kind: 'folder_missing', detail: installed.data.mods_dir }} action={onAddGame} actionLabel={t('mymods.chooseAgain')} compact />}
      <ScanWarnings />
      {scan.isError && <ErrorBox error={toUiError(scan.error)} action={() => void rescan()} compact />}
      {packages.isError && <ErrorBox error={toUiError(packages.error)} action={() => void packages.refetch()} compact />}
      {game && <div className="row install-actions">
        <TrackButton />
        <InstallationHistory />
      </div>}
      <div className="manage-options">
        <p className="muted">{t('manage.help')}</p>
        {!!game && <button id="group-projects" type="button" className="btn-secondary small" aria-pressed={byProject}
          onClick={() => setByProject(!byProject)}><Files size={15} />{t('manage.groupProjects')}</button>}
      </div>
      {game && (scripts.rows.length > 0 || !scripts.job.data) && <CheckNotice job={scripts.job} />}
      <div className="chips">
        {filters.map(f => <button type="button" key={f} className={filter === f ? 'chip on' : 'chip'}
          aria-pressed={filter === f} onClick={() => setFilter(f)}>
          {t('manage.' + f)} <span>{results.filter(c => include(c, f)).length}</span>
        </button>)}
      </div>
      {!visible.length ? (
        <section className="empty">
          <EmptyIcon />
          <h2>{t(display.length ? 'manage.noResults' : 'manage.empty')}</h2>
          {display.length ? <button type="button" className="btn-secondary" onClick={() => { setFilter('all'); onClear() }}>{t('manage.reset')}</button>
            : <p>{t('manage.emptyHelp')}</p>}
        </section>
      ) : (
        <ul className="grid">
          {visible.map((c, i) => {
            const focus = focused(c) || !!c.members?.some(focused)
            const reveal = focus ? focusPath : term && c.members?.some(m => matchesQuery(m, term, repositories)) ? term : undefined
            const removal = removalFor(c)
            const entry = catalogEntry(c)
            return <ModCard onOpen={onOpen} key={c.key} card={c} appearance={appearance.get(c)} showFilename={!byProject && !!c.item}
              release={c.review?.latest ?? (entry && latestVersion(entry.entry))}
              onRemove={removal && (() => { setRemoveError(''); setRemoving(removal) })}
              onFramework={onFramework} links={repositoriesFor(repositories, c.project)}
              validation={validate(c)} focus={focus} reveal={reveal}
              featured={!c.members && i === 0 && c.status !== 'unmatched' && (!visible[1] || (c.packages ? !visible[1].packages : visible[1].status === 'unmatched'))}
              onVersion={!c.members && editable(c) ? () => setRecording(c) : undefined}
              onEdit={() => edit(c)} onChecked={onChecked}>
              {c.members && <ul className="project-files">
                {c.members.map(m => (
                  <li className="project-file" key={m.key} data-match={focused(m) || !!term && matchesQuery(m, term, repositories)}>
                    <div className="project-path">
                      <strong>{m.item?.name ?? m.title}</strong>
                      <span className="path">{m.subtitle || t('manage.saved')}</span>
                    </div>
                    <div className="project-state">
                      {!m.enabled && <span className="badge plain">{t('common.off')}</span>}
                      <span>{t('manage.' + (m.item?.project_link ? 'shared' : m.status === 'unmatched' ? 'detected' : m.status))}</span>
                      {!m.item?.project_link && m.version && m.version !== c.version && <strong>{m.version}</strong>}
                      {m.component && <span>{t('manage.reported', { version: m.component.version ?? t('manage.unknown') })}</span>}
                      {!m.component && m.reported && <span>{t('manage.reported', { version: m.reported })}</span>}
                    </div>
                    <div className="project-actions">
                      {!m.item && editable(m) && <button className="btn-link small version-entry" type="button" onClick={() => setRecording(m)}>
                        {t(m.version ? 'packages.editVersion' : 'packages.setVersion')}
                      </button>}
                      {(m.item || m.owned) && <button type="button" className="btn-secondary small project-edit" onClick={() => edit(m, c)}>
                        <Link2 size={14} />{t(m.item ? 'manage.editFile' : 'manage.details')}
                      </button>}
                    </div>
                    {(m.item || m.owned) && <Requirements path={m.key} project={m.item?.project_link?.url ?? m.item?.link?.url ?? c.project} onFramework={onFramework} />}
                    {validate(m)}
                  </li>
                ))}
              </ul>}
            </ModCard>
          })}
        </ul>
      )}
      {removing && <Dialog open required={removeBusy}
        title={nl ? `${removing.name} verwijderen?` : `Remove ${removing.name}?`}
        onClose={() => setRemoving(null)} actions={<>
          <button type="button" className="btn-ghost" disabled={removeBusy} onClick={() => setRemoving(null)}>{t('common.cancel')}</button>
          <button type="button" className="btn-link danger" disabled={removeBusy} onClick={() => void removeProject()}>
            {nl ? 'Verwijderen' : 'Remove mod'}
          </button>
        </>}>
        <p>{nl ? 'Verwijder de downloads, uitgepakte bestanden en gekoppelde modbronnen uit VIsta.' :
          'Remove this project’s downloads, staged files, and linked mod sources from VIsta.'}</p>
        {removeError && <small className="managed-warning" role="alert">{removeError}</small>}
      </Dialog>}
      {installId && <ScriptDialog scripts={scripts} />}
      {installId && recording && <VersionDialog name={recording.title} version={recording.version} onClose={() => setRecording(null)} onSave={async version => {
        if (recording.item) await api.saveVersion(installId, recording.item, version)
        else await api.savePackageVersion(installId, recording.key, version)
        void client.invalidateQueries({ queryKey: keys.frameworks })
        await client.invalidateQueries({ queryKey: recording.item ? [...keys.manage, installId] : [...keys.installed, installId] })
      }} />}
      {installId && editingProject && <MatchDialog group={editingProject} onChecked={onChecked} onClose={() => setEditingProject(null)} onSave={async link => {
        await api.saveProjectMatch(installId, editingProject.url, editingProject.files, link)
        void client.invalidateQueries({ queryKey: keys.frameworks })
        await client.invalidateQueries({ queryKey: [...keys.manage, installId] })
      }} />}
      {installId && editing && <MatchDialog item={editing} onChecked={onChecked} onClose={() => setEditing(null)} onSave={async link => {
        await api.saveMatch(installId, editing, link)
        void client.invalidateQueries({ queryKey: keys.frameworks })
        await client.invalidateQueries({ queryKey: [...keys.manage, installId] })
      }} />}
    </div>
  )
}
