import {projectReview,type ProjectReview} from '../review'
import { checkTransferredGuide } from './refresh'
import { canonicalProject, repositoryRoot } from '../manage'
import { useApps } from './portable'
import { application, pluginChecks, suggestion } from '../portable'
import { useMemo, useRef, useState } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import {
  api, latestVersion, toUiError, tr,
  type CatalogMod, type Installed, type ModVersion, type PackageFolder, type PackageInfo, type UiError,
} from '../api'
import { keys, useCatalog, useFrameworks, useManagedFiles, usePackages, useRepositories, useRules, useSources } from './data'
import { installedMatch, projectVersion, repositoriesFor } from '../manage'
import { useInstallation } from './useInstallation'
import { useLargeStage } from './useLargeStage'
import { verifiedFinding } from '../installation'
import { dependenciesFor } from '../dependencies'
import { installationMethod, matchesAsset, releaseFilename, zipFilename } from '../library'

export type DownloadNotice =
  | { busy: true; label: string; title: string }
  | { busy: false; label: string; title: string; detail: string; error?: UiError; local?: () => void; filename?: string; redownload?: () => void }

export interface DownloadState {
  review?:ProjectReview
  /** undefined = absent, null = installed with unknown version. */
  installed: string | null | undefined
  installedAt?: string | null
  observed?: boolean
  /** Usable saved packages across all releases, newest download first. */
  saved: readonly PackageInfo[]
  version?: string
  current?: PackageInfo
  staged?: PackageInfo
  pinned: boolean
  stale: boolean
  requirementBlocked: boolean
  locked: boolean
  hasGame: boolean
  method?: string
  pluginWarning?: boolean
  appUnavailable?: boolean
  portable?: boolean
  appOwner?: 'application'|'assisted'|'manual'
  overrideMethod?: string
  download: () => void
  zip?: { filename: string; pick: () => void }
  stage: () => void
  openStaging?: () => void
  openDownload?: () => void
}

export type Downloads = ReturnType<typeof useDownloads>

