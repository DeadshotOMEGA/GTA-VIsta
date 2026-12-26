import { releaseLabel } from '../releases'
import { LaunchReport } from '../components/LaunchReport'
import { CopyPath, Distribution, Repairs } from '../components/Recovery'
import { Conflicts, ScanWarnings } from '../components/Inventory'
import { InstallationDetails } from '../components/Installation'
import { useInstallation } from '../hooks/useInstallation'
import { networkMessage, showApiUsage } from '../network'
import { useEffect, useMemo, useRef, useState } from 'react'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import {
  Activity, ArrowRight, Blocks, Boxes, Braces, CheckCircle2, ChevronDown, ChevronRight, CircleAlert, CircleHelp,
  Download, ExternalLink, FileArchive, FileText, FolderOpen, GitFork, Keyboard, Monitor, MousePointer2, Network,
  Package, PanelsTopLeft, Play, Plug, PowerOff, RefreshCw, ScanLine, ShieldCheck, Stethoscope, TriangleAlert, XCircle,
} from 'lucide-react'
import { api, sourceDisplay, toUiError, type PackageFolder, type PackageInfo } from '../api'
import type { ComponentStatus, FrameworkPackage, FrameworkRelease, FrameworkReport, InstallerResult } from '../frameworks'
import { Dialog } from '../components/Dialog'
import { Diagnostics } from '../components/Diagnostics'
import { DownloadFeedback } from '../components/DownloadAction'
import { ErrorBox } from '../components/ErrorBox'
import { FrameworkLogs } from '../components/FrameworkLogs'
import { EmptyIcon, Loading } from '../components/Visuals'
import { keys, useFrameworkReleases, useFrameworks, useInstalled } from '../hooks/data'
import type { DownloadNotice } from '../hooks/downloads'
import { useLargeStage } from '../hooks/useLargeStage'
import { isNewerRelease } from '../manage'
import { frameworkGraph, issueMatches, localReleases, searchGraph, updateTarget, type Finding, type Framework, type Graph, type GraphNode, type Health } from './frameworkGraph'
import './Frameworks.css'

interface Props {
  downloads: import('../hooks/downloads').Downloads
  installId: string | null
  query: string
  focusId?: string
  onClear: () => void
  onAddGame: () => void
  onManage: (path: string) => void
}

const panels = { label: Boxes, tree: Network, issues: TriangleAlert, diagnostics: Stethoscope }
type Panel = keyof typeof panels
const filters: Health[] = ['all', 'attention', 'uncertain', 'loaded', 'disabled']
const icons = {
  native: Monitor, vise: Blocks, vicehook: Plug, 'vise-vicehook': GitFork, shvi: Braces,
  'vise-shvi': GitFork, kerosene: Activity, 'vise-menu': PanelsTopLeft, 'vise-luau': Braces,
  'vise-vfs': FolderOpen, 'vise-mnk': Keyboard, 'vise-textures': Boxes, uikit: MousePointer2,
}

function date(time: string, locale: string) {
  const value = new Date(time)
  return Number.isNaN(value.getTime()) ? time : value.toLocaleString(locale, { dateStyle: 'medium', timeStyle: 'short' })
}

function capabilityName(id: string) {
  const labels: Record<string, string> = { vicehook: 'ViceHook', shvi: 'ScriptHook VI', luau: 'Luau' }
  return labels[id] ?? id
}

function Status({ value }: { value: ComponentStatus }) {
  const { t } = useTranslation()
  const Icon = { loaded: CheckCircle2, detected: ScanLine, failed: XCircle, disabled: PowerOff, missing: CircleAlert, unknown: CircleHelp }[value] ?? CircleHelp
  return <span className="fw-status" data-status={value}><Icon size={13} />{t('frameworks.' + value)}</span>
}

