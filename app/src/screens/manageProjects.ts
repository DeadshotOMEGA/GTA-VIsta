import type { CatalogMod, ManagedItem, ModLink, PackageInfo, RepositoryLinks } from '../api'
import type { FrameworkReport, Rules } from '../frameworks'
import { pathKey } from '../diagnostics.ts'
import { matchStatus, projectVersion, repositoriesFor, repositoryRoot } from '../manage.ts'
import { compareReleases, isNewerRelease, latestVersion } from '../releases.ts'

export const priority = { changed: 0, update: 1, suggested: 2, unreadable: 3, linked: 4, detected: 4, saved: 5, source: 6, unmatched: 7 }
export interface ProjectDetails {
  name: string
  url: string
  files: { path: string; sha256: string }[]
  version: string | null
  method: ModLink['method'] | 'mixed' | null
  installer?: string
  installerUrl: string | null
  saved: boolean
  changed: boolean
}

export type Card = {
  review?: import('../review').ProjectReview
  game?: string
  portable?: import('../portable').AppRecord
  item?: ManagedItem
  packages?: PackageInfo[]
  owned?: boolean
  key: string
  title: string
  subtitle: string
  enabled: boolean
  version: string | null
  latest?: string | null
  status: keyof typeof priority
  project?: string
  members?: Card[]
  details?: ProjectDetails
  mixed?: boolean
  reported?: string
  component?: Pick<FrameworkReport['components'][number], 'name' | 'version'>
}

