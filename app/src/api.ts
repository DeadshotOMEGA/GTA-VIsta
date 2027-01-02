// Typed wrappers around the Rust commands. Types mirror the serde shapes in aviary-core.
import type { ApiUsage, NetworkError, SourceStatus } from './network'
import type { BindingReport } from './keyBindings'
import type { FrameworkReport, FrameworkPackage, InstallerResult, FrameworkRelease, LogLine, Rules, AuthorRequirements } from './frameworks'
import type { Diagnostics } from './diagnostics'
import { invoke } from '@tauri-apps/api/core'

export interface ModAppearance {
  name: string | null
  image_revision: string | null
}

export type Text = Record<string, string>
export type Trust = 'checked' | 'signed' | 'unverified'
export type BuildStatus = 'works' | 'untested' | 'broken'

export interface BuildDef {
  id: string
  name: string
  exe: string[]
  mods_dirs: string[]
  processes: string[]
  exe_files?: boolean
}

export interface ReleaseIdentity { asset_id:number; uploaded?:string | null; published?:string | null; designated:boolean }
export interface ModVersion {
  identity?:ReleaseIdentity
  version: string
  released: string
  asset: { url: string; sha256: string; size: number }
  builds: Record<string, BuildStatus>
  install: { from: string; to: string; program?: boolean }[]
  keep_on_update: string[]
  launch?: { from: string; label: Text }[]
  installer?: { file: string; install_args?: string[]; uninstall_args?: string[]; uninstall_help?: Text }
  ini?: { file: string; section: string; key: string; value: string }[]
  extras?: ExtraSpec[]
  reviewed?: { by: string; on: string; notes: string }
  changelog?: Text
  available?: boolean
}

export interface ModEntry {
  id: string
  name: string
  author: string
  homepage: string
  license: string
  kind: 'mod' | 'framework'
  category: string[]
  summary: Text
  description: Text
  how_to_use: Text
  images: string[]
  claims: { files: string[]; hotkeys: string[] }
  requires: { id: string; min?: string }[]
  conflicts: string[]
  versions: ModVersion[]
  downloads?: number
  repo_created?: string
  stars?: number
  forks?: number
  external_stats?: ExternalStats
}

/** Popularity numbers from a site other than GitHub, filled in by a curator. */
export interface ExternalStats {
  site: string
  url: string
  downloads?: number
  likes?: number
  checked: string
}

/** How well a mod fits a build (computed by the engine, including the helpers it needs). */
export type Fit =
  | { fit: 'works' }
  | { fit: 'likely'; via: string }
  | { fit: 'untested' }
  | { fit: 'made_for'; builds: string[] }
  | { fit: 'broken' }
  | { fit: 'impossible'; reason: 'exe_files' }

export interface CatalogMod {
  key: string
  source_id: string
  source_name: string
  trust: Trust
  entry: ModEntry
  /** Per build id. */
  fit?: Record<string, Fit>
}

export interface Catalog {
  safety_warnings?:Record<string,string>
  dependency_warnings?: Record<string, import('./details').DependencyWarning[]>
  builds: BuildDef[]
  mods: CatalogMod[]
  source_status: SourceStatus[]
  problems: { source_id: string; source_name: string; kind: string; detail: string; network: NetworkError | null }[]
  offline: boolean
  generated: string | null
}

export interface Install {
  id: string
  build_id: string
  exe: string
  label: string
  origin: 'scan' | 'americas_launcher' | 'manual'
  mods_dir?: string
  version?: string
}

export interface Boot {
  preview_22?: boolean
  preview_23?: boolean
  vodka_release?: AlCandidate | null
  version: string
  sidebar_collapsed: boolean
  library_sort: string
  auto_stage_downloads: boolean
  release_retention: number
  first_run_done: boolean
  language: string | null
  theme: string
  safety_notice_seen: boolean
  installs: Install[]
  active: string | null
  americas_found: boolean
  americas_choice: 'imported' | 'declined' | null
  americas_launcher_exe: boolean
}

export interface Detected {
  build_id: string
  build_name: string
  exe: string
  label: string
  has_mods_dir: boolean
}

