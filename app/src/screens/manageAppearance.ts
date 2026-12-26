import type { CatalogMod, ModAppearance, RepositoryLinks } from '../api'
import { canonicalProject, matchProject } from '../manage.ts'
import type { Card } from './manageProjects'

export interface CardAppearance {
  key: string
  original?: string
  alias?: string
  revision?: string
}

// Resolve only after grouping. Never use a display name to identify a file,
// infer a project or choose between two sources for the same repository.
export function manageAppearances(cards: Card[], mods: CatalogMod[], links: RepositoryLinks[] | undefined,
  overrides: Record<string, ModAppearance> | undefined) {
  const byProject = new Map<string, string | null>()
  const names = new Map<string, string>()
  for (const { key, entry } of mods) {
    names.set(key, entry.name)
    const id = canonicalProject(entry.homepage ?? '', links)
    if (id) byProject.set(id, byProject.has(id) ? null : key)
  }

  function identify(card: Card) {
    if (!card.item && !card.members) return card.key
    const keys = new Set(card.packages?.map(p => p.key))
    for (const member of card.members ?? []) {
      if (member.owned) keys.add(member.key)
    }
    if (keys.size > 0) return keys.size === 1 ? [...keys][0] : undefined
    if (card.item && !matchProject(card.project ?? null, [card.item], links)) return
    const id = canonicalProject(card.project ?? '', links)
    if (id) return byProject.get(id)
  }

  const byCard = new Map<Card, CardAppearance>()
  for (const card of cards) {
    const key = identify(card)
    if (!key) continue
    const appearance = overrides?.[key]
    byCard.set(card, {
      key, original: names.get(key), alias: appearance?.name ?? undefined,
      revision: appearance?.image_revision ?? undefined,
    })
  }
  return byCard
}

export function matchesAppearance(appearance: CardAppearance | undefined, term: string) {
  return !!(appearance?.alias?.toLowerCase().includes(term) || appearance?.original?.toLowerCase().includes(term))
}