export function fileCard(item: ManagedItem, checked?: string | null, links?: RepositoryLinks[]): Card {
  return {
    item,
    key: item.path,
    title: item.name.replace(/\.[^.]+$/, '').replace(/^./, c => c.toUpperCase()),
    subtitle: item.path.replace(/^\{exe\}\//, '').replace(/^\{mods\}/, 'mods'),
    enabled: item.enabled,
    version: projectVersion(item),
    ...matchStatus(item, checked, links),
  }
}

export function matchesQuery(card: Card, term: string, links?: RepositoryLinks[]): boolean {
  return !term || [card.title, card.subtitle, card.project, card.version, card.latest, card.reported, card.component?.version,
    card.details?.method, card.details?.installer, card.details?.installerUrl, card.item?.project_link?.installer_url, card.item?.link?.installer_url,
    ...Object.values(repositoriesFor(links, card.project) ?? {}),
    ...(card.packages?.flatMap(p => [p.name, p.filename, p.version, ...p.files]) ?? []),
    ...(card.item?.candidates.map(r => r.url) ?? [])].some(text => text?.toLowerCase().includes(term))
    || !!card.members?.some(member => matchesQuery(member, term, links))
}

// Only these reviewed helpers share the main mod's project. A rule's dependencies
// or documentation links alone do not establish membership.
const companion: Record<string, string> = {
  'wardrobe-row': 'wardrobe-studio',
  'wardrobe-archives': 'wardrobe-studio',
  'extendedshops-icon': 'extendedshops',
  'fishing-keep': 'fishing-reimagined',
  'fishing-weight': 'fishing-reimagined',
}

interface Context {
  report?: FrameworkReport
  rules?: Rules
  links?: RepositoryLinks[]
  mods?: CatalogMod[]
  checked?: Record<string, string | null>
}

function distinctVersions(versions: (string | null | undefined)[]) {
  const known: string[] = []
  for (const version of versions) {
    if (version && !known.some(v => v === version || compareReleases(v, version) === 0)) known.push(version)
  }
  return known
}

/** Build a view only. Nothing in a group becomes a saved link, installation or file operation. */
export function projectCards(cards: Card[], { report, rules, links, mods, checked }: Context): Card[] {
  const root = (url?: string | null) => repositoryRoot(repositoriesFor(links, url)?.primary_url ?? url ?? '')
  const components = report?.components ?? []
  const parts = new Map(components.filter(c => c.path).map(c => [pathKey(c.path!), c]))
  const bundles = new Map(report?.bundle_files?.map(f => [pathKey(f.path), f]))
  const byRule = new Map<string, string>()
  const names = new Map<string, string>()
  for (const rule of [...(rules?.frameworks ?? []), ...(rules?.mods ?? [])]) {
    const project = root(rule.project ?? (rule.id === 'fishing-reimagined' ? rule.sources?.[0] : null))
    if (project) {
      byRule.set(rule.id, project)
      names.set(project.toLowerCase(), rule.name)
    }
  }
  const knownFiles = new Map<string, string>()
  for (const rule of rules?.mods ?? []) {
    const project = byRule.get(companion[rule.id] ?? rule.id)
    if (project) for (const name of rule.files) knownFiles.set(name.toLowerCase(), project)
  }
  function identify(card: Card) {
    const file = card.item
    if (!file) return root(card.project)
    if (!file.sha256) return
    if (file.changed) {
      // A new installer record can corroborate a replaced file. Keep the
      // warning until the user reviews this version of the project.
      const bundle = bundles.get(pathKey(file.path))
      if (bundle?.sha256 === file.sha256 && file.link && root(file.link.url)?.toLowerCase() === root(bundle.project)?.toLowerCase()) {
        return root(bundle.project)
      }
      return
    }
    if (file.project_link) return root(file.project_link.url)
    if (file.evidence === 'manifest_mismatch') return
    if (file.link) return root(file.link.url)
    if (report?.issues.some(i => i.id.startsWith('mismatch:') && i.path && pathKey(i.path) === pathKey(file.path))) return
    const hashes = file.candidates.filter(c => c.reason === 'hash')
    const verified = hashes.length ? hashes : file.candidates.filter(c => c.reason === 'manifest')
    if (verified.length) {
      const project = root(verified[0].url)
      return project && verified.every(c => root(c.url)?.toLowerCase() === project.toLowerCase()) ? project : null
    }
    const key = pathKey(file.path)
    const manifest = bundles.get(key)
    if (manifest) return manifest.sha256 === file.sha256 ? root(manifest.project) : null
    const component = parts.get(key)
    if (component) {
      const parent = components.find(c => c.id === component.parent)
      return root(component.project ?? parent?.project)
    }
    // Avoid an identically named DLL inside another mod's companion directory.
    if (/^(?:\{mods\}|\{exe\}\/(?:plugins|scripts))\/[^/]+$/.test(key)) return knownFiles.get(file.name.toLowerCase())
  }

  const result: Card[] = []
  const groups = new Map<string, { project: string; members: Card[] }>()
  for (const card of cards) {
    const project = identify(card)
    if (!project) {
      result.push(card)
      continue
    }
    const id = project.toLowerCase()
    const group = groups.get(id) ?? { project, members: [] }
    group.members.push(card)
    groups.set(id, group)
  }
  for (const [id, { project, members }] of groups) {
    const files = members.filter(c => c.item || c.owned)
    const saved = files.find(c => c.item?.project_link)?.item?.project_link
    if (files.length < 2 && !saved) {
      result.push(...members)
      continue
    }
    const component = components.find(c => root(c.project)?.toLowerCase() === id && c.path && files.some(f => pathKey(f.key) === pathKey(c.path!)))
    const mod = mods?.find(m => root(m.entry.homepage)?.toLowerCase() === id)
    // A plugin's internal version can differ from its project's release.
    // Keep that observation on the specific row, out of update comparisons.
    const rows = members.map(member => {
      const item = member.item
      if (!item) return member
      const observed = report?.mods.find(row => pathKey(row.path) === pathKey(member.key))
      // Old manual annotations are kept for reset, never presented as a new file version.
      const component = parts.get(pathKey(member.key))
      const reported = component && !component.project && !component.parent
        ? component.version : item.evidence === 'recorded' ? null : observed?.version
      return reported && reported !== member.version ? { ...member, reported } : member
    })
    const title = names.get(id) ?? component?.name ?? mod?.entry.name ?? project.slice(project.lastIndexOf('/') + 1)
    const reviewed = files.flatMap(({ item }) => item?.sha256 ? [{ path: item.path, sha256: item.sha256 }] : [])
    // A staged installer is not proof that it was used. Only trust installed
    // bytes tied to this project or the player's recorded method.
    const setup = reviewed.flatMap(file => {
      const record = bundles.get(pathKey(file.path))
      return record?.sha256 === file.sha256 && root(record.project)?.toLowerCase() === id ? [record] : []
    })
    const versions = distinctVersions([...files.map(c => c.version), component?.version, ...setup.map(record => record.version)])
    const mixed = !saved && versions.length > 1
    const version = saved ? saved.version : mixed ? null : versions[0] ?? members.find(c => c.version)?.version ?? null
    const changed = files.some(c => c.item?.changed)
    const legacy = files.flatMap(c => c.item?.link && !c.item.changed ? [c.item.link] : [])
    const methods = [...new Set(legacy.map(l => l.method))]
    const method = saved?.method ?? (methods.length > 1 ? 'mixed' : methods[0] ?? setup.find(s => s.method)?.method ?? null)
    const defaults = repositoriesFor(links, project)
    const installerUrl = defaults ? defaults.installer_url : saved ? saved.installer_url : legacy.find(l => l.installer_url)?.installer_url ?? null
    const details: ProjectDetails = {
      name: title, url: project, files: reviewed, version, method, saved: !!saved, installerUrl, changed,
      installer: setup.find(record => record.method === method && record.installer)?.installer,
    }
    const releases = distinctVersions(members.filter(c => root(c.project)?.toLowerCase() === id).map(c => c.latest))
    const latest = checked?.[id] !== undefined ? checked[id] : (mod && latestVersion(mod.entry)?.version) ?? (releases.length === 1 ? releases[0] : null)
    const packages = members.flatMap(c => c.packages ?? [])
    const status = changed ? 'changed' : isNewerRelease(latest, version) ? 'update'
      : files.every(c => c.item?.project_link || c.item?.link || c.owned) ? 'linked' : 'detected'
    result.push({
      key: 'project:' + id, project, members: rows, version, mixed, latest, status,
      title, details,
      subtitle: '', enabled: files.some(c => c.enabled), packages: packages.length ? packages : undefined,
    })
  }
  return result
}
