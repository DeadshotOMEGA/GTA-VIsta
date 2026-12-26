import type { StageInspection } from './api'
import type { GameFolder, TrackingFolder, TrackingStarted } from './installation'
import type { Inventory, Rules } from './frameworks'
import { canonicalProject } from './manage.ts'

export interface Destination {
  file: string
  path?: string
  reason: 'native' | 'vise' | 'vicehook' | 'script' | 'shvi' | 'runtime' | 'managed' | 'check' | 'select'
  inactive?: boolean
  mismatch?: boolean
}

/** Explanations only. A staged name, authored text or import never authorizes a copy. */
export function destinations(scan: StageInspection, project: string | null, inventory?: Inventory, rules?: Rules, runner?: string): Destination[] {
  const roots = inventory?.roots
  const repo = canonicalProject(project ?? '')
  const rulesForMod = rules?.mods.filter(r => repo && canonicalProject(r.project ?? '') === repo) ?? []
  const loot = repo === canonicalProject('https://github.com/Matotoru/LootGoblinTracker')
  const runtimes = inventory?.files.filter(f => f.eligible && f.name.toLowerCase() === 'scripthookvi.dll') ?? []
  const beside = runtimes.length === 1 ? runtimes[0].location.replace(/[\\/][^\\/]+$/, '') : undefined
  const bundled = scan.payloads.some(file => /(^|[\\/])scripthookvi\.dll$/i.test(file))
  return scan.payloads.map((file): Destination => {
    const parts = file.toLowerCase().split(/[\\/]/)
    const name = parts.pop()!
    const folder = [...parts].reverse().find(part => isInstallDir(part)) ?? parts.at(-1)
    const hint = scan.interfaces?.[file] ?? []
    if (!roots) return { file, reason: 'select' }
    const dest = (reason: Destination['reason'], path: string, active: boolean, expected: string): Destination => ({
      file, reason, path, inactive: !active,
      mismatch: !!folder && ['mods','plugins','scripts'].includes(folder) && folder !== expected,
    })
    const check: Destination = { file, reason: 'check' }
    if (scan.incomplete || parts.some(p => ['lib', 'libs', 'examples', 'example', 'backup', 'backups', 'disabled', '.disabled'].includes(p))) return check
    if (scan.preferred && !loot) return { file, reason: 'managed' }
    if (scan.installers.length && !loot) return check
    const rule = rulesForMod.find(r => r.files.some(n => n.toLowerCase() === name))
    const needs = (id: string) => rule?.requires?.some(n => !n.optional && n.any_of.length === 1 && n.any_of[0] === id)
    const native = roots.mods
    if (name === 'scripthookvi.dll') {
      if (roots.bridge || runtimes.length > 1) return check
      return dest('runtime', beside ?? native, roots.native_enabled, 'mods')
    }
    if (name.endsWith('.asi')) {
      if (name === 'lootgoblinscripthookvi.asi') return roots.bridge ? dest('vise', roots.plugins, true, 'plugins') : check
      const nested = parts.slice(-2).join('/') === 'shvi/plugins'
      if (nested || (loot && name === 'auto_tracker.asi') || hint.includes('shvi') || needs('shvi')) {
        if (roots.bridge && loot) return dest('shvi', roots.plugins + '\\shvi\\plugins', true, 'plugins')
        if (runtimes.length > 1 || (!nested && !bundled && !beside && !(loot && runner === 'vodka'))) return check
        return dest('shvi', (beside ?? native) + '\\shvi\\plugins', roots.shvi, 'plugins')
      }
      if (hint.includes('vicehook') || needs('vicehook')) {
        if (roots.vise && roots.vise_vicehook) return dest('vicehook', roots.plugins, true, 'plugins')
        return check
      }
      if (hint.includes('vise') || needs('vise') || folder === 'plugins') return dest('vise', roots.plugins, roots.vise, 'plugins')
    }
    if (name.endsWith('.luau') && (!folder || folder === 'scripts' || loot || rule))
      return dest('script', roots.scripts, roots.luau, 'scripts')
    if (name.endsWith('.dll') && !['vicehook.dll', 'vise_core.dll', 'uikit.dll', 'xinput1_4.dll', 'dinput8.dll', 'version.dll', 'dxgi.dll'].includes(name)
      && !scan.installers.length && !hint.length && (!folder || folder === 'mods' || needs('native')))
      return dest('native', native, roots.native_enabled, 'mods')
    return check
  })
}

export interface FolderChoice {
  target: TrackingFolder
  path?: string
}

export interface ReadyFolders {
  automatic: FolderChoice[]
  choices: FolderChoice[]
  needsChoice: boolean
  installer: boolean
}

