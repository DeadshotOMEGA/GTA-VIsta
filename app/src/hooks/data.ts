import { useIsFetching, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useCallback, useMemo, useState } from 'react'
import { withDiagnostics } from '../diagnostics'
import { scanIssueSummary } from '../keyBindings'
import { isNewerRelease } from '../releases'
import { api, latestVersion, type Catalog, type CatalogMod, type Installed, type Fit, type ModEntry } from '../api'

import { checkFrameworks } from './refresh'
export { useRefreshCatalog, useNetworkState } from './refresh'
export { repositoriesFor } from '../manage'

import { keys } from './keys'
export { keys }

/** Source configuration is local and can include projects without a cached release. */
export function useSources() {
  return useQuery({ queryKey: keys.sources, queryFn: api.sources })
}

export function useRepositories() {
  return useQuery({ queryKey: keys.repositories, queryFn: api.repositories, staleTime: Infinity })
}

export function useBoot() {
  return useQuery({ queryKey: keys.boot, queryFn: api.bootstrap, staleTime: Infinity })
}

// Window focus, navigation and game changes only reproject verified local data.
export function useCatalog(enabled = true) {
  const loading = useIsFetching({ queryKey: ['refresh-catalog'] }) > 0
  const query = useQuery({
    queryKey: keys.catalog, queryFn: () => api.catalog(), enabled, staleTime: Infinity,
  })
  return { ...query, isFetching: query.isFetching || loading }
}

// Never expose the previously selected game's state after switching or removing a game.
export function useInstalled(enabled = true) {
  const active = useBoot().data?.active
  return useQuery({ queryKey: [...keys.installed, active], queryFn: api.installed, enabled: enabled && !!active, staleTime: 0, gcTime: 0 })
}

// All ordinary game changes already invalidate the frameworks prefix. Only read cached checks here.
export const diagnosticsKey = (active?: string | null) => [...keys.frameworks, active, 'diagnostics'] as const

export function useDiagnosticResults() {
  const active = useBoot().data?.active
  return useQuery({
    queryKey: diagnosticsKey(active), queryFn: () => api.diagnosticResults(active!),
    enabled: !!active, retry: false, gcTime: 0, staleTime: 60_000, refetchOnWindowFocus: 'always',
  })
}

/** A shared offline snapshot. Each game has separate results, including during navigation. */
export function useGameScan() {
  const active = useBoot().data?.active
  return useQuery({
    queryKey: [...keys.frameworks, active], queryFn: () => api.frameworks(active!),
    enabled: !!active, retry: false, gcTime: 0, staleTime: 60_000, refetchOnWindowFocus: 'always',
  })
}

export function useFrameworks() {
  const scan = useGameScan()
  const saved = useDiagnosticResults()
  const current = saved.isError || saved.isFetching ? undefined : saved.data
  const data = useMemo(() => withDiagnostics(scan.data, current), [scan.data, current])
  return { ...scan, data }
}

/** Both the navigation badge and the page use this single offline projection. */
export function useBindings(scan: ReturnType<typeof useFrameworks>) {
  const active = useBoot().data?.active
  const current = scan.data?.install_id === active && !scan.isError ? scan.data : undefined
  const revision = current?.binding_revision
  const queryKey = ['local-bindings', active, revision]
  const client = useQueryClient()
  const query = useQuery({
    queryKey, queryFn: () => api.scanBindings(active!, revision!),
    enabled: !!active && !!revision, staleTime: Infinity, retry: false, gcTime: 0,
  })
  const data = query.data
  const valid = data && data.install_id === active && data.revision === revision && data.fingerprint === current?.fingerprint
  const changeIgnored = useMutation({
    mutationFn: async ({ file, ignore }: { file: string; ignore: boolean }) => {
      if (!data || !valid) throw new Error('keyBindings.stale')
      const updated = await api.ignoreBindingScanFile(data.install_id, data.revision, file, ignore)
      if (updated.install_id !== data.install_id || updated.revision !== data.revision || updated.fingerprint !== data.fingerprint)
        throw new Error('keyBindings.stale')
      client.setQueryData(queryKey, updated)
    },
  })
  const [history, setHistory] = useState<{
    install: typeof active
    revision?: string
    scannedAt?: string
    summary: ReturnType<typeof scanIssueSummary>
    repeated: boolean
  }>({ install: active, summary: null, repeated: false })
  if (valid && (history.revision !== data.revision || history.scannedAt !== data.scanned_at)) {
    const summary = data.complete ? null : scanIssueSummary(data)
    const repeated = !!summary && history.install === active && history.revision !== data.revision && summary.signature === history.summary?.signature
    setHistory({ install: active, revision: data.revision, scannedAt: data.scanned_at, summary, repeated })
  } else if (history.install !== active) {
    setHistory({ install: active, summary: null, repeated: false })
  }
  return {
    data: valid ? data : undefined, queryKey,
    scanIssueCount: history.summary?.count,
    repeatedScanIssues: history.repeated,
    changeIgnored: changeIgnored.mutateAsync,
    busy: scan.isFetching || query.isFetching || changeIgnored.isPending,
    error: scan.isError || query.isError || (!!current && !revision) || (!!data && !valid),
    rescan: () => void scan.refetch({ cancelRefetch: false }),
  }
}

export function useRules() {
  return useQuery({ queryKey: keys.rules, queryFn: api.frameworkRules, staleTime: Infinity, retry: false })
}

