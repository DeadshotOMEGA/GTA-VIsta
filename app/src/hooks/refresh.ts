import { useCallback, useEffect, useEffectEvent, useSyncExternalStore } from 'react'
import { type QueryClient, useQuery, useQueryClient } from '@tanstack/react-query'
import { api, toUiError, type Catalog, type CatalogMode, type ProjectInfo, type PackageInfo } from '../api'
import { dueSources, RetryQueue, SingleFlight, unixNow, type Check } from '../refresh'
import type { ApiUsage, NetworkError } from '../network'
import { useDeadline } from './deadline'
import { keys } from './keys'

const retries = new RetryQueue()
const flights = new SingleFlight()
const usageKey = ['api-usage'] as const
const updateUsage = (client: QueryClient) => client.invalidateQueries({ queryKey: usageKey })
const projectKey = (url: string) => ['project', url.toLowerCase()] as const
const notesKey = (url: string) => ['author-requirements', url] as const

export function useNetworkState() {
  const pending = useSyncExternalStore(retries.subscribe, retries.snapshot)
  const query = useQuery({ queryKey: usageKey, queryFn: api.apiUsage, staleTime: Infinity })
  return { ...query, data: query.data ? { usage: query.data, pending } : undefined }
}

async function refresh(client: QueryClient, mode: CatalogMode, id?: string) {
  await client.fetchQuery({
    queryKey: ['refresh-catalog', mode, id], staleTime: 0, gcTime: 0, retry: false,
    queryFn: async () => {
      if (mode === 'releases') void client.invalidateQueries({ queryKey: ['portwatch'] })
      const data = await api.catalog(mode, id)
      const previous = client.getQueryData<Catalog>(keys.catalog)
      await client.cancelQueries({ queryKey: keys.catalog })
      client.setQueryData(keys.catalog, data)
      retries.reconcile(data, mode === 'releases' ? true : mode === 'source' ? id : undefined)
      void client.invalidateQueries({ queryKey: keys.frameworks })
      if (previous?.generated !== data.generated) {
        for (const queryKey of [keys.rules, keys.releases]) {
          void client.invalidateQueries({ queryKey })
        }
      }
      return true
    },
  }).finally(() => updateUsage(client))
}

export function useRefreshCatalog() {
  const client = useQueryClient()
  return useCallback((id?: string) => refresh(client, id ? 'source' : 'releases', id), [client])
}

export async function checkFrameworks(client: QueryClient, installId: string, only?: string) {
  const key = [...keys.releases, installId]
  const rows = await api.checkFrameworks(installId, only).finally(() => updateUsage(client))
  for (const row of rows) {
    if (!only || row.id === only) {
      retries.record({ type: 'framework', id: row.id, installId }, row.network, !only)
    }
  }
  await client.cancelQueries({ queryKey: key })
  client.setQueryData(key, rows)
}

// These queries stay disabled on mount. An explicit metadata check can outlive
// a dialog, but a different project URL can never inherit its result.
async function lookup(client: QueryClient, check: Extract<Check, { url: string }>, manual: boolean) {
  const { url } = check
  const run = async () => {
    if (check.type === 'project') return api.projectInfo(url)
    return api.checkRequirements(url, true)
  }
  await client.fetchQuery({
    queryKey: check.type === 'project' ? projectKey(url) : notesKey(url),
    queryFn: async () => {
      try {
        const value = await run()
        retries.record(check, value && 'network' in value ? value.network : null, manual)
        return value
      } catch (e) {
        retries.record(check, toUiError(e).network, manual)
        throw e
      }
    },
    staleTime: 0, retry: false,
  }).finally(() => updateUsage(client))
}

// Both the main release actions and a saved-package retry use this path.
export async function checkTransferredGuide(client:QueryClient,project:string,pkg:PackageInfo,text:string) {
  const id=pkg.status==='staged'?pkg.id:null
  const local=await api.packageGuidance(id,text).catch(()=>null)
  const parts=local && [...(local[0]?.documents.flatMap(([,guide])=>guide.parts)??[]),...local[1].parts]
  if (!parts?.some(p=>p.task==='install') || !parts.some(p=>p.task==='update')) await refreshGuidance(client,project)
}

