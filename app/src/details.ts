import type { Dependency, FrameworkReport, Rules } from './frameworks'
import type { Method } from './portable'
import { compareReleases } from './releases.ts'

export type PackageMethod = Method | 'script' | 'msi'
export type Task = 'install' | 'update' | 'prerequisites'
export interface Part {
  task: Task
  label: string
  text: string
}
export interface DependencyWarning {
  component: string
  version: string
  text: string
}
export function matchingDependencyWarnings(
  warnings: DependencyWarning[] | undefined,
  report: FrameworkReport | undefined,
) {
  const matching = new Map<string, DependencyWarning>()
  for (const note of warnings ?? []) {
    if (report?.components.some(c =>
      c.id === note.component && !!c.version &&
      (c.status === 'detected' || c.status === 'loaded' || c.status === 'failed') &&
      compareReleases(c.version, note.version) === 0)) {
      matching.set(note.component + '/' + note.version, note)
    }
  }
  return [...matching.values()]
}

export interface Guide {
  parts: Part[]
  warning?: string | null
  dependency_warnings?: DependencyWarning[]
  clipped?: boolean
}
export type GuidanceSource = { label: string; guide: Guide }
export interface Shipped {
  file: string
  digest: string
  version?: string | null
  managed: boolean
}
export interface PackageGuide {
  documents: [string, Guide][]
  components: Shipped[]
  folders: string[]
  incomplete: boolean
}
export interface Note {
  version: string
  body: string
  clipped?: boolean
}
export interface NotesPage {
  entries: Note[]
  more: boolean
  stale: boolean
}

export function notesBetween(notes: Note[], installed: string | undefined | null, selected: string) {
  const update = !!installed && (compareReleases(selected, installed) ?? 0) > 0
  const result: Note[] = []
  for (const row of notes) {
    if (
      row.version !== selected &&
      !(
        update &&
        (compareReleases(row.version, installed!) ?? 0) > 0 &&
        (compareReleases(selected, row.version) ?? 0) > 0
      )
    )
      continue
    if (!result.some((r) => r.version === row.version || compareReleases(r.version, row.version) === 0))
      result.push(row)
  }
  return result.sort((a, b) => compareReleases(b.version, a.version) ?? 0)
}

export function migrationMatch(label: string, installed?: string | null) {
  const match = /(?:updating\s+)?from\s+v?(\d+(?:\.\d+)*)(.*)/i.exec(label)
  if (!match || !installed) return false
  const delta = compareReleases(installed, match[1])
  if (delta === null) return false
  if (/older|earlier|below/i.test(match[2])) return delta <= 0
  return (
    delta === 0 ||
    [...match[2].matchAll(/(?:or|,)\s*v?(\d+(?:\.\d+)*)/gi)].some((m) => compareReleases(installed, m[1]) === 0)
  )
}

export function branch(label: string) {
  return /windows|linux|pengvin|larp|vodka|first launch with|under |install with|by hand|easy way|manual installation|installer only|^installer$|^mettre [aà] jour$/i.test(
    label,
  )
}
export function preferredBranch(labels: string[], runner: string, filename: string) {
  const normalized = runner.toLowerCase().replace(/[^a-z0-9]/g, '')
  const score = (label: string) => {
    const s = label.toLowerCase()
    if (/linux|pengvin/.test(s)) return -10
    if (/^installer$|^mettre [aà] jour$/.test(s)) return -1
    if (/^(install|update)$/.test(s) && labels.some((l) => /^installer$|^mettre [aà] jour$/i.test(l))) return 4
    if (/\b(lite|full)\b/.test(s)) {
      if (!/lite|full/i.test(filename)) return 0
      return /lite/i.test(filename) === s.includes('lite') ? 9 : -5
    }
    if (/\.(exe|msi)$/i.test(filename) && /easy way|installer only/.test(s)) return 8
    if (/\.zip$/i.test(filename) && /by hand|manual installation/.test(s)) return 5
    if (normalized && s.replace(/[^a-z0-9]/g, '').includes(normalized)) return 10
    if (s.includes('windows')) return 6
    if (/vodka|larp/.test(s)) return -2
    return 0
  }
  const choices = labels.filter((l) => score(l) > 0).sort((a, b) => score(b) - score(a))
  if (choices.length > 1 && score(choices[0]) === score(choices[1])) return ''
  return choices[0] ?? ''
}

export function supplier(
  dep: Dependency,
  pkg: PackageGuide | undefined | null,
  report?: FrameworkReport,
  rules?: Rules,
) {
  const id = dep.provider ?? dep.id
  const component = report?.components.find((c) => c.id === id)
  const files = rules?.frameworks.find((c) => c.id === id)?.files ?? []
  const matches =
    pkg?.components.filter((c) => files.some((f) => c.file.split(/[\\/]/).at(-1)?.toLowerCase() === f.toLowerCase())) ??
    []
  const shipped = matches.length === 1 ? matches[0] : undefined
  const existing = report?.inventory?.files.find((f) => f.path === component?.path)
  const version =
    shipped?.version ?? (existing?.sha256 && existing.sha256 === shipped?.digest ? component?.version : null)
  const managed = !!shipped?.managed && id === 'uikit' && !pkg?.incomplete
  const provides = managed && !!version && (!dep.min || (compareReleases(version, dep.min) ?? -1) >= 0)
  const downgrade = !!version && !!component?.version && (compareReleases(component.version, version) ?? 0) > 0
  const users = [
    ...new Set(
      report?.mods.filter((m) => m.dependencies.some((d) => (d.provider ?? d.id) === id)).map((m) => m.name) ?? [],
    ),
  ]
  return { included: matches.length > 0, component, version, managed, provides, downgrade, users }
}

export function unresolved(
  deps: Dependency[],
  pkg: PackageGuide | null | undefined,
  report?: FrameworkReport,
  rules?: Rules,
) {
  return deps.some(
    (d) =>
      !d.optional && (d.status === 'conflict' || (d.status === 'missing' && !supplier(d, pkg, report, rules).provides)),
  )
}
