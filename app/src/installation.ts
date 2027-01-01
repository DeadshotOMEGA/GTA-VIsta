import { invoke } from '@tauri-apps/api/core'
import { repositoryRoot, repositoriesFor } from './manage.ts'
import type { RepositoryLinks, StageInspection } from './api'

export interface InstallFile {
  path: string
  from: string | null
  sha256: string | null
  previous_sha256: string | null
  size: number
  change: string
  shared: boolean
  linkable?: boolean
  selected: boolean
}

export interface InstallDraft {
  name: string
  project: string | null
  version: string | null
  method: string
  installer: string | null
  package_id: string | null
}

export interface InstallRecord extends InstallDraft {
  id: string
  started_at: string | null
  installed_at: string | null
  recorded_at: string | null
  previous_version?: string | null
  verification_files?: string[]
  current?: string
  source: string
  confidence: string
  files: InstallFile[]
  warnings: string[]
}

export interface InstallationReport {
  checks?: {project:string;version?:string|null;verified_version?:boolean;source:string;files:InstallFile[];incomplete:boolean}[]
  reviews?:{revision:number;decisions:import('./review').ReviewDecision[]}
  findings: InstallRecord[]
  history: InstallRecord[]
  warnings: string[]
}

export interface TrackingState {
  conflicts?: { id: string; original: string; extra: string; first_loader: string; second_loader: string; change: string }[]
  review_token?: string | null
  phase: 'idle' | 'watching' | 'review'
  record: InstallRecord | null
  events: number
}

export type GameFolder = 'runner' | 'mods' | 'plugins' | 'scripts' | 'additional' | 'mods_shvi' | 'plugins_shvi' | 'additional_shvi'
export type TrackingFolder = { kind: 'stage'; relative: string } | { kind: GameFolder }

export interface TrackingLocations {
  runner: string
  values: { mods: string | null; plugins: string | null; scripts: string | null }
  additional: string | null
}

export interface TrackingStarted extends TrackingState {
  inspection: StageInspection | null
  stage_root: string | null
  locations: TrackingLocations | null
}

export interface ReleaseRetention {
  removed_versions: string[]
  reclaimed_bytes: number
  warnings: string[]
}

interface SavedInstallation {
  record: InstallRecord
  retention: ReleaseRetention
}

export const tracking = {
  report: (installId: string) => invoke<InstallationReport>('installation_report', { installId }),
  state: (installId: string) => invoke<TrackingState>('tracking_state', { installId }),
  start: (installId: string, draft: InstallDraft) => invoke<TrackingStarted>('tracking_start', { installId, draft }),
  openFolder: (installId: string, id: string, target: TrackingFolder) =>
    invoke<void>('tracking_open_folder', { installId, id, target }),
  finish: (installId: string) => invoke<TrackingState>('tracking_finish', { installId }),
  cancel: (installId: string) => invoke<TrackingState>('tracking_cancel', { installId }),
  review: (installId: string, id: string) => invoke<TrackingState>('tracking_review', { installId, id }),
  save: (installId: string, id: string, draft: InstallDraft, paths: string[], link: boolean, reviewed?: string) =>
    invoke<SavedInstallation>('tracking_save', { installId, id, draft, paths, link, ...(reviewed ? { reviewed } : {}) }),
}

// Only current observations are eligible for a version comparison. Historical
// records are shown in the timeline even if their files have been replaced.
export function verifiedFinding(report: InstallationReport | undefined, url?: string | null, links?: RepositoryLinks[]) {
  const key = (s?: string | null) => repositoryRoot(repositoriesFor(links, s)?.primary_url ?? s ?? '')?.toLowerCase()
  const id = key(url)
  if (!id || !report) return
  const matches = (r: InstallRecord) => key(r.project) === id && r.files.some(f =>
    f.selected && f.sha256 && !f.shared && f.change !== 'moved' && f.change !== 'removed' &&
    /\.(dll|asi|luau|rpf)$/i.test(f.path))
  const hits = report.findings.filter(r => r.confidence === 'verified' && matches(r))
  const saved = report.history.find(r => r.current === 'current' && matches(r))
  if (!hits.length) return saved
  const version = (r: InstallRecord) => r.version?.replace(/^v(?=\d)/i, '')
  if (hits.some(r => version(r) !== version(hits[0]))) return
  if (saved && version(saved) === version(hits[0])) return saved
  return hits[0]
}