const installDirs = ['mods', 'plugins', 'scripts'] as const
const shviDirs = { mods: 'mods_shvi', plugins: 'plugins_shvi', additional: 'additional_shvi' } as const

function isInstallDir(value: string) {
  return installDirs.some(dir => dir === value)
}

function appendPath(root: string, relative: string) {
  return relative ? root.replace(/[\\/]+$/, '') + '\\' + relative.replaceAll('/', '\\') : root
}

function folderKey(path: string) {
  return path.replaceAll('\\', '/').replace(/\/+$/, '').toLowerCase()
}

function gameChoices(locations: TrackingStarted['locations']) {
  const folders = new Map<GameFolder, string>()
  if (!locations) return folders
  folders.set('runner', locations.runner)
  for (const kind of installDirs) {
    const path = locations.values[kind]
    if (path) folders.set(kind, path)
  }
  if (locations.additional) folders.set('additional', locations.additional)
  for (const kind of ['mods', 'plugins', 'additional'] as const) {
    const path = folders.get(kind)
    if (path) folders.set(shviDirs[kind], appendPath(path, 'shvi/plugins'))
  }
  return folders
}

/** Auto-open one known game destination only when all payloads agree. The
 * opener receives folder identifiers, then verifies their paths independently. */
export function readyFolders(start: TrackingStarted, inventory?: Inventory, rules?: Rules, runner?: string): ReadyFolders {
  const { record, inspection, stage_root, locations } = start
  const automatic: FolderChoice[] = []
  if (!record?.package_id) return { automatic, choices: [], needsChoice: false, installer: false }
  const isCopy = record.method === 'manual' || record.method === 'archive'
  const installer = !!record.installer || ['bat', 'cmd', 'exe', 'msi', 'ps1', 'script'].includes(record.method)
  const relative = installer && record.installer
    ? record.installer.split('/').slice(0, -1).join('/')
    : inspection?.content_root ?? ''
  automatic.push({ target: { kind: 'stage', relative }, path: stage_root ? appendPath(stage_root, relative) : undefined })
  if (installer || !isCopy) return { automatic, choices: [], needsChoice: !installer, installer }

  const paths = gameChoices(locations)
  function choice(kind: GameFolder): FolderChoice {
    return { target: { kind }, path: paths.get(kind) }
  }
  const fallback = ['runner', 'mods', 'plugins', 'scripts', 'additional'] as const
  if (!inspection || inspection.incomplete || !inspection.payloads.length) {
    return { automatic, choices: fallback.filter(kind => paths.has(kind)).map(choice), needsChoice: true, installer }
  }

  const prefix = relative ? relative + '/' : ''
  const payloads = inspection.payloads.map(file => file.startsWith(prefix) ? file.slice(prefix.length) : file)
  const interfaces = Object.fromEntries(inspection.payloads.map((file, index) => [payloads[index], inspection.interfaces?.[file] ?? []]))
  const hints = destinations({ ...inspection, payloads, interfaces, installers: [], preferred: null },
    record.project, inventory, rules, runner)
  const pathMatches = (a?: string, b?: string) => !!a && !!b && folderKey(a) === folderKey(b)
  const root = paths.get('runner')
  const rootLayout = !!root && hints.every(({ file, path, mismatch, inactive }) => {
    const top = installDirs.find(dir => file.toLowerCase().startsWith(dir + '/'))
    if (!top || mismatch || inactive || !pathMatches(appendPath(root, top), paths.get(top))) return false
    // Supporting payloads can live below a loader's own subdirectories.
    return pathMatches(path, paths.get(top)) || (top !== 'scripts' && pathMatches(path, paths.get(shviDirs[top])))
  })
  if (rootLayout) {
    automatic.push(choice('runner'))
    return { automatic, choices: [], needsChoice: false, installer }
  }

  const direct = [...paths.keys()].filter(kind => hints.some(hint => pathMatches(hint.path, paths.get(kind))))
  // A top-level loader directory must never be copied into itself.
  const hasLoaderFolder = payloads.some(file => installDirs.some(dir => file.toLowerCase().startsWith(dir + '/')))
  if (!hasLoaderFolder && direct.length === 1 && hints.every(hint =>
    !hint.inactive && !hint.mismatch && pathMatches(hint.path, paths.get(direct[0])))) {
    automatic.push(choice(direct[0]))
    return { automatic, choices: [], needsChoice: false, installer }
  }
  const choices = (direct.length > 1 ? direct : [...new Set([...direct, ...fallback])])
    .filter(kind => paths.has(kind)).map(choice)
  return { automatic, choices, needsChoice: true, installer }
}
