export interface Finding {
  id: string
  name: string
  chord: string
  heading: string
  url: string
  reference: string
  setting?: string | null
}
export interface SearchResult {
  project: string
  token: string
  reference: string
  checked: string
  cached: boolean
  offline: boolean
  findings: Finding[]
  sections: { heading: string; url: string; matched: boolean; lines: string[] }[]
  alternatives: string[]
  warnings: string[]
}
export interface RecordEntry {
  id: string
  owner: string
  label: string
  name: string
  chord: string
  context: string
  notes: string
  date: string
  version?: string | null
  target?: string | null
  source?: Finding | null
  archived: boolean
  verify: boolean
}
export interface Change {
  id: string
  stable: string
  path: string
  date: string
  label: string
  name: string
  version?: string
  before: string
  after: string
  kind: string
}
export interface Workspace {
  stamp: string
  owners: { id: string; label: string; project?: string; version?: string; active: boolean }[]
  missing: string[]
  data: { entries: RecordEntry[]; backups: Change[]; history: Change[]; preferred: Record<string, Change> }
}
export interface Proposal {
  token: string
  path: string
  before: string
  after: string
  from: string
  to: string
  conflicts: string[]
  shared: string[]
  differences: string[]
  version_warning: boolean
}
export interface Assignment {
  owner_path?: string
  stable?: string
  edit?: { path: string; key: string; modifiers: boolean; reset: string | null } | null
  records?: string[]
  alternate?: string | null
  issue?: string | null
  id: string
  provider: string
  project?: string | null
  loader: string
  system: boolean
  name: string
  key: number
  chord: string
  context: string
  active: boolean
  confidence: 'declared' | 'configured' | 'uncertain' | 'default' | 'observed' | 'documented'
  configurable: boolean
  default?: string | null
  evidence: { path: string; selector: string; value: string; source: string; version?: string | null; reason: string }[]
}
export interface BindingGroup {
  id: string
  key: number
  participants: string[]
  kind: 'conflict' | 'possible' | 'contextual'
  reason: string
  reviewed: boolean
}
export interface BindingReport {
  workspace?: Workspace
  install_id: string
  fingerprint: string
  revision: string
  scanned_at: string
  complete: boolean
  warnings: Record<string, number>
  checked: number
  skipped: number
  visited: number
  bytes: number
  reused: number
  unknown: string[]
  uncertain: string[]
  actions: Assignment[]
  groups: BindingGroup[]
  unresolved: number
}
export const filters = [
  'all',
  'conflicts',
  'available',
  'editable',
  'configure',
  'readonly',
  'observed',
  'attention',
  'reviewed',
] as const
export type KeyFilter = (typeof filters)[number]
export const functionKeys = Array.from({ length: 12 }, (_, i) => i + 1)

export const capability = (a: Assignment) => (a.edit ? 'editable' : a.configurable ? 'configure' : 'readonly')
export const claims = (a: Assignment, k: number) => a.key === k || a.alternate?.split('+').at(-1) === 'F' + k
export function suggestions(r: BindingReport, a: Assignment) {
  if (!r.complete || !a.edit) return []
  const result: { key: string; rank: number }[] = []
  for (const n of functionKeys) {
    if (a.alternate && claims(a, n)) continue
    const others = r.actions.filter((b) => b.active && b.id !== a.id && claims(b, n))
    for (const mod of a.edit.modifiers ? ['', 'Ctrl+', 'Shift+', 'Alt+'] : ['']) {
      const key = mod + 'F' + n
      if (key === a.edit.key) continue
      const separate = others.every(
        (b) =>
          !b.alternate &&
          ((a.context === 'menu' && ['gameplay', 'onFoot', 'driving'].includes(b.context)) ||
            (b.context === 'menu' && ['gameplay', 'onFoot', 'driving'].includes(a.context))),
      )
      if (
        !others.length ||
        (mod && others.every((b) => !b.alternate && b.chord.includes('+') && b.chord !== key)) ||
        separate
      )
        result.push({ key, rank: !mod && !others.length ? 0 : separate && others.length ? 2 : 1 })
    }
  }
  return result.sort((a, b) => a.rank - b.rank)
}
export function status(report: BindingReport, key: number, action?: Assignment) {
  if (action && !action.active) return 'inactive'
  const groups = report.groups.filter((g) => (action ? g.participants.includes(action.id) : g.key === key))
  if (groups.some((g) => !g.reviewed && g.kind === 'conflict')) return 'conflict'
  if (groups.some((g) => !g.reviewed && g.kind === 'possible')) return 'possible'
  if (groups.some((g) => g.reviewed)) return 'reviewed'
  if (groups.length) return 'contextual'
  const actions = action ? [action] : report.actions.filter((a) => a.active && claims(a, key))
  if (!actions.length) return report.complete ? 'free' : 'incomplete'
  return actions.some((a) => a.system) ? 'system' : 'mod'
}
function matches(query: string, key: number, extra: string, alternate?: string | null) {
  return query
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .every((word) =>
      /^f\d+$/.test(word)
        ? word === 'f' + key || word === alternate?.split('+').at(-1)?.toLowerCase()
        : ('f' + key + ' ' + extra.toLowerCase()).includes(word),
    )
}
export function selectBindings(
  report: BindingReport,
  filter: KeyFilter,
  selected: number | null,
  query: string,
  inactive: boolean,
  project: (a: Assignment) => string,
  action: (a: Assignment) => string,
) {
  const available = report.complete
    ? functionKeys.filter((k) => (!selected || k === selected) && status(report, k) === 'free' && matches(query, k, ''))
    : []
  const rows = report.actions
    .filter((a) => {
      if ((!inactive && !a.active && !(filter === 'attention' && a.issue)) || (selected && !claims(a, selected)))
        return false
      if (filter === 'conflicts' && !['possible', 'conflict'].includes(status(report, a.key, a))) return false
      if (filter === 'reviewed' && status(report, a.key, a) !== 'reviewed') return false
      if (
        (['editable', 'configure', 'readonly'].includes(filter) && filter !== capability(a)) ||
        filter === 'available'
      )
        return false
      if (
        (filter === 'observed' && !a.evidence.some((e) => e.source === 'observed')) ||
        (filter === 'attention' && !a.issue)
      )
        return false
      return matches(
        query,
        a.key,
        [
          a.chord,
          a.alternate,
          a.provider,
          a.project,
          project(a),
          action(a),
          a.loader,
          ...a.evidence.flatMap((e) => [e.path, e.selector, e.source]),
        ].join(' '),
        a.alternate,
      )
    })
    .sort((a, b) => a.key - b.key || project(a).localeCompare(project(b)))
  return { rows, available }
}
