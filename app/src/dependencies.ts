import type { CatalogMod, RepositoryLinks } from './api'
import type { Component, Dependency, FrameworkReport, RuleNeed, Rules } from './frameworks'
import { isNewerRelease, repositoryRoot, repositoriesFor } from './manage.ts'

function compare(version: string | null, min: string): Dependency['status'] {
  if (!version || !/^v?\d+(?:\.\d+)*(?:[-.]?(?:rc|alpha|beta)[.-]?\d*)?$/i.test(version)) return 'unconfirmed'
  return isNewerRelease(min, version) ? 'conflict' : 'satisfied'
}

export function resolveNeed(need: RuleNeed, report?: FrameworkReport): Dependency {
  const choices: Dependency[] = []
  for (const id of need.any_of) {
    const candidates = report?.components.filter(c => c.id === id || c.provides.includes(id)) ?? []
    for (const c of candidates) {
      const parent = c.parent && report?.components.find(p => p.id === c.parent)
      const status = c.parent && (!parent || !['loaded','detected'].includes(parent.status)) ? 'missing'
        : c.status === 'unknown' ? 'unconfirmed'
        : ['disabled', 'missing'].includes(c.status) ? 'missing'
        : c.status === 'failed' ? 'warning'
        : need.min ? compare(c.version, need.min) : 'satisfied'
      choices.push({ id, provider: c.id, min: need.min ?? null, optional: !!need.optional, status, evidence: '' })
    }
  }
  const order = ['satisfied', 'warning', 'unconfirmed', 'conflict', 'missing']
  return choices.sort((a,b) => order.indexOf(a.status) - order.indexOf(b.status))[0] ??
    { id: need.any_of[0], provider: null, status: report ? 'missing' : 'unknown', optional: !!need.optional, min: need.min ?? null, evidence: '' }
}

function sameFile(a?: string | null, b?: string) {
  return !!a && !!b && a.replaceAll('\\','/').toLowerCase() === b.replaceAll('\\','/').toLowerCase()
}

export function dependenciesFor(report: FrameworkReport | undefined, rules: Rules | undefined,
  links: RepositoryLinks[] | undefined, path?: string, project?: string | null, mod?: CatalogMod) {
  const canonical = (url?: string | null) => repositoryRoot(repositoriesFor(links, url)?.primary_url ?? url ?? '')?.toLowerCase()
  const root = canonical(project ?? mod?.entry.homepage)
  const matches = (entry: { project?: string | null }) => !!root && root === canonical(entry.project)
  const file = report?.mods.find(f => sameFile(f.path, path)) ??
    (!path || !path.startsWith('{') ? report?.mods.find(matches) : undefined)
  const component = report?.components.find(c => sameFile(c.path, path))
  const source = root ?? canonical(file?.project)
  // A shared DLL can belong to a mod's package without sharing its requirements.
  // Keep the exact component's dependency list even when the list is empty.
  const rule = component ? rules?.frameworks.find(entry => entry.id === component.id)
    : source ? [...(rules?.mods ?? []), ...(rules?.frameworks ?? [])].find(entry => canonical(entry.project) === source) : undefined
  const list = rule?.requires ?? mod?.entry.requires?.map(r => ({ any_of: [r.id], min: r.min })) ?? []
  const dependencies = component?.dependencies ?? (file?.dependencies?.length ? file.dependencies : list.map(n => resolveNeed(n, report)))
  const issues = report?.issues.filter(i => sameFile(i.path, file?.path ?? path) || (component && i.component === component.id && !i.path)) ?? []
  const providers = report?.components ?? []
  const conflict = rule?.conflicts?.find(k => providers.some(c => c.id === k.id &&
    !['disabled','missing','unknown'].includes(c.status) && (!k.version || k.version === c.version?.replace(/^v/i,''))))
  const required = dependencies.filter(d => !d.optional)
  const status = required.some(d => d.status === 'conflict') ? 'conflict'
    : required.some(d => d.status === 'missing') ? 'missing'
    : issues.some(i => i.severity === 'error') ? 'conflict'
    : conflict || issues.some(i => i.severity === 'warning') || required.some(d => d.status === 'warning') ? 'warning'
    : !required.length ? 'unknown'
    : !report ? 'noGame'
    : required.every(d => d.status === 'satisfied') ? 'satisfied' : 'unconfirmed'
  const find = (id: string): Component | undefined => providers.find(c => c.id === id)
  const name = (id: string) => find(id)?.name ?? rules?.frameworks.find(c => c.id === id)?.name ?? id
  return { dependencies, name, find, status, file, component, issues, rule, conflict }
}