function Environment({ report, issues, onIssues }: { report: FrameworkReport; issues: Finding[]; onIssues: () => void }) {
  const { t, i18n } = useTranslation()
  const native = report.components.find(c => c.id === 'native')
  const disk = report.launch?.state ? (i18n.language === 'nl' ? 'Op schijf' : 'On disk') : t('frameworks.environment')
  const alerts = issues.filter(i => i.severity !== 'info')
  const alertCount = alerts.length + (report.inventory?.conflicts.filter(c => !c.reviewed).length ?? 0)
  const Icon = alertCount ? TriangleAlert : CheckCircle2
  const count = (suffix: RegExp) => report.inventory
    ? report.inventory.files.filter(f => f.eligible && suffix.test(f.name)).length
    : report.mods.filter(m => suffix.test(m.path)).length
  return (
    <section className="fw-environment" aria-label={disk}>
      <div className="fw-overview">
        <h2><Activity size={18} />{disk}</h2>
        <button type="button" className="fw-summary" data-status={alerts[0]?.severity ?? (alertCount ? 'warning' : 'loaded')} onClick={onIssues}>
          <Icon size={15} />{alertCount ? t('frameworks.issueCount', { count: alertCount }) : t('frameworks.noWarnings')}
          <ChevronRight size={15} />
        </button>
      </div>
      <dl>
        <div><dt>{t('frameworks.runner')}</dt><dd>{report.runner} {report.runner_version || ''}</dd></div>
        <div><dt>{t('frameworks.gameBuild')}</dt><dd>{report.build || t('frameworks.unknown')}</dd></div>
        <div><dt>{t('frameworks.native')}</dt><dd>{t('frameworks.' + (native?.status ?? 'unknown'))}</dd></div>
        <div><dt>{t('frameworks.plugins')}</dt><dd>{count(/\.(?:asi|dll)(?:\.off)?$/i)}</dd></div>
        <div><dt>{t('frameworks.scripts')}</dt><dd>{count(/\.luau(?:\.off)?$/i)}</dd></div>
      </dl>
      <footer className="fw-meta">
        <span>{t('frameworks.lastScan')} · {date(report.scanned_at, i18n.language)}</span>
        {!report.launch?.state && <span>{t('frameworks.lastGame')} · {report.session_at ? date(report.session_at, i18n.language) : t('frameworks.unknown')}</span>}
        <span><ShieldCheck size={13} />{t('frameworks.' + report.rules_origin, { defaultValue: report.rules_origin })}</span>
      </footer>
    </section>
  )
}

function Findings({ issues, graph, onCard, onManage }: {
  issues: Finding[]; graph: Graph; onCard: (id: string) => void; onManage: Props['onManage']
}) {
  const { t } = useTranslation()
  return (
    <ul className="fw-findings">
      {issues.map(issue => {
        const component = graph.nodes.get(issue.component ?? '')
        const file = [...graph.nodes.values()].find(n => n.file === issue.path)
        const Icon = issue.severity === 'warning' ? TriangleAlert : CircleAlert
        return (
          <li key={issue.id} data-status={issue.severity}>
            <Icon size={18} />
            <div>
              <h3>{issue.title} <span>{t('frameworks.' + (issue.severity === 'error' ? 'errors' : issue.severity))}</span></h3>
              <p>{issue.detail}</p>
              <p className="fw-action">{issue.action}</p>
              <div className="row">
                {component && <button className="btn-link" type="button" onClick={() => onCard(component.id)}>
                  {component.item.name}<ArrowRight size={14} /></button>}
                {file?.file && <button className="btn-link" type="button" onClick={() => onManage(file.file!)}>
                  {t('frameworks.openManage', { name: file.item.name })}<ArrowRight size={14} /></button>}
              </div>
            </div>
          </li>
        )
      })}
    </ul>
  )
}