/** One transfer controller shared by the library and the drawer. */
export function useDownloads(installed: Installed | null | undefined) {
  const { t,i18n } = useTranslation()
  const client = useQueryClient()
  const tracking = useInstallation()
  const reviewStage = useLargeStage()
  const packages = usePackages()
  const apps = useApps(true)
  const catalog = useCatalog().data
  const sources = useSources().data
  const frameworks = useFrameworks()
  const rules = useRules()
  const busy = useRef(false)
  const staleSources = new Set([
    ...(catalog?.source_status ?? []).filter(s => s.stale).map(s => s.source_id),
    ...(catalog?.problems ?? []).map(p => p.source_id),
  ])
  const files = useManagedFiles()
  const repositories = useRepositories()
  const [notice, setNotice] = useState<DownloadNotice | null>(null)

  const byMod = useMemo(() => {
    const grouped = new Map<string, PackageInfo[]>()
    for (const pkg of packages.data ?? []) {
      if (!pkg.downloads && pkg.status !== 'staged') continue
      const saved = grouped.get(pkg.key)
      if (saved) saved.push(pkg)
      else grouped.set(pkg.key, [pkg])
    }
    return grouped
  }, [packages.data])

  const findingFor = (mod: CatalogMod) => installed ? verifiedFinding(tracking.records, mod.entry.homepage, repositories.data) : undefined

  const matchFor = (mod: CatalogMod) => installed && !files.isError && files.data
    ? installedMatch(mod, files.data, repositories.data) : undefined

  function installedVersion(mod: CatalogMod, finding: ReturnType<typeof findingFor>, file: ReturnType<typeof matchFor>) {
    if (!installed) return undefined
    const owned = installed.state.mods[mod.key]
    if (owned) return owned.version
    return file ? projectVersion(file) ?? finding?.version ?? null : installed.package_versions?.[mod.key] ?? finding?.version
  }

  async function transfer(mod: CatalogMod, release: ModVersion, saved?: PackageInfo, local = false) {
    if (busy.current) return
    busy.current = true
    const { version, asset } = release
    const label = `${mod.entry.name} · ${version}`
    const zip = zipFilename(asset.url)
    const pick = () => void transfer(mod, release, undefined, true)
    setNotice({ busy: true, label, title: t(local ? 'download.importing' : saved ? 'download.staging' : 'download.inProgress') })
    try {
      // The Stage action is always offline, even if this archive has changed.
      const pkg = saved ? await api.stageDownload(saved.id) : local
        ? await api.localRelease(mod.key, version, asset,release.identity) : await api.downloadMod(mod.key, version, asset,release.identity)
      if (pkg?.stage_review) setNotice(null)
      const result = pkg && await reviewStage(pkg)
      if (!result) return setNotice(null)
      const project = repositoryRoot(mod.entry.homepage ?? '')
      if (project) {
        const text=release.changelog ? tr(release.changelog,i18n.language) : ''
        // Advice is optional. Never delay or fail a successful transfer.
        void checkTransferredGuide(client,project,result,text).catch(()=>undefined)
      }
      client.setQueryData<PackageInfo[]>(keys.packages, (prev = []) => [result, ...prev.filter(p => p.id !== result.id)])
      setNotice(!result.stage_error ? null : {
        busy: false, label, title: t('download.stageFailed'), detail: result.stage_error ?? '',
        filename: zip, local: zip ? pick : undefined,
      })
    } catch (e) {
      const error = toUiError(e)
      const filename = releaseFilename(asset.url)
      const canPick = !error.limit_mib && (!!zip || (!saved && (
        local || !!error.network || ['network', 'not_found', 'download_corrupt'].includes(error.kind)
      )))
      setNotice({
        busy: false, label, title: t(local ? 'download.importFailed' : saved ? 'download.retryFailed' : 'download.failed'), detail: error.detail, error,
        filename: canPick ? filename : undefined,
        local: canPick ? pick : undefined,
        redownload: saved && error.kind === 'download_corrupt' ? () => void transfer(mod, release) : undefined,
      })
    } finally {
      busy.current = false
      if (!frameworks.data?.inventory) void tracking.rescan()
      // The new payload can identify existing files. No game actions or boot refresh.
      void client.invalidateQueries({ queryKey: keys.packages })
      void client.invalidateQueries({ queryKey: keys.manage })
      void client.invalidateQueries({ queryKey: keys.frameworks }, { cancelRefetch: false })
    }
  }

  async function open(pkg: PackageInfo, folder: PackageFolder) {
    try {
      await api.openPackage(pkg.id, folder)
    } catch (e) {
      setNotice({
        busy: false, label: `${pkg.name} · ${pkg.version}`, title: t('download.openFailed'), detail: toUiError(e).detail,
      })
      void client.invalidateQueries({ queryKey: keys.packages })
    }
  }

  function forMod(mod: CatalogMod, selected?: ModVersion): DownloadState {
    const release = selected ?? latestVersion(mod.entry)
    const saved = byMod.get(mod.key)
    const current = release && saved?.find(p => matchesAsset(p, mod.key, release))
    const zip = release && zipFilename(release.asset.url)
    const file = matchFor(mod)
    const finding = findingFor(mod)
    const app = application(apps.data, repositoriesFor(repositories.data,mod.entry.homepage ?? '')?.primary_url ?? mod.entry.homepage)
    const present = app?.active && app.status !== 'missing' && app.status !== 'incomplete'
    const local = present ? app.version ?? null : app?.active ? (file || finding ? null : undefined) : installedVersion(mod, finding, file)
    const guess = apps.enabled ? suggestion(mod.entry.homepage??'',current) : 'auto'
    const override = !app?.active ? current?.inspection?.override_method ?? app?.method : app.method
    const method = override && override !== 'auto' ? override : guess.startsWith('portable') ? guess : undefined
    const requirements = dependenciesFor(frameworks.isError ? undefined : frameworks.data,
      rules.data, repositories.data, undefined, mod.entry.homepage, mod)
    const owned = installed?.state.mods[mod.key]
    const sameRelease = finding && local?.replace(/^v(?=\d)/i, '') === finding.version?.replace(/^v(?=\d)/i, '')
    const blocked=!!installed && (requirements.status === 'missing' || requirements.status === 'conflict')
    const pinned=!!installed?.state.pinned?.includes(mod.key)
    const fit=installed?mod.fit?.[installed.build_id]:undefined
    const newest=latestVersion(mod.entry)
    const sourceId = mod.source_id || sources?.find(s=>s.enabled && s.project &&
      canonicalProject(s.project,repositories.data)===canonicalProject(mod.entry.homepage,repositories.data))?.id
    const review=projectReview({mod,links:repositories.data,rows:files.data??[],history:tracking.records,
      inventory:frameworks.data?.inventory,saved:saved??[],installed:local,status:catalog?.source_status?.find(s=>s.source_id===sourceId),
      fit,blocked,pinned,app,game:frameworks.data?.install_id,dependencies:JSON.stringify(requirements.dependencies),
      ready:!!installed&&files.isSuccess&&tracking.reportStatus==='success'&&!frameworks.isError&&!!packages.data,
      compatible:requirements.dependencies.filter(d=>d.status==='satisfied').map(d=>requirements.find(d.provider??d.id)).flatMap(c=>c?.path&&c.version?[{path:c.path,version:c.version}]:[]),
      warning:catalog?.safety_warnings?.[mod.key]??Object.values(newest?.changelog??{}).find(s=>/release (?:has been |is )?withdrawn|do not (?:run|install|use) (?:this |the )?(?:installer|release|version)/i.test(s))})
    return {
      review,
      installed: review.installed,
      saved: saved ?? [],
      installedAt: present ? (app.active?.receipt ? app.active.confirmed_at : null) : owned?.installed_at ?? (sameRelease ? finding.installed_at : null),
      observed: !owned && sameRelease && !!finding.started_at,
      pinned: !!installed?.state.pinned?.includes(mod.key),
      stale: staleSources.has(sourceId??''),
      hasGame: !!installed && tracking.enabled,
      locked: tracking.locked,
      requirementBlocked: !!installed && (requirements.status === 'missing' || requirements.status === 'conflict'),
      portable: method?.startsWith('portable'),
      appOwner: present ? app.owner : undefined,
      overrideMethod: override !== 'auto' ? override : undefined,
      appUnavailable: !!app?.active && !present,
      pluginWarning: !!app?.active && (app.status==='missing'||app.status==='incomplete'||app.changed||pluginChecks(app,frameworks.data?.inventory,frameworks.data?.install_id).some(c=>c.state!=='match')),
      method: method ?? installationMethod(current ? [current] : [], file?.project_link?.method, file?.link?.method,
        sameRelease ? finding.method : null),
      version: release?.version,
      current,
      zip: release && zip && (!current?.downloads || current.stage_error) ? {
        filename: zip,
        pick() {
          if (!notice) void transfer(mod, release, undefined, true)
        },
      } : undefined,
      staged: current?.status === 'staged' ? current : undefined,
      download() {
        if (release && !notice && !current?.downloads) void transfer(mod, release)
      },
      stage() {
        if (release && !notice && current?.downloads && current.status !== 'staged') void transfer(mod, release, current)
      },
      openStaging: current?.status === 'staged' ? () => void open(current, 'staging') : undefined,
      openDownload: current?.downloads ? () => void open(current, 'downloads') : undefined,
    }
  }

  const close = () => setNotice(null)
  const inventory = installed
    ? [packages.status, files.status, repositories.status, tracking.reportStatus]
    : [packages.status]

  if (apps.enabled) inventory.push(apps.status)
  function rescan() {
    if (apps.enabled) void apps.refetch()
    void packages.refetch()
    if (!frameworks.data?.inventory) void tracking.rescan()
    if (installed) {
      if (!frameworks.data?.inventory && !frameworks.isError) void files.refetch()
      void frameworks.refetch({ cancelRefetch: false })
      if (repositories.isError) void repositories.refetch()
    }
  }
  // A linked repository can have local evidence before it publishes a usable release.
  const byProject = new Map(catalog?.mods.flatMap(m => {
    const project = canonicalProject(m.entry.homepage, repositories.data)
    return project ? [[project, m] as const] : []
  }))
  const localProjects = new Map<string,CatalogMod>()
  function projectMod(url:string):CatalogMod {
    const project = canonicalProject(url,repositories.data) ?? url
    const found = byProject.get(project) ?? localProjects.get(project)
    if (found) return found
    const name = url.split('/').pop() || url
    const local:CatalogMod = { key:project,source_id:'',source_name:url,trust:'unverified',
      entry:{ id:project,name,author:'',homepage:url,license:'',kind:'mod',category:[],summary:{},
        description:{},how_to_use:{},images:[],claims:{files:[],hotkeys:[]},requires:[],conflicts:[],versions:[] } }
    localProjects.set(project,local)
    return local
  }
  if (installed) {
    for (const file of files.data ?? []) {
      const link = file.project_link ?? file.link
      if (link) projectMod(link.url)
    }
    for (const app of apps.data ?? []) if(app.active && app.project) projectMod(app.project)
  }
  return { forMod, projectMod, localProjects, notice, close, rescan, inventory }
}