export function useFrameworkReleases() {
  const active = useBoot().data?.active
  const client = useQueryClient()
  const key = [...keys.releases, active]
  const cached = useQuery({ queryKey: key, queryFn: api.frameworkReleases, enabled: !!active, staleTime: Infinity, retry: false })
  const check = useMutation({
    mutationFn: () => checkFrameworks(client, active!),
  })
  return {
    data: cached.data, refetch: () => check.mutate(), isFetching: check.isPending || cached.isFetching,
    isError: check.isError || (cached.isError && !check.isSuccess), error: check.error ?? cached.error,
  }
}

export function usePackages() {
  return useQuery({ queryKey: keys.packages, queryFn: api.packages, staleTime: 0, refetchOnWindowFocus: true })
}

export function useManagedFiles() {
  const active = useBoot().data?.active
  const catalog = useCatalog()
  const installed = useInstalled()
  const scan = useGameScan()
  const inventory = scan.data?.inventory
  const fallback = useQuery({
    queryKey: [...keys.manage, active, catalog.dataUpdatedAt],
    queryFn: () => api.manageScan(active!),
    enabled: scan.isSuccess && !inventory && !!active && !!installed.data && !installed.data.repair.roots_missing && !catalog.isPending,
    retry: false,
    gcTime: 0,
    refetchOnMount: 'always',
  })
  // Older reports do not include the shared inventory.
  if (!inventory && scan.isSuccess) return fallback
  const unavailable = scan.isError || inventory?.managed === null
  return {
    ...scan, data: inventory?.managed ?? undefined, isError: unavailable,
    status: unavailable ? 'error' as const : scan.status,
    error: scan.error ?? (unavailable ? new Error(inventory?.warnings.join(' · ')) : null),
  }
}

/** Refreshes what changes after an action on mods. */
export function useRefresh() {
  const qc = useQueryClient()
  return useCallback(
    (what: { catalog?: boolean; boot?: boolean } = {}) => {
      void qc.invalidateQueries({ queryKey: keys.installed })
      void qc.invalidateQueries({ queryKey: keys.lists })
      void qc.invalidateQueries({ queryKey: ['installation-report'] })
      void qc.invalidateQueries({ queryKey: keys.manage })
      void qc.invalidateQueries({ queryKey: keys.frameworks })
      void qc.invalidateQueries({ queryKey: keys.packages })
      if (what.catalog) void qc.invalidateQueries({ queryKey: keys.catalog })
      if (what.boot) void qc.invalidateQueries({ queryKey: keys.boot })
    },
    [qc],
  )
}

export type ModStatus = 'none' | 'installed' | 'update'

export function modStatus(mod: CatalogMod, installed: Installed | null | undefined): ModStatus {
  const im = installed?.state.mods[mod.key]
  if (!im) return 'none'
  if (installed?.state.pinned?.includes(mod.key)) return 'installed'
  const latest = latestVersion(mod.entry)
  if (latest && isNewerRelease(latest.version, im.version)) return 'update'
  return 'installed'
}

/** How well a mod fits the build, as the engine judged it (family members count, helpers too). */
export function modFit(mod: CatalogMod, buildId: string | undefined): Fit {
  return (buildId && mod.fit?.[buildId]) || { fit: 'untested' }
}

/** A mod that cannot be installed on this build, or is known not to work there. */
export function unavailable(f: Fit): boolean {
  return f.fit === 'broken' || f.fit === 'impossible'
}

export function buildName(catalog: Catalog | undefined, id: string | undefined): string {
  return catalog?.builds.find((b) => b.id === id)?.name ?? id ?? ''
}

export type PopTier = 'hot' | 'popular' | 'rising' | 'new' | 'quiet'

export interface Popularity {
  score: number
  tier: PopTier
  stars?: number
  forks?: number
  downloads?: number
  /** For mods that do not live on GitHub: the numbers of the site they live on. */
  external?: ModEntry['external_stats']
}

/**
 * One popularity number from what we know: GitHub downloads, stars and forks, or the numbers of the
 * site a mod lives on (filled in by a curator). A star or fork weighs more than a download, because
 * downloads also count updates.
 */
export function popularity(e: ModEntry, now = Date.now()): Popularity {
  const ext = e.external_stats
  const downloads = e.downloads ?? ext?.downloads
  const score = (downloads ?? 0) + 15 * (e.stars ?? 0) + 25 * (e.forks ?? 0) + 10 * (ext?.likes ?? 0)
  const since = e.repo_created ?? e.versions.map((v) => v.released).filter(Boolean).sort()[0]
  const ageDays = since ? Math.max(1, (now - Date.parse(since)) / 86_400_000) : 365
  let tier: PopTier = 'quiet'
  if (score >= 1500) tier = 'hot'
  else if (score >= 400) tier = 'popular'
  else if (ageDays <= 10 && score / ageDays >= 25) tier = 'rising'
  else if (ageDays <= 7) tier = 'new'
  return { score, tier, stars: e.stars, forks: e.forks, downloads: e.downloads, external: ext }
}

export function useModLists(enabled = true) {
  const active = useBoot().data?.active
  return useQuery({ queryKey: [...keys.lists, active], queryFn: api.modLists, enabled: enabled && !!active, staleTime: 0, gcTime: 0 })
}
