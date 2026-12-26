import { isNewerRelease } from './releases.ts'
export { isNewerRelease } from './releases.ts'
import type { CatalogMod, ManagedItem, RepositoryLinks, SourceView } from './api'

interface SourceProject {
  url: string
  provider: string
  owner: string
  name: string
  enabled: boolean
}

/** Direct sources work before their first refresh. For a saved registry, only
 * individual projects in its cached catalog are link targets, never the index. */
export function addedProjects(sources: SourceView[], mods: CatalogMod[], filter = '') {
  const projects = new Map<string, SourceProject>()
  const registries = new Set<string>()
  function add(project: string | null | undefined, enabled: boolean) {
    const url = repositoryRoot(project ?? '')
    if (!url) return
    const key = url.toLowerCase()
    if (projects.get(key)?.enabled) return
    const [, , host, owner, name] = url.split('/')
    const provider = host === 'github.com' ? 'GitHub' : 'GTA Hub'
    projects.set(key, { url, provider, owner, name, enabled })
  }
  for (const source of sources) {
    if (source.kind === 'github' || source.kind === 'gitea') add(source.project, source.enabled)
    else if (source.enabled && (source.kind === 'registry' || source.kind === 'registry_signed')) registries.add(source.id)
  }
  for (const mod of mods) {
    if (registries.has(mod.source_id)) add(mod.entry.homepage, true)
  }
  const words = filter.trim().toLowerCase().split(/\s+/)
  return [...projects.values()]
    .filter(p => words.every(word => (p.provider + ' ' + p.url).toLowerCase().includes(word)))
    .sort((a, b) => Number(b.enabled) - Number(a.enabled) || a.name.localeCompare(b.name) || a.url.localeCompare(b.url))
}

function projectId(url: string) {
  return repositoryRoot(url)?.toLowerCase()
}

export function repositoriesFor(links: RepositoryLinks[] | undefined, url: string | null | undefined) {
  const id = projectId(url ?? '')
  return id ? links?.find(link => projectId(link.primary_url) === id || projectId(link.fallback_url ?? '') === id) : undefined
}

export function canonicalProject(url: string, links?: RepositoryLinks[]) {
  return projectId(repositoriesFor(links, url)?.primary_url ?? url)
}

/** A reviewed multi-file release can differ from a component's own build number. */
export function projectVersion(item: ManagedItem) {
  return item.project_link ? item.project_link.version : item.installed_version
}

/** Never count a name suggestion, a changed file or an ambiguous claim as an installation. */
export function installedMatch(mod: CatalogMod, files: ManagedItem[], links?: RepositoryLinks[]) {
  return matchProject(mod.entry.homepage, files, links)
}

export function matchProject(url: string | null, files: ManagedItem[], links?: RepositoryLinks[]) {
  const id = canonicalProject(url ?? '', links)
  if (!id) return
  const matches = files.filter(f => {
    if (f.changed || !f.sha256) return false
    const link = f.project_link ?? f.link
    if (link) return canonicalProject(link.url, links) === id
    if (f.evidence !== 'hash' && f.evidence !== 'manifest') return false
    const hashes = f.candidates.filter(c => c.reason === 'hash')
    const verified = hashes.length ? hashes : f.candidates.filter(c => c.reason === 'manifest')
    return verified.length > 0 && verified.every(c => canonicalProject(c.url, links) === id)
  })
  return matches.find(f => f.project_link) ?? matches.find(f => f.link && f.installed_version) ?? matches.find(f => f.installed_version) ?? matches[0]
}

export function matchStatus(item: ManagedItem, checked?: string | null, links?: RepositoryLinks[]) {
  const linked = (item.project_link ?? item.link)?.url
  const id = canonicalProject(linked ?? item.candidates[0]?.url ?? '', links)
  const sameMod = item.candidates.filter(c => id && canonicalProject(c.url, links) === id)
  const candidate = linked || sameMod.length === item.candidates.length
    ? sameMod.find(c => projectId(c.url) === id) ?? sameMod[0]
    : undefined
  const latest = checked === undefined ? candidate?.version ?? null : checked
  const status = item.sha256 === null ? 'unreadable'
    : item.changed ? 'changed'
    : !linked ? item.candidates.length ? 'suggested' : 'unmatched'
    : isNewerRelease(latest, projectVersion(item)) ? 'update' : 'linked'
  return { status, latest, project: linked ?? candidate?.url } as const
}

/** Normalize a project or release page without accepting asset, catalog or credential URLs. */
export function repositoryRoot(url: string): string | null {
  const match = /^https:\/\/(github\.com|git\.gtahub\.st)\/([\w.-]+)\/([\w.-]+)(?:\/releases(?:\/latest|\/tag\/([^\s?#\\/]+))?)?\/?$/i.exec(url.trim())
  if (!match) return null
  const [, host, owner, rawName, tag] = match
  const name = rawName.replace(/(?:\.git)+$/i, '')
  if (!name || /\.json$/i.test(name) || [owner, name, tag].some(part => part === '.' || part === '..')) return null
  return 'https://' + host.toLowerCase() + '/' + owner + '/' + name
}
