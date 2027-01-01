import type { CatalogMod, Fit, ModVersion, PackageInfo } from './api'
import type { CardStatus } from './discoverStatus'
import type { DownloadState } from './hooks/downloads'
import { isUpdate, compareReleases, latestVersion, releaseState, type ReleaseState } from './releases.ts'

export const librarySorts = [
  'name_asc', 'name_desc', 'updates', 'added', 'downloaded', 'installed', 'updated',
  'new', 'author', 'status', 'method', 'source', 'popular', 'category',
] as const
type Sort = typeof librarySorts[number]

export function librarySort(value?: string): Sort {
  return librarySorts.find(s => s === value) ?? 'name_asc'
}

const lifecycle: CardStatus[] = [
  'source', 'downloaded', 'staged', 'portable', 'installed', 'current', 'pinned', 'ahead', 'compare',
  'update', 'updateDownloaded', 'updateStaged', 'cached', 'incompatible', 'checkBuild', 'unavailable', 'checking',
]

type Row = {
  mod: CatalogMod
  name: string
  author?: string
  release: { status: CardStatus; state: ReleaseState; download: DownloadState }
}

// Missing or invalid times sort after known dates. Do not silently assign
// the current PC's UTC offset to installer records lacking a time zone.
function date(iso?: string | null) {
  if (!iso) return
  const n = Date.parse(iso.includes('T') && !/(Z|[+-]\d\d:?\d\d)$/i.test(iso) ? iso + 'Z' : iso)
  return Number.isFinite(n) ? n : undefined
}

function host(url: string) {
  try { return new URL(url).hostname.toLowerCase() }
  catch { return undefined }
}

export function sortLibrary<T extends Row>(rows: T[], sort: Sort, lang: string, added: Map<string, string | null | undefined>) {
  const collator = new Intl.Collator(lang, { numeric: true, sensitivity: 'base' })
  // Precompute keys once so a long release history does not slow each comparison.
  const value = ({ mod, name, author, release }: T) => {
    const { entry } = mod
    const d = release.download
    switch (sort) {
      case 'name_asc': case 'name_desc': return name
      case 'updates': return Number(isUpdate(release.state))
      case 'added': return date(added.get(mod.source_id))
      case 'downloaded': return d.saved.reduce<number | undefined>((latest, receipt) => {
        const t = date(receipt.downloaded_at)
        return t !== undefined && (latest === undefined || t > latest) ? t : latest
      }, undefined)
      case 'installed': return date(d.installedAt)
      case 'updated': return date(latestVersion(entry)?.released)
      case 'new': return date(entry.repo_created) ?? entry.versions
        .map(v => date(v.released)).filter((n): n is number => n !== undefined).sort((a,b) => a - b)[0]
      case 'author': return author || entry.author || undefined
      case 'status': return -lifecycle.indexOf(release.status)
      case 'method': return d.method
      case 'source': return host(entry.homepage)
      case 'popular': return entry.downloads ?? entry.external_stats?.downloads
      case 'category': return entry.category[0]
    }
  }
  const compare = (a: ReturnType<typeof value>, b: ReturnType<typeof value>) =>
    a == null || b == null ? Number(a == null) - Number(b == null)
      : typeof a === 'number' && typeof b === 'number' ? b - a
      : (sort === 'name_desc' ? -1 : 1) * collator.compare(String(a), String(b))
  return rows.map(row => ({ row, key: value(row) })).sort((a, b) =>
    compare(a.key, b.key) || collator.compare(a.row.name, b.row.name)
    || a.row.mod.key.localeCompare(b.row.mod.key, 'en')).map(({ row }) => row)
}

export function matchesAsset(pkg: PackageInfo, key: string, release: ModVersion) {
  const { asset, version } = release
  return pkg.key === key && pkg.version === version && pkg.url === asset.url
    && (!!asset.sha256 || !release.identity || (!!release.identity.asset_id && pkg.identity?.asset_id===release.identity.asset_id && pkg.identity.uploaded===release.identity.uploaded))
    && (!asset.sha256 || asset.sha256.toLowerCase() === pkg.digest.toLowerCase())
    && (!asset.size || asset.size === pkg.size)
}

/** The picker always targets the asset selected in this drawer. */
export function releaseFilename(url: string) {
  return url.split(/[?#]/, 1)[0].split('/').pop()?.replaceAll('%20', ' ') ?? ''
}

export function zipFilename(url: string) {
  const name = releaseFilename(url)
  return /.+\.zip$/i.test(name) ? name : undefined
}

export function installationMethod(saved: readonly PackageInfo[], ...evidence: (string | null | undefined)[]) {
  const recorded = evidence.find(v => v && v !== 'unknown')
  if (recorded) return recorded
  const stage = saved.find(p => p.status === 'staged')
  const scan = stage?.inspection
  if (scan?.incomplete) return
  if (scan?.preferred) return scan.preferred.split('.').pop()?.toLowerCase()
  if (scan) return scan.installers.length ? 'mixed' : scan.payloads.length ? 'manual' : undefined
  return stage?.method === 'unknown' ? undefined : stage?.method
}

/** A card can only offer the exact target. Ambiguous comparisons require
 * opening the drawer to inspect that release before following its guide. */
export function releaseAction(installed?: string | null, selected?: string): 'install' | 'reinstall' | 'update' | 'downgrade' | 'inspect' {
  if (installed === undefined) return 'install'
  if (!installed || !selected) return 'inspect'
  const delta = compareReleases(selected, installed)
  return delta === null ? 'inspect' : delta === 0 ? 'reinstall' : delta < 0 ? 'downgrade' : 'update'
}

export function releaseSteps(d: DownloadState, fit: Fit['fit'], compact: boolean) {
  const status = releaseState(d, fit, d.pinned, d.stale)
  const final = status==='replacement'?'update':status==='current'?'reinstall':status==='mixed'?'inspect':releaseAction(d.installed, d.version)
  const staged = d.current?.status === 'staged'
  const downloaded = !!d.current?.downloads
  const blocked = !!d.review?.warning || status === 'incompatible' || status === 'checkBuild' || d.requirementBlocked
  const review = status==='mixed' || status === 'pinned' || status === 'ahead' || status === 'compare'
    || status === 'cached' || status === 'installed' || d.stale
  const external = d.portable && d.appOwner && d.appOwner !== 'assisted'
  const reason = !d.version ? 'noRelease' : !d.hasGame && !d.portable ? 'noGame' : blocked ? 'requirements'
    : d.locked ? 'tracking' : !staged && !external ? 'stageFirst' : compact && review ? 'review' : undefined
  return { final, reason, downloaded, staged, blocked, review }
}