export interface AlCandidate {
  build_id: string
  exe: string
  label: string
  mods_dir: string | null
  scripts_dir: string | null
  plugins_dir: string | null
  version: string | null
  preferred: boolean
}

export interface AlImport {
  config_path: string
  game_folder: string | null
  language: string | null
  candidates: AlCandidate[]
}

export interface ExtraSpec {
  id: string
  label: Text
  about?: Text
  disk_mb: number
}

export interface ExtraRecord {
  id: string
  dir: string
  spec: string
  installed_at: string
}

export interface ExtraPlan {
  need_bytes: number
  free_bytes: number | null
  enough_space: boolean
}

export interface InstalledMod {
  key: string
  id: string
  name: string
  source: string
  version: string
  enabled: boolean
  kind: 'mod' | 'framework'
  files: { path: string; sha256: string; size: number }[]
  requires: string[]
  installed_at: string
  how_to_use: Text
  programs?: { label: Text; path: string }[]
  installer?: { file: string; uninstall_args: string[]; uninstall_help: Text }
  extras?: ExtraRecord[]
  /** Set while it runs on another mod's copy of a helper (a ViceHook mod on VISE). */
  host?: { key: string; helper: string }
  provides?: { key: string; version: string; files?: string[] }[]
  /** Set on a helper switched off because this mod brings its own copy of it (ViceHook for VISE). */
  off_for?: string
}

export interface InstallState {
  mods: Record<string, InstalledMod>
  safe_mode: { ours: string[]; foreign: string[]; since: string } | null
  pinned?: string[]
}

export interface ForeignFile {
  path: string
  name: string
  enabled: boolean
  size: number
  /** Name of the mod (VISE) whose own copy runs instead. */
  off_for?: string
}

export type ModLink = {
  url: string
  installer_url: string | null
  method: 'manual' | 'exe' | 'bat' | 'archive' | 'cmd' | 'msi' | 'ps1' | 'script' | 'unknown'
  version: string | null
}

export interface MatchCandidate {
  url: string
  reason: 'name' | 'manifest' | 'readme' | 'hash' | 'linked' | 'file'
  version: string | null
  installer_url: string | null
}

export interface ManagedItem {
  path: string
  name: string
  enabled: boolean
  installed_version: string | null
  evidence: 'manifest' | 'manifest_mismatch' | 'recorded' | 'vista' | 'hash' | null
  link: ModLink | null
  /** Project settings bind to a reviewed set of files and leave file data intact. */
  project_link?: ModLink | null
  candidates: MatchCandidate[]
  changed: boolean
  sha256: string | null
}

export interface ProjectHit {
  url: string
  description: string
}

export interface ProjectInfo {
  network?: NetworkError | null
  url: string
  version: string | null
  release_url: string
  installer_url: string | null
  installer_kind: string | null
}

export type PackageFolder = 'downloads' | 'staging'
export type StorageFolder = PackageFolder | 'applications'
export interface StorageInfo {
  applications: string
  library_bytes: number
  downloads: string
  staging: string
}

/** Current relative paths under a verified package's staging directory. */
export interface StageInspection {
  content_root?: string
  override_method?: import('./details').PackageMethod
  project_default?: boolean
  interfaces?: Record<string, string[]>
  installers: string[]
  payloads: string[]
  preferred: string | null
  incomplete: boolean
}

export interface PackageInfo {
  identity?: ReleaseIdentity
  payloads?: Record<string,string>
  size?: number
  /** Present only when the current staging attempt needs a decision. */
  stage_review?: { largest_path: string; largest_bytes: number; total_bytes: number; large_count: number }
  inspection?: StageInspection | null
  id: string
  key: string
  name: string
  project: string | null
  version: string
  url: string
  status: 'downloaded' | 'staged'
  downloads: boolean
  filename: string
  digest: string
  method: 'exe' | 'bat' | 'manual' | 'unknown' | 'mixed'
  files: string[]
  stage_error: string | null
  installer_url: string | null
  fallback_used?: string | null
  downloaded_at: string
}

export interface Problem {
  key: string
  name: string
  path: string
  kind: 'missing' | 'changed'
}

