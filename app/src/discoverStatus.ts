import type { DownloadState } from './hooks/downloads'
import { isUpdate, type ReleaseState } from './releases.ts'

export const statusFilters = ['all', 'source', 'downloaded', 'staged', 'portable', 'installed', 'current', 'updates', 'review'] as const
export type StatusFilter = typeof statusFilters[number]
export type Inventory = 'checking' | 'unavailable' | 'ready'
export type CardStatus = NonNullable<ReleaseState> | 'portable' | 'source' | 'checking' | 'unavailable'

export function inventoryState(checks: ('pending' | 'error' | 'success')[]): Inventory {
  if (checks.includes('error')) return 'unavailable'
  return checks.includes('pending') ? 'checking' : 'ready'
}

export function emptyCounts(): Record<StatusFilter, number> {
  return { all: 0, source: 0, downloaded: 0, staged: 0, portable: 0, installed: 0, current: 0, updates: 0, review: 0 }
}

type Evidence = Pick<DownloadState, 'installed' | 'saved' | 'current' | 'version' | 'portableApplication'>

/** Filter by the furthest step reached across all releases of the project.
 * The exact current asset still controls the card's actions and update badges. */
export function discoverStatus(download: Evidence, state: ReleaseState, inventory: Inventory) {
  const filters: StatusFilter[] = ['all']
  const { installed, current, saved } = download
  const staged = current?.status === 'staged' ? current : saved.find(p => p.status === 'staged')
  const archive = current?.status === 'downloaded' && current.downloads
    ? current : saved.find(p => p.status === 'downloaded' && p.downloads)
  const local = [staged, archive].filter(pkg => pkg !== undefined)
  const storage = local[0]?.status
  if (download.portableApplication) {
    filters.push('portable')
    if (isUpdate(state)) filters.push('updates')
    const status: CardStatus = isUpdate(state) && state ? state : 'portable'
    return { filters, status, local }
  }
  if (installed !== undefined) {
    filters.push('installed')
    if (state === 'current') filters.push('current')
    if (isUpdate(state)) filters.push('updates')
  } else if (storage) {
    filters.push(storage)
  } else if (inventory === 'ready') {
    filters.push('source')
  }
  // A newer ZIP must not mask an earlier staged version or a compatibility warning.
  const status: CardStatus = state && state !== 'downloaded' && state !== 'staged'
    ? state : storage ?? (inventory === 'ready' ? 'source' : inventory)
  return { filters, status, local }
}
