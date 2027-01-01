import type { Fit, ModEntry, ModVersion, PackageInfo } from './api'

function parse(tag: string) {
  const m = /^v?(\d+(?:\.\d+)*)(?:[-.]?(alpha|beta|rc)[.-]?(\d*))?(?:\+[\w.-]+)?$/i.exec(tag.trim())
  if (!m) return null
  const parts = m[1].split('.').map(Number)
  const revision = Number(m[3] || 0)
  if (!parts.every(Number.isSafeInteger) || !Number.isSafeInteger(revision)) return null
  return { parts, stage: ['alpha', 'beta', 'rc', 'stable'].indexOf(m[2]?.toLowerCase() ?? 'stable'), revision }
}

/** Keep the publisher's tag for downloads and tooltips. Use the same
 * presentation for numbered releases and manually recorded versions. */
export function displayRelease(tag: string) {
  return parse(tag) ? tag.trim().replace(/^v/i, '') : tag
}

/** Unknown author tags have no reliable upgrade order. Never compare app-v* installers to mods. */
export function compareReleases(a: string, b: string): number | null {
  const x = parse(a)
  const y = parse(b)
  if (!x || !y) return null
  for (let i = 0; i < Math.max(x.parts.length, y.parts.length); i++) {
    const difference = (x.parts[i] ?? 0) - (y.parts[i] ?? 0)
    if (difference) return difference
  }
  return x.stage - y.stage || x.revision - y.revision
}

export function isNewerRelease(latest: string | null, local: string | null) {
  return !!latest && !!local && (compareReleases(latest, local) ?? 0) > 0
}

/** Preserve a deterministic picker order for author-defined tags, without promoting
 * the text ordering to a recommendation to replace an installed version. */
const natural = new Intl.Collator('en', { numeric: true })
export function compareVersions(a: string, b: string) {
  return compareReleases(a, b) ?? natural.compare(a.replace(/^v(?=\d)/i, ''), b.replace(/^v(?=\d)/i, ''))
}

export function availableVersions(entry: ModEntry): ModVersion[] {
  const releases = entry.versions.filter(v => v.available !== false)
  // Some repositories once published their installer and mod in the same feed.
  const mods = releases.filter(v => !/^app-v/i.test(v.version))
  const list = mods.length ? mods : releases
  const numeric=list.every(v=>parse(v.version))
  const date=(v:ModVersion)=>v.identity?.published || v.released || ''
  return list.sort((a,b)=>(numeric ? compareReleases(b.version,a.version) : 0)
    || Number(!!b.identity?.designated)-Number(!!a.identity?.designated)
    || date(b).localeCompare(date(a)))
}

export function latestVersion(entry: ModEntry): ModVersion | undefined {
  return availableVersions(entry)[0]
}

export function releaseLabel(tag:string, release?:Pick<ModVersion,'released'|'version'>,lang='en') {
  if(parse(tag)||!release?.released||release.version!==tag) return displayRelease(tag)
  const date=releaseDate(release,lang)
  if(!date) return tag
  return tag.charAt(0).toUpperCase()+tag.slice(1)+' · '+date
}

export function releaseDate(release: Pick<ModVersion, 'released'> | undefined, lang = 'en') {
  if (!release?.released) return
  const date = new Date(release.released)
  if (Number.isFinite(+date)) return date.toLocaleDateString(lang, { timeZone: 'UTC', month: 'short', day: 'numeric', year: 'numeric' })
}

interface VersionEvidence {
  portableApplication?: boolean
  review?: import('./review').ProjectReview
  version?: string
  installed?: string | null
  current?: Pick<PackageInfo, 'status' | 'version'>
}

export function releaseState({ version, installed, current,review,portableApplication }: VersionEvidence, fit: Fit['fit'], pinned: boolean, stale: boolean) {
  const saved = current?.version === version ? current?.status : undefined
  if (portableApplication) {
    const difference = installed && version
      ? compareReleases(version.replace(/^app-/i, ''), installed.replace(/^app-/i, '')) : null
    if (!stale && difference !== null && difference > 0) {
      if (saved === 'staged') return 'updateStaged'
      if (saved === 'downloaded') return 'updateDownloaded'
      return 'update'
    }
    return 'portable'
  }
  if(review?.mixed)return 'mixed'
  if (fit === 'impossible' || fit === 'broken') return 'incompatible'
  if (fit === 'made_for') return 'checkBuild'
  if (installed === undefined) return saved
  if (pinned) return 'pinned'
  if(review?.latest?.version===version && review){
    if(review.replacement)return 'replacement'
    if(review.uncertain)return 'compare'
    if(review.current)return 'current'
  }
  if (!installed?.trim() || !version) return 'installed'
  const difference = compareReleases(version, installed)
  if (difference === null) return 'compare'
  if (stale) return 'cached'
  if (difference < 0) return 'ahead'
  if (difference === 0) return 'current'
  if (saved === 'staged') return 'updateStaged'
  if (saved === 'downloaded') return 'updateDownloaded'
  return 'update'
}

export type ReleaseState = ReturnType<typeof releaseState>

export function isUpdate(state: ReleaseState) {
  return state === 'replacement' || state === 'update' || state === 'updateStaged' || state === 'updateDownloaded'
}