export interface Installed {
  package_versions?: Record<string, string>
  state: InstallState
  foreign: ForeignFile[]
  repair: { recovery: string | null; problems: Problem[]; roots_missing: boolean }
  build_id: string
  build_name: string
  mods_dir: string
  can_play: boolean
}

export type Action = 'install' | 'update' | 'enable' | 'nothing'

export interface PlannedMod {
  key: string
  name: string
  version: string
  action: Action
  dependency: boolean
  trust: Trust
  kind: 'mod' | 'framework'
}

export type PlanWarning =
  | { kind: 'untested'; key: string; name: string }
  | { kind: 'likely'; key: string; name: string; via: string }
  | { kind: 'made_for'; key: string; name: string; builds: string[] }
  | { kind: 'unverified'; key: string; name: string; source: string }
  | { kind: 'hotkey'; key: string; name: string; other: string; hotkey: string }
  | { kind: 'foreign_file'; path: string }
  | { kind: 'host'; host: string; helper: string; mods: string[]; off: string | null; own?: string[]; loose: string[] }

export interface InstallPlan {
  steps: PlannedMod[]
  conflicts: { new_key: string; new_name: string; other_key: string; other_name: string; path: string }[]
  warnings: PlanWarning[]
  blocked: string | null
}

export interface Report {
  done: string[]
  changed_files: string[]
  backed_up: string[]
  how_to_use: Record<string, Text>
  run_installers?: string[]
  /** Mods that moved onto another mod's copy of a helper, by that mod's name. */
  moved_on?: Record<string, string[]>
  moved_back?: string[]
  /** Mods placed again because their list entry changed. */
  refreshed?: string[]
  /** The game's own copies of a helper switched off because a mod that is on brings its own (VISE). */
  foreign_off?: string[]
  /** Such copies switched back on. */
  foreign_on?: string[]
}

export interface RepositoryLinks {
  primary_url: string
  fallback_url: string | null
  installer_url: string | null
}

export interface SourceView {
  added_at?: string | null
  project?: string | null
  id: string
  name: string
  kind: 'official' | 'github' | 'gitea' | 'registry' | 'registry_signed'
  detail: string
  enabled: boolean
  removable: boolean
}

/** What a failed command returns. `kind` picks the message and button in the UI. */
export interface UiError {
  network?: NetworkError | null
  limit_mib?: number
  kind: string
  detail: string
}

export function isUiError(e: unknown): e is UiError {
  return typeof e === 'object' && e !== null && 'kind' in e && 'detail' in e
}

export function toUiError(e: unknown): UiError {
  if (isUiError(e)) return e
  return { kind: 'other', detail: String(e) }
}