function DependencyTree({ graph, visible, start, filtering, onCard, onManage, onReset }: {
  graph: Graph; visible: Set<string>; start?: string; filtering: boolean; onCard: (id: string) => void
  onManage: Props['onManage']; onReset: () => void
}) {
  const { t } = useTranslation()
  const roots = start ? [start] : graph.roots
  const branches = [...visible].filter(id => graph.nodes.get(id)?.children.size)
  const [closed, setClosed] = useState(() => new Set(filtering || start ? [] : branches.filter(id => !roots.includes(id))))
  const toggle = (id: string) => setClosed(current => {
    const next = new Set(current)
    if (next.has(id)) next.delete(id)
    else next.add(id)
    return next
  })

  function branch(id: string, trail: string[]) {
    const node = graph.nodes.get(id)
    if (!node || !visible.has(id)) return null
    const { file, item } = node
    const cycle = trail.includes(id)
    const children = cycle ? [] : [...node.children].filter(child => visible.has(child))
    const open = !closed.has(id)
    const component = 'id' in item
    return (
      <li key={id}>
        <div className="fw-tree-row">
          {children.length > 0 ? (
            <button type="button" className="btn-icon" aria-label={item.name} aria-expanded={open} onClick={() => toggle(id)}>
              {open ? <ChevronDown size={16} /> : <ChevronRight size={16} />}
            </button>
          ) : <span className="fw-tree-leaf">{component ? <Blocks size={15} /> : <Package size={15} />}</span>}
          <button type="button" className="btn-link fw-node-name" onClick={() => component ? onCard(id) : onManage(file!)}>
            {item.name}
          </button>
          {item.version && <small className="muted">{item.version}</small>}
          {cycle ? <small>{t('frameworks.cycle')}</small> : node.parents.size > 1 && <small>{t('frameworks.shared')}</small>}
          {node.issues.some(i => i.severity !== 'info') && <TriangleAlert className="warn-text" size={15} aria-label={t('frameworks.attention')} />}
          <Status value={item.status} />
          {file && <button type="button" className="btn-icon" onClick={() => onManage(file)}
            title={t('frameworks.openManage', { name: item.name })} aria-label={t('frameworks.openManage', { name: item.name })}><ArrowRight size={15} /></button>}
        </div>
        {open && children.length > 0 && <ul>{children.map(child => branch(child, [...trail, id]))}</ul>}
      </li>
    )
  }

  return (
    <section className="fw-tree" aria-label={t('frameworks.tree')}>
      <div className="row">
        {start && <button type="button" className="btn-link" onClick={onReset}>{t('frameworks.showAll')}</button>}
        <button type="button" className="btn-secondary small" onClick={() => setClosed(new Set())}>{t('frameworks.expandAll')}</button>
        <button type="button" className="btn-secondary small" onClick={() => setClosed(new Set(branches))}>{t('frameworks.collapseAll')}</button>
      </div>
      <ul>{roots.map(id => branch(id, []))}</ul>
    </section>
  )
}

type PackageAction = PackageFolder | 'stage' | 'run'

function installerName(pkg?: FrameworkPackage) {
  return pkg?.installers[0]?.split(/[\\/]/).pop()
}

