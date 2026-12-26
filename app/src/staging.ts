import type { PackageInfo, StageInspection } from './api'

/** Round up so that even a single byte over the limit is visible to the player. */
export function stageSize(bytes: number, lang: string) {
  const mib = Math.ceil(bytes * 10 / (1024 * 1024)) / 10
  return mib.toLocaleString(lang, { minimumFractionDigits: 1, maximumFractionDigits: 1 }) + ' MiB'
}

// Staging is a property of one saved asset. Never advertise another build of
// the selected release as its contents, even when the tags are identical.
export function stagedPackage(saved: PackageInfo[] | undefined, current: PackageInfo | undefined,
  version: string | undefined, selected: boolean) {
  if (current?.status === 'staged') return current
  if (selected) return
  return saved?.find(pkg => pkg.status === 'staged' && pkg.version !== version)
}

export function fileTypes(files: string[]) {
  return [...new Set(files.map(path => path.split('.').pop()!.toUpperCase()))]
}

export function stageSummary(scan: StageInspection) {
  const { installers, payloads, preferred, incomplete } = scan
  if (incomplete) return { kind: 'partial', detail: '' } as const
  if (preferred && installers.includes(preferred)) {
    return { kind: 'installer', detail: preferred.split('/').pop()! } as const
  }
  if (installers.length) return { kind: 'review', detail: fileTypes(installers).join(' · ') } as const
  if (!payloads.length) return { kind: 'unknown', detail: '' } as const
  // Only report the layout. A root ASI does not establish its game destination.
  const folders = new Set(payloads.map(path => {
    const parts = path.split('/').slice(0, -1)
    if (!parts.length) return 'root'
    return parts.findLast(part => /^(mods|plugins|scripts)$/i.test(part))?.toLowerCase() ?? 'nested'
  }))
  return { kind: 'manual', detail: fileTypes(payloads).join(' · '), folders: [...folders] } as const
}
