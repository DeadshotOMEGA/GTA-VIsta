import { repositoryRoot } from './manage.ts'
import type { Inventory } from './frameworks.ts'
import type { PackageInfo } from './api.ts'

export type Copy = {
  root: string
  exe: string
  working: string
  sha256: string
  receipt?: string
  release?: string
  manual?: string
  observed?: string
  confirmed_at: string
}
export type Owner = 'manual' | 'application' | 'assisted'
export type Method = 'auto' | 'manual' | 'exe' | 'batch' | 'ps1' | 'portable' | 'portable_plugins'
export type AppRecord = {
  id: string
  project: string
  revision: string
  method: Method
  owner: Owner
  active?: Copy
  previous?: Copy
  pending?: { copy: Copy; ready: boolean; data: string[] }
  games: Record<string, boolean>
  status: 'missing' | 'incomplete' | 'running' | 'stopped'
  version?: string | null
  observed_version?: string
  current_hash?: string
  token: string
  evidence: string
  changed: boolean
  bundle: Record<string, string>
}
export type Review = {
  token: string
  hashes?: Record<string, string>
  versions?: Record<string, string>
  plugins?: Record<string, string>
  available?: number
  root: string
  destination: string
  executables: string[]
  data: string[]
  collisions: string[]
  other: string[]
  count: number
  bytes: number
  release?: string
}
export type LaunchEvent = {
  loader: string
  source: string
  path: string
  kind: string
  time?: string
  verified: boolean
  sha256?: string
}
export type Run = { events: LaunchEvent[]; doubled: string[]; at: string; complete: boolean }
export type LaunchReport = { state: string; events: LaunchEvent[]; last?: Run; previous?: Run }
export function application(list?: AppRecord[], project?: string | null) {
  const key = repositoryRoot(project ?? '')?.toLowerCase()
  return key ? list?.find((a) => a.project.toLowerCase() === key) : undefined
}
export function isPortableMethod(method?: string | null) {
  return method === 'portable' || method === 'portable_plugins'
}
export function portableVersion(app: AppRecord) {
  // An app-managed update can leave the original VIsta receipt behind.
  return app.observed_version || (app.evidence === 'receipt' && app.owner !== 'assisted' ? null : app.version ?? null)
}
export function loot(project: string) {
  return /\/matotoru\/lootgoblintracker\/?$/i.test(project)
}
export function suggestion(project: string, pkg?: PackageInfo): Method | 'choose' {
  if (loot(project)) return 'portable_plugins'
  const scan = pkg?.inspection
  if (!scan || scan.incomplete) return 'auto'
  if (scan.installers.length > 1) return 'choose'
  const exe = scan.installers[0]
  if (!exe) return scan.payloads.length ? 'manual' : 'auto'
  if (/\.exe$/i.test(exe))
    return /(install|setup)/i.test(exe) ? 'exe' : scan.payloads.length ? 'portable_plugins' : 'portable'
  if (/\.(bat|cmd)$/i.test(exe)) return 'batch'
  return /\.ps1$/i.test(exe) ? 'ps1' : 'auto'
}
const base = (p: string) => p.split(/[/\\]/).pop()!.toLowerCase()
export function pluginChecks(app?: AppRecord, i?: Inventory, game?: string | null) {
  if (!app || app.method !== 'portable_plugins' || !game || !(game in app.games)) return []
  const special = loot(app.project)
  const names = new Set(
    Object.keys(app.bundle)
      .map(base)
      .filter((n) =>
        special
          ? ['auto_tracker.asi', 'auto_tracker.luau', 'scripthookvi.dll', 'lootgoblinscripthookvi.asi'].includes(n)
          : /\.(asi|luau)$/i.test(n) ||
            i?.files.some((f) => base(f.name) === n && f.project?.toLowerCase() === app.project.toLowerCase()),
      ),
  )
  if (special) {
    names.add('auto_tracker.asi')
    names.add('auto_tracker.luau')
    names.delete(i?.roots.bridge ? 'scripthookvi.dll' : 'lootgoblinscripthookvi.asi')
    names.add(i?.roots.bridge ? 'lootgoblinscripthookvi.asi' : 'scripthookvi.dll')
  }
  return [...names].map((name) => {
    const hashes = new Set(
      Object.entries(app.bundle)
        .filter(([path]) => base(path) === name)
        .map(([, sha]) => sha),
    )
    const files =
      i?.files.filter(
        (f) => base(f.name) === name && (!special || name !== 'auto_tracker.asi' || f.loader === 'shvi'),
      ) ?? []
    const active = files.filter((f) => f.eligible)
    const file = active[0] ?? files[0]
    const state =
      !i ||
      i.warnings.length ||
      app.status === 'incomplete' ||
      app.status === 'missing' ||
      active.length > 1 ||
      hashes.size !== 1
        ? 'unknown'
        : !file
          ? 'missing'
          : !file.eligible
            ? 'inactive'
            : !file.sha256
              ? 'unknown'
              : hashes.has(file.sha256)
                ? 'match'
                : 'different'
    return { name, state, file }
  })
}
