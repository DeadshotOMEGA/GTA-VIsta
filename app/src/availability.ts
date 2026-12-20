import type { Catalog, Installed } from './api'

/** An empty signed catalog is a valid publication. Errors from optional sources are independent. */
export function catalogStatus(catalog: Catalog): 'unavailable' | 'cached' | 'verified' {
  if (!catalog.generated) return 'unavailable'
  if (catalog.offline) return 'cached'
  if (catalog.problems.some((p) => p.source_id === 'official')) return 'unavailable'
  return 'verified'
}

/** Cached query data can remain visible after a refresh error. Disable file operations in that case. */
export function canManageGame(query: { data?: Installed | null; isError: boolean }): boolean {
  return !!query.data && !query.isError && !query.data.repair.roots_missing
}
