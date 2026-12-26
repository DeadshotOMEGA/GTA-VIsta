import type { StageInspection } from './api'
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
    const folder = parts.at(-1)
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
