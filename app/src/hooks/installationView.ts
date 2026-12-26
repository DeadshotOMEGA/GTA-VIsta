import type { PackageInfo, RepositoryLinks } from '../api'
import type { InstallDraft, InstallRecord } from '../installation.ts'
import { repositoriesFor, repositoryRoot } from '../manage.ts'

export interface TrackTarget {
  warning?: string
  name?: string
  project?: string | null
  pkg?: PackageInfo | null
  method?: string
  version?: string | null
}

const scripts = ['bat', 'cmd', 'exe', 'msi', 'ps1']
export const methods = ['manual', 'archive', ...scripts, 'script', 'unknown']

export function installerMethod(file: string) {
  const ext = file.split('.').pop()!.toLowerCase()
  return scripts.includes(ext) ? ext : 'script'
}

export function initialDraft({ name, project, pkg, version, method }: TrackTarget): InstallDraft {
  const options = method === 'batch' ? ['bat', 'cmd'] : method ? [method] : []
  const matching = pkg?.inspection?.installers.filter((p) => options.includes(installerMethod(p))) ?? []
  const installer = !method
    ? pkg?.inspection?.installers.length === 1
      ? pkg.inspection.preferred
      : null
    : matching.length === 1
      ? matching[0]
      : null
  return {
    name: name ?? pkg?.name ?? '',
    project: repositoryRoot(pkg?.project ?? project ?? ''),
    version: pkg?.version ?? version ?? null,
    method: installer
      ? installerMethod(installer)
      : method === 'batch'
        ? 'bat'
        : method && methods.includes(method)
          ? method
          : pkg?.inspection?.installers.length
            ? 'unknown'
            : 'manual',
    installer,
    package_id: pkg?.id ?? null,
  }
}

export function normalizeDraft(draft: InstallDraft): InstallDraft {
  return {
    name: draft.name.trim(),
    project: repositoryRoot(draft.project ?? ''),
    version: draft.version?.trim() || null,
    method: draft.method,
    installer: draft.installer?.trim() || null,
    package_id: draft.package_id,
  }
}

export interface RecordFilter {
  name?: string
  project?: string | null
  path?: string | null
}

/** Paths capture shared components across otherwise unrelated projects. Never
 * join a record to a project on a display name alone. */
export function recordsFor(rows: InstallRecord[], filter: RecordFilter, aliases?: RepositoryLinks[]) {
  const root = (url?: string | null) =>
    repositoryRoot(repositoriesFor(aliases, url)?.primary_url ?? url ?? '')?.toLowerCase()
  const project = root(filter.project)
  const path = filter.path?.replaceAll('\\', '/').toLowerCase()
  if (!path && !project) return filter.name ? [] : rows
  return rows.filter(
    (row) =>
      (project && project === root(row.project)) ||
      (path && row.files.some((f) => f.path.toLowerCase() === path || f.from?.toLowerCase() === path)),
  )
}

// Without an explicit offset this is wall time from the installer. Converting
// that as a UTC timestamp would invent the player's local offset.
export function formatTime(raw: string, lang: string, noZone: string) {
  const zoned = /(?:Z|[+-]\d\d:?\d\d)$/i.test(raw)
  const value = new Date(zoned ? raw : raw + 'Z')
  if (!Number.isFinite(value.getTime())) return raw
  const text = value.toLocaleString(lang, {
    dateStyle: 'medium',
    timeStyle: 'short',
    timeZone: zoned ? undefined : 'UTC',
  })
  return zoned ? text : text + ' · ' + noZone
}