/** Keep query parameters and fragments out of displayed source URLs and diagnostics. */
export const sourceDisplay = (value: string) => value.split(/[?#]/, 1)[0]

export function sourceError(e: unknown): UiError {
  const { kind, detail, network } = toUiError(e)
  if (network) return { kind, detail: sourceDisplay(detail), network }
  const message = ['invalid', 'not_found', 'network'].includes(kind) ? 'source_' + kind
    : kind === 'bad_signature' ? kind : 'sources'
  return { kind: message, detail: sourceDisplay(detail) }
}

export type CatalogMode = 'snapshot' | 'due' | 'releases' | 'source' | 'source_due'
// Watching local usage is passive, including after actions that must never be replayed.
function observed<T>(command: string, args?: Record<string, unknown>) {
  return invoke<T>(command, args).finally(() => window.dispatchEvent(new Event('usage-changed')))
}

const fingerprints = new Map<string, string>()
const checked = (installId: string) => fingerprints.has(installId) ? { fingerprint: fingerprints.get(installId) } : {}
export const api = {
  modAppearances: () => invoke<Record<string, ModAppearance>>('mod_appearances'),
  modImage: (key: string) => invoke<string | null>('mod_image', { key }),
  saveModAppearance: (key: string, patch: { name?: string; image?: string }) =>
    invoke<ModAppearance>('save_mod_appearance', { key, patch }),
  apiUsage: () => invoke<ApiUsage[]>('api_usage'),
  diagnosticResults: (installId: string) => invoke<Diagnostics>('diagnostic_results', { installId }),
  runDiagnostics: (installId: string) => invoke<Diagnostics>('run_vise_diagnostics', { installId }),
  validateScript: (installId: string, path: string) => invoke<Diagnostics>('validate_luau_script', { installId, path }),
  validateScripts: (installId: string) => invoke<Diagnostics>('validate_all_luau_scripts', { installId }),
  cancelDiagnostics: (installId: string) => invoke<void>('cancel_diagnostics', { installId }),
  frameworks: (installId: string) => invoke<FrameworkReport>('framework_scan', { installId }).then(scan => {
    if (scan.fingerprint) fingerprints.set(installId, scan.fingerprint)
    return scan
  }),
  inspectBindingConfig: (r: BindingReport) =>
    invoke<import('./keyBindings').ConfigInspection | null>('inspect_binding_config', { installId: r.install_id, revision: r.revision }),
  changeBinding: (r: BindingReport, request: object) =>
    invoke<import('./keyBindings').Proposal|null>('change_binding',{installId:r.install_id,revision:r.revision,stamp:r.workspace?.stamp,request}),
  bindingReadme: (project:string,clue:string,refresh:boolean,installId?:string|null) =>
    invoke<import('./keyBindings').SearchResult>('binding_readme',{project,clue,refresh,installId:installId??null}),
  exportBindings: (r:BindingReport,request:object) =>
    invoke<boolean>('binding_export',{installId:r.install_id,revision:r.revision,stamp:r.workspace?.stamp,request}),
  bindingFolder: (installId:string) => invoke<void>('binding_folder',{installId}),
  scanBindings: (installId: string, revision: string) =>
    invoke<BindingReport>('scan_key_bindings', { installId, revision }),
  scanStagedBindings: (installId: string, revision: string, packageId: string) =>
    invoke<import('./stagedBindings').StagedBindingReport>('scan_staged_bindings', {
      installId, revision, packageId,
    }),
  ignoreBindingScanFile: (installId: string, revision: string, file: string, ignore: boolean) =>
    invoke<BindingReport>('ignore_binding_scan_file', { installId, revision, file, ignore }),
  reviewBinding: (installId: string, revision: string, groupId: string, decision: 'keep' | 'reopen') =>
    invoke<BindingReport>('review_key_binding', { installId, revision, groupId, decision }),
  frameworkLogs: (installId: string) => invoke<LogLine[]>('framework_logs', { installId }),
  frameworkRules: () => invoke<Rules>('framework_rules'),
  frameworkReleases: () => invoke<FrameworkRelease[]>('framework_releases', { online: false }),
  checkFrameworks: (installId: string, only?: string) => invoke<FrameworkRelease[]>('framework_releases', { online: true, installId, only: only ?? null }),
  releaseNotesPage: (url: string, page: number, includeInstaller: boolean) =>
    invoke<import('./details').NotesPage>('release_notes_page', { url, page, includeInstaller }),
  packageGuidance: (id: string | null, release: string) =>
    invoke<[import('./details').PackageGuide | null, import('./details').Guide]>('package_guidance', { id, release }),
  setPackageMethod: (pkg: PackageInfo, method: string, future: boolean) =>
    invoke<void>('set_package_method', { id: pkg.id, digest: pkg.digest, method, future }),
  checkRequirements: (url: string, online: boolean) => invoke<AuthorRequirements | null>('author_requirements', { url, online }),
  frameworkPackages: (installId: string) => invoke<FrameworkPackage[]>('framework_packages', { installId }),
  stageFrameworkPackage: (installId: string, id: string) => invoke<PackageInfo>('stage_framework_package', { installId, id }),
  openFrameworkPackage: (installId: string, id: string, folder: PackageFolder) =>
    invoke<void>('open_framework_package', { installId, id, folder }),
  runViseInstaller: (installId: string, id: string) => invoke<InstallerResult | null>('run_vise_installer', { installId, id }),
  downloadFramework: (id: string, version: string) => observed<PackageInfo>('download_framework', { id, version }),
  localFramework: (installId: string, id: string, version: string) =>
    invoke<PackageInfo | null>('local_framework', { installId, id, version }),
  packages: () => invoke<PackageInfo[]>('packages'),
  downloadMod: (key: string, version: string, asset: ModVersion['asset'], identity?:ReleaseIdentity) => observed<PackageInfo>('download_mod', { key, version, asset,identity }),
  localProjectZip: (key: string) => invoke<PackageInfo | null>('local_project_zip', { key }),
  localRelease: (key: string, version: string, asset: ModVersion['asset'], identity?:ReleaseIdentity) => invoke<PackageInfo | null>('local_release', { key, version, asset,identity }),
  stageDownload: (id: string) => invoke<PackageInfo>('stage_download', { id }),
  confirmLargeStage: (id: string, digest: string) => invoke<PackageInfo>('confirm_large_stage', { id, digest }),
  dismissLargeStage: (id: string, digest: string) => invoke<void>('dismiss_large_stage', { id, digest }),
  clearProjectPackages: (id: string) =>
    invoke<import('./installation').ReleaseRetention>('clear_project_packages', { id }),
  removeUninstalledProject: (sourceId: string | null, packageId: string | null) =>
    invoke<import('./installation').ReleaseRetention>('remove_uninstalled_project', { sourceId, packageId }),
  openPackage: (id: string, folder: PackageFolder) => invoke<void>('open_package', { id, folder }),
  savePackageVersion: (installId: string, key: string, version: string | null) =>
    invoke<void>('save_package_version', { installId, key, version }),
  saveVersion: (installId: string, item: ManagedItem, version: string | null) =>
    invoke<void>('save_version', { installId, ...checked(installId), path: item.path, sha256: item.sha256, version }),
  manageScan: (installId: string) => invoke<ManagedItem[]>('manage_scan', { installId }),
  saveProjectMatch: (installId: string, project: string, files: { path: string; sha256: string }[], link: ModLink | null) =>
    invoke<void>('save_project_match', { installId, ...checked(installId), project, files, link }),
  saveMatch: (installId: string, item: ManagedItem, link: ModLink | null) =>
    invoke<void>('save_match', { installId, ...checked(installId), path: item.path, sha256: item.sha256, link }),
  searchProjects: (host: 'github.com' | 'git.gtahub.st', query: string) =>
    observed<ProjectHit[]>('search_projects', { host, query }),
  projectInfo: (url: string) => invoke<ProjectInfo>('project_info', { url }),
  selectRelease: (installId: string, exe: string) => invoke<Boot>('select_release', { installId, exe }),
  bootstrap: () => invoke<Boot>('bootstrap'),
  setPrefs: (prefs: {
    sidebar_collapsed?: boolean
    library_sort?: string
    auto_stage_downloads?: boolean
    release_retention?: number
    language?: string | null
    theme?: string
    first_run_done?: boolean
    safety_notice_seen?: boolean
    americas_declined?: boolean
  }) => invoke<Boot>('set_prefs', { prefs }),
  americasPreview: () => invoke<AlImport | null>('americas_preview'),
  americasImport: () => invoke<Boot>('americas_import'),
  scan: () => invoke<Detected[]>('scan'),
  scanStop: () => invoke<void>('scan_stop'),
  resolveFolder: (path: string) => invoke<Detected[]>('resolve_folder', { path }),
  addInstall: (detected: Detected, makeActive = true) => invoke<Boot>('add_install', { detected, makeActive }),
  removeInstall: (id: string) => invoke<Boot>('remove_install', { id }),
  setActive: (id: string) => invoke<Boot>('set_active', { id }),
  catalog: (mode: CatalogMode = 'snapshot', sourceId?: string) => invoke<Catalog>('catalog', { mode, sourceId: sourceId ?? null }),
  installed: () => invoke<Installed | null>('installed'),
  planInstall: (key: string, version?: string) => invoke<InstallPlan>('plan_install', { key, version: version ?? null }),
  apply: (steps: PlannedMod[], disableFirst: string[] = []) => observed<Report>('apply', { steps, disableFirst }),
  setEnabled: (key: string, enabled: boolean, cascade = false, disableFirst: string[] = []) =>
    invoke<Report>('set_enabled', { key, enabled, cascade, disableFirst }),
  updateMod: (key: string, version?: string) => observed<Report>('update_mod', { key, version: version ?? null }),
  previousVersion: (key: string) => invoke<string | null>('previous_version', { key }),
  uninstall: (key: string, cascade = false) => invoke<Report>('uninstall', { key, cascade }),
  setPinned: (key: string, pinned: boolean) => invoke<void>('set_pinned', { key, pinned }),
  takeLinks: () => invoke<string[]>('take_links'),
  modLists: () => invoke<ListsView>('mod_lists'),
  saveList: (name: string, mods?: string[]) => invoke<ListsView>('save_list', { name, mods: mods ?? null }),
  renameList: (from: string, to: string) => invoke<ListsView>('rename_list', { from, to }),
  deleteList: (name: string) => invoke<ListsView>('delete_list', { name }),
  switchList: (name: string) => invoke<Report>('switch_list', { name }),
  exportList: (name: string) => invoke<string>('export_list', { name }),
  importPreview: (text: string) => invoke<ImportPreview>('import_preview', { text }),
  launchProgram: (key: string, index: number) => invoke<void>('launch_program', { key, index }),
  runInstaller: (key: string, uninstall: boolean) => invoke<number | null>('run_installer', { key, uninstall }),
  extraPlan: (key: string, id: string) => invoke<ExtraPlan>('extra_plan', { key, id }),
  installExtra: (key: string, id: string) => invoke<void>('install_extra', { key, id }),
  cancelExtra: () => invoke<void>('cancel_extra'),
  removeExtra: (key: string, id: string) => invoke<void>('remove_extra', { key, id }),
  setForeignEnabled: (installId: string, path: string, enabled: boolean) =>
    invoke<void>('set_foreign_enabled', { installId, ...checked(installId), path, enabled }),
  safeMode: (on: boolean) => invoke<void>('safe_mode', { on }),
  fix: (key: string) => invoke<Report>('fix', { key }),
  play: (normal: boolean) => invoke<[boolean,string[]]|boolean>('play',{normal}),
  openModsFolder: () => invoke<void>('open_mods_folder'),
  openLink: (url: string) => invoke<void>('open_link', { url }),
  repositories: () => invoke<RepositoryLinks[]>('repositories'),
  setRepositories: (links: RepositoryLinks) => invoke<RepositoryLinks[]>('set_repositories', { links }),
  sources: () => invoke<SourceView[]>('sources'),
  addSource: (url: string, publicKey?: string) => observed<SourceView[]>('add_source', { url, publicKey: publicKey ?? null }),
  setSource: (id: string, enabled: boolean | null, remove = false) => observed<SourceView[]>('set_source', { id, enabled, remove }),
  storage: () => invoke<StorageInfo>('storage'),
  setStorage: (folder: StorageFolder, path: string | null) => invoke<StorageInfo>('set_storage', { folder, path }),
  openStorage: (folder: StorageFolder) => invoke<void>('open_storage', { folder }),
  cleanUp: () => invoke<StorageInfo>('clean_up'),
  diagnostics: () => invoke<string>('diagnostics'),
}

/** Text in the current language, falling back to English. */
export function tr(text: Text | undefined, lang: string): string {
  if (!text) return ''
  return text[lang] ?? text.en ?? Object.values(text)[0] ?? ''
}

export { compareVersions, latestVersion } from './releases'

export interface ModList {
  name: string
  mods: string[]
}
export interface ListsView {
  active: string
  lists: ModList[]
}
export type SharedSource = 'official' | { registry: { url: string; public_key?: string } } | { github: { repo: string } }
export interface ImportItem {
  id: string
  name: string
  version: string
  key: string | null
  status: 'installed' | 'install' | 'needs_source' | 'not_found' | 'not_switchable'
  source: SharedSource
}
export interface ImportPreview {
  list: { name: string; build: string; mods: { id: string; name: string; version: string }[] }
  items: ImportItem[]
  missing_sources: SharedSource[]
}
