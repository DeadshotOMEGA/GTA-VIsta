import {invoke} from '@tauri-apps/api/core'
import {useQueryClient} from '@tanstack/react-query'
import {keys} from './keys'
import {useWords} from './projectText'
import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { sourceError, type Catalog, type SourceView, type UiError } from '../api'
import { localTime, networkMessage } from '../network'
import { useDeadline } from './deadline'
import { useNetworkState, useRefreshCatalog } from './data'

/** Discover and Settings use the same local status and targeted retry. */
export function useSourceRefresh(catalog?: Catalog) {
  const { t, i18n } = useTranslation()
  const refresh = useRefreshCatalog()
  const client=useQueryClient()
  const w=useWords()
  async function decide(ids:string[],action:'dismiss'|'restore'|'review'|'reopen'){
    setError(null)
    setBusy('decisions')
    try{
      for(const id of ids){
        const occurrence=catalog?.source_status?.find(s=>s.source_id===id)?.review?.occurrence
        await invoke('source_decision',{id,occurrence:occurrence??0,action})
      }
    }catch(e){setError(sourceError(e))}
    finally{await client.invalidateQueries({queryKey:keys.catalog});setBusy(null)}
  }
  const { data } = useNetworkState()
  const [busy, setBusy] = useState<string | null>(null)
  const [error, setError] = useState<UiError | null>(null)
  const now = useDeadline([
    ...(data?.usage ?? []).map(r => r.retry_at),
    ...(data?.pending ?? []).map(p => p.retry_at),
    ...(catalog?.problems ?? []).map(p => p.network?.retry_at),
  ])
  const retry = async (id?: string) => {
    setBusy(id ?? '')
    setError(null)
    try {
      await refresh(id)
    } catch (e) {
      setError(sourceError(e))
    } finally {
      setBusy(null)
    }
  }

  function status(id: string, type?: SourceView['kind']) {
    const problem = catalog?.problems.find(p => p.source_id === id)
    const source = catalog?.source_status?.find(s => s.source_id === id)
    const queued = data?.pending.find(p => p.source_id === id)
    const host = type === 'github' ? 'api.github.com' : type === 'gitea' ? 'git.gtahub.st' : undefined
    const provider = host ? data?.usage.find(r => r.host === host && r.resource === 'core') : undefined
    const retryAt = Math.max(provider?.retry_at ?? 0, problem?.network?.retry_at ?? 0, queued?.retry_at ?? 0)
    const blocked = retryAt > now
    const cached = (source?.stale || problem) && (source?.checked_at || (id === 'official' && catalog?.generated)
      || catalog?.mods.some(m => m.source_id === id))
    const checked = source?.checked_at && t('usage.checked', { time: localTime(source.checked_at, i18n.language) })
    const info = [
      cached && t('usage.cached'),
      checked || t('usage.unchecked'),
      queued ? t('usage.autoRetry') : !problem && blocked && t('usage.resume', { time: localTime(retryAt, i18n.language) }),
    ].filter(Boolean).join(' · ')
    const review=source?.review
    const labels:Record<string,string>={
      no_releases:w('No releases published','Geen uitgaven gepubliceerd'),
      unsupported_download:w('No supported download','Geen ondersteunde download'),
      missing_release:w('Previously available release missing','Eerder beschikbare uitgave ontbreekt'),
      checking_release:w('Checking release availability','Beschikbaarheid controleren'),
      not_found:w('Repository unavailable','Repository niet beschikbaar'),
      forbidden:w('Repository unavailable','Repository niet beschikbaar'),
    }
    const noPackage = review?.problem === 'no_releases' || review?.problem === 'unsupported_download'
    const message = noPackage ? labels[review.problem!] : problem && (labels[review?.problem??'']??networkMessage(t, problem, i18n.language)
      ?? t('errors.' + sourceError(problem).kind, { defaultValue: t('errors.sources') }))
    return { review,info, message, blocked, cached, queued, problem, noPackage }
  }

  return { busy, retry, error, status,decide }
}
