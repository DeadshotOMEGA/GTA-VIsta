export type ComponentStatus = 'loaded' | 'detected' | 'disabled' | 'missing' | 'failed' | 'unknown'
export interface Dependency {
  id: string
  provider: string | null
  min: string | null
  optional: boolean
  status: 'satisfied' | 'missing' | 'conflict' | 'warning' | 'unconfirmed' | 'unknown'
  evidence: string
}
export interface Component {
  id: string
  name: string
  version: string | null
  project: string | null
  path: string | null
  parent: string | null
  abi?: string | null
  native_dlls?: number | null
  loaded_files?: string[]
  status: ComponentStatus
  provides: string[]
  dependencies: Dependency[]
  evidence: string[]
}
export interface ModReport extends Omit<Component, 'id' | 'parent' | 'provides'> {
  path: string
}
export interface Issue {
  id: string
  severity: 'warning' | 'error' | 'info'
  title: string
  detail: string
  action: string
  component: string | null
  path: string | null
}
export interface LoaderRoots {
  mods: string
  plugins: string
  scripts: string
  script_token?: string
  native: string[]
  native_enabled: boolean
  vise: boolean
  luau: boolean
  vicehook: boolean
  vise_vicehook: boolean
  shvi: boolean
  bridge: boolean
}

export interface InventoryFile {
  path: string
  name: string
  location: string
  loader: 'native' | 'vise' | 'vicehook' | 'shvi' | 'unknown'
  role: 'plugin' | 'script' | 'runtime' | 'framework' | 'support'
  enabled: boolean
  eligible: boolean
  sha256: string | null
  version: string | null
  project: string | null
  owner: string | null
  toggle: boolean
  linkable: boolean
  evidence: string[]
  size: number
}

export interface PluginConflict {
  id: string
  kind: 'duplicate' | 'renamed' | 'version'
  a: string
  b: string
  reviewed: boolean
  disable: string | null
}

export interface Inventory {
  files: InventoryFile[]
  conflicts: PluginConflict[]
  warnings: string[]
  managed: import('./api').ManagedItem[] | null
  installation: import('./installation').InstallationReport | null
  roots: LoaderRoots
}

export interface FrameworkReport {
  binding_revision?: string
  launch?: import('./portable').LaunchReport
  fingerprint?: string
  runner_dir?: string
  repairs?: { id: string; project: string; old: string; new: string; loader: string; version: string | null; reason: string }[]
  distributions?: { component: string; path: string; project: string; release: string; entry: string }[]
  inventory?: Inventory
  install_id: string
  runner: string
  runner_version: string | null
  build: string | null
  scanned_at: string
  session_at: string | null
  rules_origin: string
  bundle_files?: {
    path: string
    sha256: string
    project: string
    method?: 'bat' | 'exe' | 'archive' | 'manual'
    installer?: string
    version?: string
  }[]
  components: Component[]
  mods: ModReport[]
  issues: Issue[]
}
export interface LogLine {
  source: string
  level: string
  text: string
}
export interface FrameworkRelease {
  digest?: string | null
  released?: string | null
  network?: import('./network').NetworkError | null
  id: string
  version: string | null
  downloadable: boolean
  import_zip?: string | null
  project: string
  error: string | null
  checked_at: string
}
export interface RuleNeed {
  any_of: string[]
  min?: string | null
  optional?: boolean
}
export interface Rule {
  id: string
  name: string
  project?: string | null
  files: string[]
  requires?: RuleNeed[]
  sources?: string[]
  conflicts?: {id:string; version?:string; code:string}[]
}
export interface Rules {
  revision: number
  frameworks: Rule[]
  mods: Rule[]
}
export interface AuthorRequirements {
  guide?: import('./details').Guide | null
  install?: string | null
  install_checked?: boolean
  project: string
  checked_at: string
  hints: string[]
}

export interface FrameworkPackage {
  digest?: string | null
  id: string
  framework: string
  version: string
  filename: string
  staged: boolean
  downloaded: boolean
  installers: string[]
  tracked: boolean
  can_run: boolean
}

export interface InstallerResult {
  exit_code: number | null
  moved: string[] | null
}
