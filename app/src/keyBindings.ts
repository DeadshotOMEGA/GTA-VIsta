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
  edit?: { path: string; key: string; modifiers: boolean; unavailable?: number[]; reset: string | null } | null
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
export interface BindingScanIssue {
  reason: string
  scope: 'file' | 'folder' | 'entry' | 'scan'
  source: string | null
  path: string | null
  count: number
}

export function scanIssueSummary(report: Pick<BindingReport, 'scan_issues' | 'skipped'>) {
  const issues = report.scan_issues ?? []
  const identified = issues.length > 0
    && issues.every((issue) => issue.scope === 'file' && issue.source && issue.path)
    && issues.reduce((count, issue) => count + issue.count, 0) === report.skipped
  if (!identified) return null
  const files = new Set(issues.map(({ source, path }) => JSON.stringify([source, path])))
  return {
    count: files.size,
    signature: JSON.stringify(issues.map(({ scope, source, path, reason, count }) =>
      JSON.stringify([scope, source, path, reason, count])).sort()),
  }
}

export interface ConfigInspection {
  file: string
  owner: string | null
  rows: [string, string][]
}
export interface BindingReport {
  hints?: { owner: string; file: string; chord: string; kind: 'prompt' | 'query' }[]
  workspace?: Workspace
  install_id: string
  fingerprint: string
  revision: string
  scanned_at: string
  complete: boolean
  warnings: Record<string, number>
  scan_issues?: BindingScanIssue[]
  ignored_files?: string[]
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

const entries = (keys: Record<string, number>) => Object.entries(keys).map(([label, vk]) => [256 + vk, label] as const)
const typing = entries({
  ...Object.fromEntries(Array.from('ABCDEFGHIJKLMNOPQRSTUVWXYZ', (key) => [key, key.charCodeAt(0)])),
  ...Object.fromEntries(Array.from('0123456789', (key) => [key, key.charCodeAt(0)])),
  Space: 0x20,
  Semicolon: 0xba, Equal: 0xbb, Comma: 0xbc, Minus: 0xbd, Period: 0xbe, Slash: 0xbf, Backquote: 0xc0,
  BracketLeft: 0xdb, Backslash: 0xdc, BracketRight: 0xdd, Quote: 0xde, IntlBackslash: 0xe2,
})
const navigation = entries({
  Left: 0x25, Up: 0x26, Right: 0x27, Down: 0x28, Home: 0x24, End: 0x23, PageUp: 0x21, PageDown: 0x22,
  Backspace: 0x08, Insert: 0x2d, Delete: 0x2e, Enter: 0x0d, Tab: 0x09, Escape: 0x1b, CapsLock: 0x14,
  PrintScreen: 0x2c, ScrollLock: 0x91, Pause: 0x13,
})
const keypad = [
  ...entries({
    ...Object.fromEntries(Array.from({ length: 10 }, (_, i) => ['Numpad' + i, 0x60 + i])),
    NumpadMultiply: 0x6a, NumpadAdd: 0x6b, NumpadSeparator: 0x6c, NumpadSubtract: 0x6d,
    NumpadDecimal: 0x6e, NumpadDivide: 0x6f, NumLock: 0x90,
  }),
  [512, 'NumpadEnter'] as const,
]
const otherFunctionKeys = functionKeys.map((key) => key + 12)
const keyboardLabels = new Map([
  ...[...functionKeys, ...otherFunctionKeys].map((key) => [key, 'F' + key] as const),
  ...typing,
  ...navigation,
  ...keypad,
])
const keyboardIds = new Map(Array.from(keyboardLabels, ([id, key]) => [key, id]))
export const keyboardGroups = {
  keys: functionKeys,
  extraFunction: otherFunctionKeys,
  typing: typing.map(([id]) => id),
  navigation: navigation.map(([id]) => id),
  keypad: keypad.map(([id]) => id),
}
export type KeyboardGroup = keyof typeof keyboardGroups
export const keyboardGroupNames = Object.keys(keyboardGroups) as KeyboardGroup[]
export const allKeys = [...keyboardLabels.keys()]
export const keyLabel = (key: number) => keyboardLabels.get(key) ?? ''
export const chordKey = (chord: string) => keyboardIds.get(chord.split('+').at(-1) ?? '')
export const keyGroup = (key: number) => keyboardGroupNames.find((group) => keyboardGroups[group].includes(key)) ?? 'keys'

export function capturedKey(e: Pick<KeyboardEvent, 'code' | 'key' | 'isComposing'>) {
  if (e.isComposing) return undefined
  const normalized = e.key.length === 1 ? e.key.toUpperCase() : e.key.replace(/^Arrow/, '')
  const candidate = e.code.startsWith('Numpad')
    ? e.code === 'NumpadComma' ? 'NumpadSeparator' : e.code
    : e.key === ' ' ? 'Space'
    : /^Digit[0-9]$/.test(e.code) ? e.code.slice(-1)
    : keyboardIds.has(normalized) ? normalized
    : /^[A-Za-z0-9]+$/.test(e.code) && /^[^\p{L}\p{N}]$/u.test(e.key) ? e.code : ''
  return keyboardIds.get(candidate)
}

export const capability = (a: Assignment) => (a.edit ? 'editable' : a.configurable ? 'configure' : 'readonly')
export const claims = (a: Assignment, k: number) => a.key === k || !!a.alternate && chordKey(a.alternate) === k
export function suggestions(r: BindingReport, a: Assignment) {
  if (!r.complete || !a.edit) return []
  const result: { key: string; rank: number }[] = []
  for (const n of allKeys) {
    if (a.edit.unavailable?.includes(n)) continue
    if (a.alternate && claims(a, n)) continue
    const others = r.actions.filter((b) => b.active && b.id !== a.id && claims(b, n))
    for (const mod of a.edit.modifiers ? ['', 'Ctrl+', 'Shift+', 'Alt+'] : ['']) {
      const key = mod + keyLabel(n)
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
        ? word === keyLabel(key).toLowerCase() || word === alternate?.split('+').at(-1)?.toLowerCase()
        : (keyLabel(key).toLowerCase() + ' ' + extra.toLowerCase()).includes(word),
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
  visibleKeys = functionKeys,
) {
  const available = report.complete
    ? visibleKeys.filter((k) => (!selected || k === selected) && status(report, k) === 'free' && matches(query, k, ''))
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