function FrameworkCard({ review, report, node, component, release, target, focused, graph, packages, onPackage, onTree, onIssues, onDownload, onVisit,
  runnerVersion, modsDir, onManage }: {
  review?: import('../review').ProjectReview
  runnerVersion: string | null; modsDir?: string; onManage: Props['onManage']
  packages?: FrameworkPackage[]; onPackage: (pkg: FrameworkPackage, action: PackageAction) => void
  report: FrameworkReport; node: GraphNode; component: Framework; release?: FrameworkRelease; target: string; focused: boolean; graph: Graph
  onTree: () => void; onIssues: () => void; onDownload: (release: FrameworkRelease, local?: boolean) => void; onVisit: (url: string) => void
}) {
  const { t, i18n } = useTranslation()
  const { locked } = useInstallation()
  const { id, name, version, path, provides, project, status, dependencies, evidence } = component
  const Icon = Object.hasOwn(icons, id) ? icons[id as keyof typeof icons] : Blocks
  const vodka = id === 'native' && component.native_dlls != null
  const standalone = id === 'shvi' && !!path
  const bridge = id === 'vise-shvi' && status !== 'missing'
  const location = modsDir && vodka ? modsDir : modsDir && standalone && path.startsWith('{mods}/')
    ? modsDir + '\\' + path.slice(7) : path
  const bundle = target !== id
  const targetName = graph.nodes.get(target)?.item.name ?? 'VISE'
  const targetVersion = graph.nodes.get(target)?.item.version
  const identified = review?.ready && review.installed && (review.decision || review.current) ? review.installed : targetVersion
  const sameRelease = review?.latest?.version === release?.version && !!release?.version
  const newer = !review?.mixed && !(sameRelease && (review?.current || review?.uncertain)) &&
    ((sameRelease && review?.replacement) || isNewerRelease(release?.version ?? null, identified ?? null))
  const { rows, hasRelease } = localReleases(packages ?? [], target, release?.version, release?.digest)
  const local = rows[0]
  const installer = installerName(local)
  const available = release?.version && release.downloadable && !release.error && packages && !hasRelease
  const issues = node.issues.filter(i => i.severity !== 'info')
  const repository = project || graph.nodes.get(target)?.item.project || release?.project
  const latest = release?.version ? releaseLabel(release.version, {version:release.version,released:release.released ?? ''},i18n.language) : t(!repository ? 'frameworks.unavailable' : !release ? 'frameworks.notChecked'
    : release.error ? 'frameworks.unavailable' : 'frameworks.noVersion')
  return (
    <li className="fw-card" data-focused={focused} tabIndex={-1}>
      <div className="fw-card-top">
        <span className="fw-icon" data-id={id}><Icon size={20} /></span>
        <h3>{name}</h3>
        {repository && <button className="btn-icon" type="button" title={repository}
          aria-label={t('frameworks.repository') + ' · ' + name} onClick={() => onVisit(repository)}><ExternalLink size={15} /></button>}
      </div>
      <div className="fw-badges">
        <Status value={status} />
        {issues.length > 0 && (
          <button className="fw-issue-link" type="button" data-status={issues[0].severity} onClick={onIssues}>
            <TriangleAlert size={13} />{t('frameworks.issueCount', { count: issues.length })}
          </button>
        )}
        {newer && <span className="fw-status" data-status="update">{t(sameRelease && review?.replacement ? 'release.replacement' : 'frameworks.update')}</span>}
        {sameRelease && review?.current && <span className="fw-status">{t('release.current')}</span>}
      </div>
      <dl>
        {vodka ? <>
          <div><dt>{t('frameworks.builtInto')}</dt><dd>VODKA {runnerVersion}</dd></div>
          <div><dt>{t('frameworks.currentDlls')}</dt><dd>{component.native_dlls}</dd></div>
        </> : standalone || bridge ? <>
          <div><dt>{t(bridge ? 'frameworks.builtInto' : 'frameworks.standalone')}</dt>
            <dd>{bridge ? 'VISE ' + (targetVersion ?? '') : version || t('frameworks.noReleaseId')}</dd></div>
          <div><dt>{t(bridge ? 'frameworks.pluginApi' : 'frameworks.loggedApi')}</dt>
            <dd>{component.abi ?? t('frameworks.noApi')}</dd></div>
        </> : <>
          <div><dt>{t('frameworks.installed')}</dt><dd>{status === 'missing' ? '—' : review?.mixed ? t('release.mixed') : (bundle ? version : identified) || t('frameworks.unknown')}</dd></div>
          <div><dt>{bundle ? t('frameworks.bundle', { name: targetName }) : t('frameworks.latest')}</dt>
            <dd className={newer ? 'fw-update' : ''}>{latest}</dd></div>
        </>}
      </dl>
      {vodka && <div className="fw-loader">
        {!!component.loaded_files?.length && <strong>{t('frameworks.nativeLoaded', { count: component.loaded_files.length })}</strong>}
        <span>{t('frameworks.nativeHelp')}</span>
      </div>}
      {standalone && <div className="fw-loader"><span className="path">ScriptHookVI.dll</span>
        <span>{t('frameworks.standaloneHelp')}</span>
        {!!component.loaded_files?.length && <strong>{component.loaded_files.slice(0, 3).join(' · ')}{component.loaded_files.length > 3 ? ' …' : ''}</strong>}</div>}
      {provides.length > 0 && <div className="fw-provides"><small>{t('frameworks.provides')}</small>
        {provides.map(value => <span key={value}>{graph.nodes.get(value)?.item.name ?? capabilityName(value)}</span>)}
      </div>}
      {id === 'vise' && local?.staged && installer && !local.can_run && <small className="warn-text">{i18n.language === 'nl' ? 'Alleen handmatige installatie. Controleer de officiële bundel.' : 'Manual setup only. Verify the official bundle before use.'}</small>}
      {id === 'vise' && local?.staged && report.runner_dir && <div className="recovery-actions"><span className="path">Runner · {report.runner_dir}</span><CopyPath path={report.runner_dir} /></div>}
      {local && <div className="fw-local">
        <span><Package size={14} />{t(!local.tracked ? 'frameworks.manualStage' : local.staged ? 'download.staged' : 'download.downloaded')}
          {' · '}{bundle && targetName + ' '}{local.version}</span>
        {local.can_run ? <button type="button" className="btn-link" disabled={locked} onClick={() => onPackage(local, 'run')}>
          <Play size={13} />{t('frameworks.runInstaller', { file: 'Install-VISE.cmd' })}
        </button> : installer && <small>{installer}</small>}
      </div>}
      {!!release?.error && <small className="warn-text">{networkMessage(t, release) ?? t(release.version ? 'frameworks.outdated' : 'manage.checkFailed')}
        {release.network && <button type="button" className="btn-link small" onClick={showApiUsage}>{t('usage.view')}</button>}</small>}
      <InstallationDetails name={name} project={project} path={path} />
      <details open={focused}>
        <summary><span>{t('common.showDetails')}</span><span>{t('common.hideDetails')}</span></summary>
        <div className="fw-details">
          <Distribution item={component} report={report} />
          <strong>{t('frameworks.location')}</strong>
          <span className="path">{location || (component.parent && status !== 'missing' ? t('frameworks.by', { name: targetName }) : t('frameworks.noFile'))}</span>
          {!!component.loaded_files?.length && <>
            <strong>{t('frameworks.runtime')}{standalone && ' · shvi/plugins'}</strong>
            {component.loaded_files.map(file => <span key={file} className="path">{file}</span>)}
          </>}
          {bridge && <span>{t('frameworks.bridgeHelp')}</span>}
          {bridge && component.abi && <button type="button" className="btn-link"
            onClick={() => onVisit('https://github.com/letilav0/VISE/blob/v0.9.1/docs/compat-layer.md')}>
            {t('frameworks.bridgeDocs')}<ExternalLink size={13} /></button>}
          {bundle && (bridge || standalone) && release?.version && <span>{t('frameworks.bundle', { name: targetName })} · {latest}</span>}
          {rows.map(pkg => <div className="fw-saved" key={pkg.id}>
            <strong>{targetName} · {pkg.version}</strong>
            <span className="path">{pkg.filename}</span>
            {pkg.installers.map(file => <span key={file} className="path">{file}</span>)}
            {pkg.downloaded && <button type="button" className="btn-link" onClick={() => onPackage(pkg, 'downloads')}>
              <FolderOpen size={13} />{t('download.openDownloads')}</button>}
            {pkg.downloaded && pkg.staged && <button type="button" className="btn-link" onClick={() => onPackage(pkg, 'stage')}>
              {t('frameworks.freshStage')}</button>}
            {pkg !== local && pkg.can_run && <button type="button" className="btn-link" disabled={locked} onClick={() => onPackage(pkg, 'run')}>
              <Play size={13} />{t('frameworks.runInstaller', { file: 'Install-VISE.cmd' })}</button>}
            {pkg !== local && <button type="button" className="btn-link" onClick={() => onPackage(pkg, pkg.staged ? 'staging' : 'stage')}>
              {t(pkg.staged ? 'download.openStaging' : 'frameworks.stageSaved')}</button>}
          </div>)}
          {release?.checked_at && <span>{t('frameworks.checked')} · {date(release.checked_at, i18n.language)}</span>}
          {release?.error && !release.network && <span className="warn-text">{sourceDisplay(release.error)}</span>}
          {release && !release.error && !release.downloadable && <span>{t('download.noRelease')}</span>}
          {dependencies.length > 0 && <>
            <strong>{t('frameworks.depends')}</strong>
            {dependencies.map((d, i) => <span key={i}>
              {graph.nodes.get(d.provider ?? d.id)?.item.name ?? d.id}{d.min && ' ≥ ' + d.min} · {t('frameworks.' + d.status)}
              {d.optional && ' · ' + t('frameworks.optional')}
            </span>)}
          </>}
          {evidence.length > 0 && <>
            <strong>{t('frameworks.evidence')}</strong>
            {evidence.map((line, i) => <span key={i} className="selectable">{line}</span>)}
          </>}
          {node.issues.map(i => <span key={i.id} className="warn-text">{i.title} · {i.action}</span>)}
        </div>
      </details>
      <footer>
        <button className="btn-link" type="button" onClick={onTree}
          aria-label={t('frameworks.viewDependencies') + ' · ' + name}>
          <Network size={14} />{node.children.size ? t('frameworks.dependents', { count: node.children.size }) : t('frameworks.tree')}
        </button>
        {vodka && <button className="btn-link" type="button" onClick={() => onVisit('https://github.com/skuza-oss/vodka#mods')}>
          {t('frameworks.nativeDocs')}<ExternalLink size={13} /></button>}
        {standalone && <button className="btn-link" type="button" onClick={() => onManage(path)}>
          {t('checks.manage')}<ArrowRight size={14} /></button>}
        {local && <button className="btn-secondary small" type="button" onClick={() => onPackage(local, local.staged ? 'staging' : 'stage')}>
          <FolderOpen size={14} />{t(!local.staged ? 'frameworks.stageSaved' : installer ? 'frameworks.openInstaller' : 'download.openStaging')}
        </button>}
        {release?.version && packages && !hasRelease && (available || release.import_zip) &&
          <div className="fw-download-options">
            {available && <button className="btn-secondary small" type="button" onClick={() => onDownload(release)}>
              <Download size={14} />{bundle ? t('frameworks.downloadParent', { name: targetName }) : t('download.action')}
            </button>}
            <button className="btn-secondary small import-framework-zip" type="button"
              title={release.import_zip ?? release.version} onClick={() => onDownload(release, true)}>
              <FileArchive size={14} />{t('download.importZip')}
            </button>
          </div>}
      </footer>
    </li>
  )
}

