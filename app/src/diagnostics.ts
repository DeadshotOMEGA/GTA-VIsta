import type { FrameworkReport, Issue } from './frameworks'

export const categories = ['installation', 'configuration', 'compatibility', 'plugins', 'scripts', 'integrity', 'runtime'] as const
export type Category = typeof categories[number]
export const severities = ['error', 'warning', 'review', 'info', 'ok'] as const
export type Severity = typeof severities[number]

export interface Finding extends Omit<Issue, 'severity'> {
  category: Category
  severity: Severity
  count: number
  evidence: string[]
  line: number | null
  column: number | null
  excerpt: string | null
}

interface Check {
  checked_at: string
  stale: boolean
  findings: Finding[]
}

export interface Doctor extends Check {
  ok: number
  warnings: number
  errors: number
}

export interface ScriptCheck extends Check {
  path: string
  status: 'passed' | 'review' | 'error' | 'unavailable'
}

export interface Diagnostics {
  install_id: string
  build: string | null
  vise: string | null
  unavailable: string | null
  eligible: string[]
  doctor: Doctor | null
  scripts: ScriptCheck[]
}

export type Run = { kind: 'doctor' | 'batch' } | { kind: 'script'; path: string }
export type Progress = { install_id: string; done: number; total: number }
export type ScriptStatus = ScriptCheck['status'] | 'unchecked' | 'stale'
export type ScriptRow = { path: string; status: ScriptStatus; check?: ScriptCheck }

export const pathKey = (path: string) => path.replaceAll('\\', '/').toLowerCase()
export const fileName = (path: string) => path.replaceAll('\\', '/').split('/').pop() || path

// Python reports a one-based code point column. JavaScript string offsets count UTF-16 units.
export function sourceSpan(excerpt: string, column: number | null) {
  const points = Array.from(excerpt)
  if (!column || column < 1 || column > points.length) return { start: '', focus: excerpt, end: '' }
  const start = points.slice(0, column - 1).join('')
  const rest = points.slice(column - 1).join('')
  const focus = rest.match(/^[\w.:]+/)?.[0] ?? points[column - 1]
  return { start, focus, end: rest.slice(focus.length) }
}

/** Availability comes from the selected game's inventory, never from old results or a staged package. */
export function scriptRows(data?: Diagnostics): ScriptRow[] {
  if (!data) return []
  const saved = new Map(data.scripts.map(s => [pathKey(s.path), s]))
  return data.eligible.map(path => {
    const check = saved.get(pathKey(path))
    const status = check?.stale ? 'stale' : data.unavailable ? 'unavailable' : check?.status ?? 'unchecked'
    return { path, check, status }
  })
}

/** Keep the original scan's issue when both tools report the same condition. */
export function withDiagnostics(snapshot?: FrameworkReport, data?: Diagnostics): FrameworkReport | undefined {
  if (!snapshot || !data || data.unavailable || data.install_id !== snapshot.install_id ||
      (snapshot.build && data.build && snapshot.build !== data.build)) return snapshot
  const checks: Check[] = []
  if (data.doctor && !data.doctor.stale) checks.push(data.doctor)
  for (const { check, status } of scriptRows(data)) {
    if (check && status !== 'stale' && status !== 'unavailable') checks.push(check)
  }
  const issues: Issue[] = [...snapshot.issues]
  const seen = new Set(issues.map(i => pathKey(i.id)))
  const missingVise = issues.some(i => i.id.startsWith('missing:vise:')) &&
    snapshot.components?.some(c => c.id === 'vise' && c.status === 'missing')
  for (const check of checks) {
    for (const { id, severity, title, detail, action, component, path } of check.findings) {
      if (severity !== 'warning' && severity !== 'error') continue
      if (missingVise && id === 'core.runtime:vise') continue
      if (seen.has(pathKey(id))) continue
      seen.add(pathKey(id))
      issues.push({ id, severity, title, detail, action, component, path })
    }
  }
  return snapshot.issues.length === issues.length ? snapshot : { ...snapshot, issues }
}

export function filterFindings(findings: Finding[], query: string, severity: 'all' | Severity, label: (f: Finding) => string) {
  const term = query.trim().toLowerCase()
  return findings.filter(f => (severity === 'all' || f.severity === severity) && (!term ||
    [label(f), f.id, f.category, f.title, f.detail, f.action, f.component, f.path, f.excerpt, ...f.evidence]
      .some(v => v?.toLowerCase().includes(term))))
}

/** Sort actionable groups first, then preserve the familiar category order. */
export function groupFindings(findings: Finding[]) {
  const rank = (f: Finding) => severities.indexOf(f.severity)
  return categories.map(category => ({
    category,
    rows: findings.filter(f => f.category === category).sort((a, b) => rank(a) - rank(b)),
  })).filter(group => group.rows.length).sort((a, b) => rank(a.rows[0]) - rank(b.rows[0]))
}
