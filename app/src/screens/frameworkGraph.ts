import type { FrameworkPackage, FrameworkReport } from '../frameworks'

export type Framework = FrameworkReport['components'][number]
export type Finding = FrameworkReport['issues'][number]
export type Health = 'all' | 'attention' | 'uncertain' | 'disabled' | 'loaded'

export interface GraphNode {
  id: string
  item: Framework | FrameworkReport['mods'][number]
  file?: string
  issues: Finding[]
  parents: Set<string>
  children: Set<string>
}

const severity = { error: 0, warning: 1, info: 2 }
const token = (path: string) => path.replaceAll('\\', '/').toLowerCase()

/** Frameworks may also be files in Manage. A node can have several providers. */
export function frameworkGraph(report: FrameworkReport) {
  const nodes = new Map<string, GraphNode>()
  const locations = new Map<string, GraphNode>()
  function add(id: string, item: GraphNode['item']) {
    const node: GraphNode = { id, item, issues: [], children: new Set(), parents: new Set() }
    nodes.set(id, node)
    if (item.path) locations.set(token(item.path), node)
    return node
  }
  for (const c of report.components) add(c.id, c)
  for (const file of report.mods) {
    const node = locations.get(token(file.path)) ?? add(file.path, file)
    node.file = file.path
  }
  const issues = [...new Map(report.issues.map(i => [i.id, i])).values()]
    .sort((a, b) => severity[a.severity] - severity[b.severity])
  for (const issue of issues) {
    const component = nodes.get(issue.component ?? '')
    const file = locations.get(token(issue.path ?? ''))
    if (component) component.issues.push(issue)
    if (file && file !== component) file.issues.push(issue)
  }

  for (const { item, id, parents } of nodes.values()) {
    const link = (parent: string) => {
      if (parent && parent !== id && nodes.has(parent)) {
        nodes.get(parent)!.children.add(id)
        parents.add(parent)
      }
    }
    for (const dependency of item.dependencies) link(dependency.provider ?? dependency.id)
    if ('parent' in item && item.parent) link(item.parent)
  }
  // A closed dependency cycle has no root. Include one entry point per disconnected cycle.
  const roots: string[] = []
  const seen = new Set<string>()
  function addRoot(root: string) {
    roots.push(root)
    const pending = new Set([root])
    for (const id of pending) {
      if (seen.has(id)) continue
      seen.add(id)
      nodes.get(id)!.children.forEach(child => pending.add(child))
    }
  }
  for (const n of nodes.values()) if (!n.parents.size) addRoot(n.id)
  for (const id of nodes.keys()) if (!seen.has(id)) addRoot(id)
  return { nodes, roots, issues }
}

export type Graph = ReturnType<typeof frameworkGraph>

function healthMatches(node: GraphNode, filter: Health) {
  const { item, issues } = node
  if (item.status === 'disabled' && (filter === 'attention' || filter === 'uncertain')) return false
  switch (filter) {
    case 'all': return true
    case 'attention': return issues.some(i => i.severity !== 'info') || ['failed', 'missing'].includes(item.status) ||
      item.dependencies.some(d => !d.optional && ['missing', 'conflict', 'warning'].includes(d.status))
    case 'uncertain': return item.status === 'unknown' || (!('id' in item) && !item.dependencies.length && item.status === 'detected') ||
      item.dependencies.some(d => d.status === 'unknown' || d.status === 'unconfirmed')
    default: return item.status === filter
  }
}

export function issueMatches(issue: Finding, term: string) {
  return [issue.title, issue.action, issue.detail, issue.path, issue.component].some(value => value?.toLowerCase().includes(term))
}

export function searchGraph(graph: Graph, term: string, filter: Health) {
  const matched = new Set<string>()
  for (const node of graph.nodes.values()) {
    if (!healthMatches(node, filter)) continue
    const { item } = node
    if (!term || [node.id, item.path, item.name, item.project, item.version, ...('provides' in item ? [...item.provides, item.abi, ...(item.loaded_files ?? [])] : [])]
        .some(v => v?.toLowerCase().includes(term)) || node.issues.some(i => issueMatches(i, term))) {
      matched.add(node.id)
    }
  }
  // Retain the trail back to each provider even for a deeply nested match.
  const visible = new Set(matched)
  for (const id of visible) graph.nodes.get(id)!.parents.forEach(p => visible.add(p))
  return { matched, visible }
}

/** Updating a bridge or a VISE-bundled trainer means selecting the runner bundle. */
export function updateTarget(component: Framework, components: Framework[]) {
  const vise = components.find(c => c.id === 'vise')
  const hasVise = vise && vise.status !== 'missing'
  if (component.parent === 'vise' || component.id.startsWith('vise-') ||
      (hasVise && (component.id === 'vicehook' || component.id === 'kerosene'))) return 'vise'
  return component.id
}

/** A local copy only replaces Download for that exact release of the update target. */
export function localReleases(packages: FrameworkPackage[], target: string, latest?: string | null, digest?: string | null) {
  const tag = (s: string) => s.replace(/^v(?=\d)/i, '')
  const exact = (p: FrameworkPackage) => !!latest && tag(p.version) === tag(latest) && (!digest || !p.tracked || p.digest === digest)
  const rows = packages.filter(p => p.framework === target && (p.staged || p.downloaded))
    .sort((a, b) => Number(exact(b)) - Number(exact(a))
      || tag(b.version).localeCompare(tag(a.version), 'en', { numeric: true })
      || Number(b.staged) - Number(a.staged) || Number(b.tracked) - Number(a.tracked))
  return { rows, hasRelease: rows.some(exact) }
}