export function Frameworks({ downloads, installId, query, focusId, onClear, onAddGame, onManage }: Props) {
  const { t } = useTranslation()
  const qc = useQueryClient()
  const scan = useFrameworks()
  const installed = useInstalled()
  const releases = useFrameworkReleases()
  const packages = useQuery({
    queryKey: [...keys.packages, 'frameworks', installId], queryFn: () => api.frameworkPackages(installId!),
    enabled: !!installId, retry: false, staleTime: 0, gcTime: 0, refetchOnWindowFocus: 'always',
  })
  const [launching, setLaunching] = useState(false)
  const [finished, setFinished] = useState<InstallerResult | null>(null)
  const [showLogs, setShowLogs] = useState(false)
  const [filter, setFilter] = useState<Health>('all')
  const [panel, setPanel] = useState<Panel>('label')
  const tracking = useInstallation()
  const reviewStage = useLargeStage()
  const [anchor, setAnchor] = useState(focusId)
  const [notice, setNotice] = useState<DownloadNotice | null>(null)
  const [saved, setSaved] = useState<PackageInfo | null>(null)
  const savedLocal = saved && packages.data?.find(p => p.id === saved.id)
  const [linkError, setLinkError] = useState('')
  const section = useRef<HTMLDivElement>(null)
  const report = scan.data?.install_id === installId ? scan.data : null
  const graph = useMemo(() => report && frameworkGraph({
    ...report,
    issues: report.issues.map(i => {
      const prefix = 'frameworks.findings.' + i.id.split(':')[0]
      return { ...i, title: t(prefix + '.title', { defaultValue: i.title }), action: t(prefix + '.action', { defaultValue: i.action }) }
    }),
  }), [report, t])
  const target = anchor && !query.trim() && graph?.nodes.has(anchor) ? anchor : undefined
  useEffect(() => {
    if (!target) return
    const card = section.current?.querySelector<HTMLElement>('[data-focused="true"]')
    const destination = card ?? section.current
    destination?.focus({ preventScroll: true })
    destination?.scrollIntoView({ block: card ? 'nearest' : 'start' })
  }, [target, panel])

  const visit = (url: string) => {
    setLinkError('')
    void api.openLink(url).catch(e => setLinkError(sourceDisplay(toUiError(e).detail)))
  }
  async function download(release: FrameworkRelease | FrameworkPackage, local = false) {
    const restage = 'framework' in release
    if (!installId || (!restage && (!release.version || (!local && (!release.downloadable || release.error))))) return
    const label = (restage ? release.filename : graph?.nodes.get(release.id)?.item.name ?? release.id) + ' · ' + release.version
    setNotice({ busy: true, label, title: t(local ? 'download.importing' : restage ? 'download.staging' : 'download.inProgress') })
    try {
      const transfer = restage ? await api.stageFrameworkPackage(installId, release.id)
        : local ? await api.localFramework(installId, release.id, release.version!)
        : await api.downloadFramework(release.id, release.version!)
      setNotice(null)
      if (transfer) setSaved(await reviewStage(transfer))
    } catch (e) {
      const error = toUiError(e)
      const replacement = restage && error.kind === 'download_corrupt' && releases.data?.find(
        r => r.id === release.framework && r.version === release.version && r.downloadable && !r.error)
      const source = restage ? replacement || undefined : release
      setNotice({ busy: false, label, title: t(local ? 'download.importFailed' : restage ? 'download.retryFailed' : 'download.failed'),
        filename: source?.import_zip ?? undefined, local: source ? () => void download(source, true) : undefined,
        detail: error.detail, error, redownload: replacement ? () => void download(replacement) : undefined })
    } finally {
      for (const queryKey of [keys.packages, keys.manage, keys.frameworks]) void qc.invalidateQueries({ queryKey })
    }
  }
  async function packageAction(pkg: FrameworkPackage, action: PackageAction) {
    if (!installId) return
    setSaved(null)
    if (action === 'stage') return download(pkg)
    try {
      if (action !== 'run') return await api.openFrameworkPackage(installId, pkg.id, action)
      setLaunching(true)
      const result = await api.runViseInstaller(installId, pkg.id)
      if (!result) return
      await Promise.all([keys.installed, keys.frameworks, keys.manage, keys.packages, keys.lists]
        .map(queryKey => qc.invalidateQueries({ queryKey })))
      setFinished(result)
    } catch (e) {
      setNotice({ busy: false, title: t(action === 'run' ? 'frameworks.launchFailed' : 'download.openFailed'),
        label: pkg.filename, detail: toUiError(e).detail })
      void packages.refetch()
    } finally {
      if (action === 'run') await tracking.refresh()
      setLaunching(false)
    }
  }

  const heading = <h1>{t('frameworks.title')}</h1>
  if (!installId) return (
    <div className="page">
      {heading}
      <div className="empty">
        <EmptyIcon /><p>{t('frameworks.noGame')}</p>
        <button type="button" className="btn-primary" onClick={onAddGame}>{t('settings.addGame')}</button>
      </div>
    </div>
  )
  if (scan.isError) return <div className="page">{heading}<ErrorBox error={toUiError(scan.error)} action={() => void scan.refetch()} /></div>
  if (!report || !graph) return <Loading label={t('frameworks.scanning')} />

  const detected = report.components.find(c => c.id === 'vise' && c.status !== 'missing')?.version
  const term = query.trim().toLowerCase()
  const select = (next: Panel, id?: string) => {
    if (id) onClear()
    setFilter('all')
    setAnchor(id)
    setPanel(next)
  }
  const reset = () => {
    onClear()
    select(panel)
  }
  const { visible, matched } = searchGraph(graph, term, filter)
  // A search should find a mod's framework. Health filters apply to the card itself.
  const cards = report.components.filter(c => (filter === 'all' ? visible : matched).has(c.id))
  const issues = (panel === 'issues' && target ? graph.nodes.get(target)!.issues : graph.issues)
    .filter(i => !term || issueMatches(i, term) || matched.has(i.component ?? '') || matched.has(i.path ?? ''))
  const totals = { label: cards.length, tree: visible.size, issues: issues.length + (report.inventory?.conflicts.filter(c => !c.reviewed).length ?? 0), diagnostics: undefined }
  const count = totals[panel]
  const filtering = !!term || filter !== 'all'
  const onCard = (id: string) => select('label', id)

  return (
    <div className="page fw-page">
      <header className="page-head">
        <div><span className="eyebrow">{report.runner}</span>{heading}</div>
        <div className="row">
          <button type="button" className="btn-link small" onClick={() => setShowLogs(true)}>
            <FileText size={15} />{t('frameworks.viewLogs')}
          </button>
          <button type="button" className="btn-secondary small" disabled={releases.isFetching} onClick={() => { void releases.refetch(); void packages.refetch() }}>
            <RefreshCw size={14} className={releases.isFetching ? 'spin' : ''} />
            {t(releases.isFetching ? 'frameworks.checking' : 'frameworks.check')}
          </button>
          <button type="button" className={panel === 'diagnostics' ? 'btn-secondary small' : 'btn-primary small'}
            disabled={scan.isFetching} onClick={() => { void tracking.rescan(); void packages.refetch(); void qc.invalidateQueries({ queryKey: keys.frameworks }) }}>
            <ScanLine size={16} />{t(scan.isFetching ? 'frameworks.scanning' : 'frameworks.rescan')}
          </button>
        </div>
      </header>
      <LaunchReport report={report.launch}/>
      <Repairs />
      <ScanWarnings />
      <Conflicts items={report.inventory?.conflicts ?? []} reviewed />
      <Environment report={report} issues={graph.issues} onIssues={() => { onClear(); select('issues') }} />
      {releases.isError && <ErrorBox compact error={toUiError(releases.error)} action={() => void releases.refetch()} />}
      {packages.isError && <ErrorBox compact error={toUiError(packages.error)} action={() => void packages.refetch()} />}
      {linkError && <p className="warn-text" role="alert">{linkError}</p>}
      <div className="fw-panel" ref={section} tabIndex={-1}>
        <div className="fw-tabs">
          <div role="group" aria-label={t('frameworks.title')}>
            {(Object.keys(panels) as Panel[]).map(key => {
              const Icon = panels[key]
              return <button type="button" key={key} aria-pressed={panel === key} onClick={() => select(key)}>
                <Icon size={16} />{t('frameworks.' + key)}{totals[key] != null && <span>{totals[key]}</span>}
              </button>
            })}
          </div>
          {(panel === 'label' || panel === 'tree') && <select className="select" value={filter} onChange={e => { setFilter(e.target.value as Health); setAnchor(undefined) }}
            aria-label={t('frameworks.filter')}>
            {filters.map(f => <option key={f} value={f}>{t('frameworks.' + f)}</option>)}
          </select>}
        </div>
        {panel === 'diagnostics' ? (
          <Diagnostics snapshot={report} query={query} onClear={onClear} onCard={onCard} onManage={onManage}
            onLogs={() => setShowLogs(true)} />
        ) : !count ? (
          <section className="empty"><EmptyIcon />
            <h2>{t('frameworks.' + (filtering ? 'empty' : panel === 'label' ? 'noComponents' : panel === 'tree' ? 'noDependencies' : 'noIssues'))}</h2>
            {filtering && <button type="button" className="btn-secondary" onClick={reset}>{t('frameworks.reset')}</button>}
          </section>
        ) : panel === 'label' ? (
          <ul className="fw-grid">
            {cards.map(c => {
              const owner = updateTarget(c, report.components)
              return (
                <FrameworkCard report={report}
                  review={c.project && c.id===owner && c.status!=='missing' && !report.distributions?.some(d=>d.component===c.id && d.path===c.path)
                    ? downloads.forMod(downloads.projectMod(c.project)).review : undefined} key={c.id} node={graph.nodes.get(c.id)!} component={c} target={owner}
                  release={report.distributions?.some(d => d.component === c.id && d.path === c.path) ? undefined : releases.data?.find(r => r.id === owner)} focused={c.id === target} graph={graph}
                  runnerVersion={report.runner_version} modsDir={installed.data?.mods_dir} onManage={onManage}
                  packages={packages.data} onPackage={(pkg, action) => void packageAction(pkg, action)}
                  onTree={() => select('tree', c.id)} onIssues={() => select('issues', c.id)}
                  onDownload={(r, local) => void download(r, local)} onVisit={visit} />
              )
            })}
          </ul>
        ) : panel === 'tree' ? (
          <DependencyTree key={JSON.stringify([target, filter, term])} graph={graph} visible={visible} start={target} filtering={filtering}
            onCard={onCard} onManage={onManage} onReset={reset} />
        ) : (
          <>
            {target && <button type="button" className="btn-link small" onClick={reset}>{t('frameworks.showAll')}</button>}
            <Findings issues={issues} graph={graph} onManage={onManage} onCard={onCard} />
          </>
        )}
      </div>
      {showLogs && <FrameworkLogs installId={installId} launch={report.launch} components={report.components} onClose={() => setShowLogs(false)} />}
      <DownloadFeedback notice={notice} onClose={() => setNotice(null)} />
      {launching && <Dialog open required title={t('frameworks.waiting')} actions={null}>
        <p>{t('frameworks.waitHelp')}</p>
      </Dialog>}
      {finished && <Dialog open title={t('frameworks.finished')} onClose={() => setFinished(null)}
        actions={<button type="button" className="btn-primary" onClick={() => setFinished(null)}>{t('common.close')}</button>}>
        <p className={finished.exit_code === 0 ? '' : 'warn-text'}>{t('frameworks.exitCode', { code: finished.exit_code ?? t('frameworks.unknown') })}</p>
        <p>{detected ? t('frameworks.observed', { version: detected }) : t('frameworks.rescanFailed')}</p>
        {!finished.moved?.length ? <p>{t(finished.moved ? 'frameworks.noMoves' : 'frameworks.noComparison')}</p> : <>
          <strong>{t('frameworks.moves')}</strong>
          <ul>{finished.moved.map(file => <li key={file} className="path">{file}</li>)}</ul>
          <p>{t('frameworks.reviewMoved')}</p>
        </>}
      </Dialog>}
      {saved && <Dialog open title={t('download.' + saved.status)} onClose={() => setSaved(null)}
        actions={<>
          <button type="button" className="btn-secondary" onClick={() => setSaved(null)}>{t('common.close')}</button>
          {savedLocal && <button type="button" className="btn-primary"
            onClick={() => void packageAction(savedLocal, savedLocal.staged ? 'staging' : 'downloads')}>
            <FolderOpen size={16} />{t(!savedLocal.staged ? 'download.openDownloads' : installerName(savedLocal) ? 'frameworks.openInstaller' : 'download.openStaging')}
          </button>}
        </>}>
        <p>{saved.filename}</p>
        {savedLocal?.can_run && <button type="button" className="btn-link" onClick={() => void packageAction(savedLocal, 'run')}>
          <Play size={14} />{t('frameworks.runInstaller', { file: 'Install-VISE.cmd' })}</button>}
        <p>{t(saved.status === 'staged' ? 'download.help' : saved.stage_error ? 'download.stageFailed' : 'library.saved')}</p>
        {saved.stage_error && <p className="warn-text">{sourceDisplay(saved.stage_error)}</p>}
      </Dialog>}
    </div>
  )
}