// A successful transfer can refresh guidance independently of the offline stage.
// The backend also checks the on-disk TTL for projects with no mounted drawer.
export async function refreshGuidance(client: QueryClient, url: string) {
  const key = notesKey(url)
  const existing = client.getQueryState<import('../frameworks').AuthorRequirements>(key)
  if (existing?.fetchStatus === 'fetching') {
    await client.getQueryCache().find({ queryKey: key })?.promise?.catch(() => undefined)
  }
  const cached = client.getQueryData<import('../frameworks').AuthorRequirements>(key)
  if (cached?.guide && Date.parse(cached.checked_at) + 86400000 > Date.now()) return
  if ((toUiError(existing?.error).network?.retry_at ?? 0) > unixNow()) return
  await lookup(client, { type: 'requirements', url }, false).catch(() => undefined)
}

export function useProjectCheck(url: string, onChecked?: (info: ProjectInfo) => void) {
  const client = useQueryClient()
  const state = useQuery<ProjectInfo>({ queryKey: projectKey(url), enabled: false })
  const notify = useEffectEvent((data: ProjectInfo) => onChecked?.(data))
  useEffect(() => {
    if (state.data) notify(state.data)
  }, [state.data, state.dataUpdatedAt])
  const failure = state.error ?? state.data?.network
  const blocked = useBlocked(toUiError(failure).network ?? state.data?.network)
  return {
    info: state.data, checking: state.isFetching, failure, blocked,
    check: (target = url) => lookup(client, { type: 'project', url: target }, true).catch(() => undefined),
  }
}

function useBlocked(error?: NetworkError | null) {
  const until = error?.retry_at ?? 0
  return useDeadline([until]) < until
}

export function useAuthorNotes(url: string) {
  const client = useQueryClient()
  const saved = useQuery({ queryKey: notesKey(url), enabled: !!url, queryFn: () => api.checkRequirements(url, false),
    staleTime: Infinity, retry: false, refetchOnMount: false, retryOnMount: false })
  const blocked = useBlocked(toUiError(saved.error).network)
  return { ...saved, blocked, check: () => lookup(client, { type: 'requirements', url }, true).catch(() => undefined) }
}

async function resume(client: QueryClient, check: Check) {
  switch (check.type) {
    case 'source': return refresh(client, 'source_due', check.id)
    case 'framework': return checkFrameworks(client, check.installId, check.id)
    default: return lookup(client, check, false)
  }
}

async function maintain(client: QueryClient) {
  const current = client.getQueryData<Catalog>(keys.catalog)
  if (!current) return
  const now = unixNow()
  const due = dueSources(current, now)
  if (due.length && !current.problems.length) {
    await refresh(client, 'due')
  } else {
    for (const row of due) await refresh(client, 'source_due', row.source_id)
  }
  await retries.drain(unixNow(), client.getQueryData<ApiUsage[]>(usageKey) ?? [], task => resume(client, task))
}

// One scheduler for the whole window. All deadlines are wall-clock timestamps
// so waking from sleep never starts a new full cooldown.
export function useNetworkScheduler(catalog?: Catalog) {
  const client = useQueryClient()
  const pending = useSyncExternalStore(retries.subscribe, retries.snapshot)
  useQuery({ queryKey: usageKey, queryFn: api.apiUsage, staleTime: Infinity })
  useEffect(() => {
    if (catalog) retries.reconcile(catalog)
  }, [catalog])
  useEffect(() => {
    if (!catalog) return
    let disposed = false
    let timer: ReturnType<typeof setTimeout>
    function schedule(minDelay = 10) {
      if (disposed) return
      clearTimeout(timer)
      const rows = client.getQueryData<Catalog>(keys.catalog)?.source_status ?? []
      const next = Math.min(unixNow() + 60, ...rows.map(row => row.next_due_at ?? Infinity),
        retries.snapshot()[0]?.retry_at ?? Infinity)
      timer = setTimeout(wake, Math.max(minDelay, next * 1000 - Date.now()))
    }
    function wake() {
      void flights.run('maintenance', () => maintain(client)).then(() => schedule(1000), () => schedule(60_000))
    }
    const update = () => { void updateUsage(client) }
    const focus = () => { update(); wake() }
    schedule()
    window.addEventListener('usage-changed', update)
    window.addEventListener('focus', focus)
    window.addEventListener('online', focus)
    document.addEventListener('visibilitychange', focus)
    return () => {
      disposed = true
      clearTimeout(timer)
      window.removeEventListener('usage-changed', update)
      window.removeEventListener('focus', focus)
      window.removeEventListener('online', focus)
      document.removeEventListener('visibilitychange', focus)
    }
  }, [client, catalog, pending])
}
