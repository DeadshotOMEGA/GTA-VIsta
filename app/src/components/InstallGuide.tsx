import { useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { useQueryClient } from '@tanstack/react-query'
import { FileCode2, TriangleAlert } from 'lucide-react'
import { api, toUiError, type StageInspection, type PackageInfo, type CatalogMod, type Fit } from '../api'
import { useInstalled, keys } from '../hooks/data'
import { useInstallation } from '../hooks/useInstallation'
import { installerMethod } from '../hooks/installationView'
import type { DownloadState } from '../hooks/downloads'
import { supplier, type PackageMethod } from '../details'
import { destinations } from '../destinations'
import { fileTypes, stageSummary } from '../staging'
import { releaseSteps } from '../library'
import { useWords } from '../hooks/projectText'
import type { usePackageEvidence } from '../hooks/packageEvidence'
import { Portable } from './Portable'
import { TrackButton } from './Installation'
import { Requirements } from './Requirements'
import { StagedBindings } from './StagedBindings'
import { ProjectInstructions, SafetyWarning } from './ProjectInstructions'
import './InstallGuide.css'

export function StageSummary({ scan }: { scan: StageInspection }) {
  const { t } = useTranslation()
  const summary = stageSummary(scan)
  const folder = summary.kind === 'manual' && summary.folders.length === 1 ? summary.folders[0] : null
  const location = folder === 'root' ? t('guide.root') : folder === 'nested' ? t('guide.nested') : folder
  return (
    <>
      <strong>{t('guide.' + summary.kind)}</strong>
      {summary.detail && (
        <span className="guide-detail">
          {summary.detail}
          {location && ' · ' + location}
        </span>
      )}
    </>
  )
}

function FileList({ label, files }: { label: string; files: string[] }) {
  if (!files.length) return null
  return (
    <details className="guide-files" open={files.length <= 5}>
      <summary>
        {label} ({files.length})<span>{fileTypes(files).join(' · ')}</span>
      </summary>
      <ul>
        {files.map((file) => (
          <li className="path" key={file}>
            {file}
          </li>
        ))}
      </ul>
    </details>
  )
}

function Layout({ scan }: { scan: StageInspection }) {
  const { t } = useTranslation()
  const { kind } = stageSummary(scan)
  const primary = kind === 'installer' ? scan.preferred : null
  const others = scan.installers.filter((file) => file !== primary)
  return (
    <div className="guide-layout">
      {primary && (
        <div className="guide-preferred">
          <FileCode2 size={18} />
          <strong>{t('guide.likely')}</strong>
          <span className="path">{primary}</span>
        </div>
      )}
      <p>{t('guide.help.' + kind)}</p>
      <FileList label={t('guide.programs')} files={others} />
      <FileList label={t('guide.payloads')} files={scan.payloads} />
    </div>
  )
}

type Evidence = ReturnType<typeof usePackageEvidence>

function PackageMethodEditor({ pkg, method, locked }: { pkg: PackageInfo; method: string; locked: boolean }) {
  const w = useWords()
  const client = useQueryClient()
  const [open, setOpen] = useState(false)
  const [choice, setChoice] = useState(pkg.inspection?.override_method ?? 'auto')
  const [future, setFuture] = useState(false)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const labels: Record<PackageMethod, string> = {
    auto: w('Automatic detection', 'Automatisch detecteren'),
    manual: w('Manual file copy', 'Handmatig kopiëren'),
    batch: w('Batch installer', 'Batchinstallatie'),
    exe: w('EXE installer', 'EXE-installatie'),
    msi: w('MSI installer', 'MSI-installatie'),
    ps1: 'PowerShell',
    script: w('Other script', 'Ander script'),
    portable: w('Portable application', 'Draagbare toepassing'),
    portable_plugins: w('Portable application with game plugins', 'Draagbare toepassing met spelplug-ins'),
  }
  async function save() {
    setBusy(true)
    try {
      await api.setPackageMethod(pkg, choice, future)
      await client.invalidateQueries({ queryKey: keys.packages })
      setOpen(false)
    } catch (e) {
      setError(toUiError(e).detail)
    } finally {
      setBusy(false)
    }
  }
  return (
    <div className="pd-stack">
      <div className="pd-split">
        <strong>{w('Installation type', 'Installatietype')}</strong>
        <button
          type="button"
          className="btn-link small pd-change"
          disabled={locked || busy}
          onClick={() => setOpen(!open)}
        >
          {open ? w('Cancel', 'Annuleren') : w('Change', 'Wijzigen')}
        </button>
      </div>
      {open && (
        <>
          <select
            aria-label={w('Installation type', 'Installatietype')}
            className="select"
            disabled={busy}
            value={choice}
            onChange={(e) => setChoice(e.target.value as PackageMethod)}
          >
            {Object.entries(labels).map(([id, name]) => (
              <option value={id} key={id}>
                {name}
              </option>
            ))}
          </select>
          <label className="small">
            <input type="checkbox" checked={future} onChange={(e) => setFuture(e.target.checked)} />{' '}
            {w('Apply to future releases too', 'Ook voor toekomstige versies')}
          </label>
          <button
            type="button"
            className="btn-secondary small pd-save"
            disabled={locked || busy}
            onClick={() => void save()}
          >
            {w('Save choice', 'Keuze opslaan')}
          </button>
          {error && <p role="alert">{error}</p>}
        </>
      )}
      {!open && (
        <small>
          {labels[method as PackageMethod] ?? w('Review package', 'Pakket controleren')}
          {(pkg.inspection?.installers.length ?? 0) > 1 &&
            !pkg.inspection?.override_method &&
            ' · ' + w('Choose a program when tracking', 'Kies een programma bij het volgen')}
          {pkg.inspection?.project_default && ' · ' + w('Project preference', 'Projectvoorkeur')}
        </small>
      )}
    </div>
  )
}

function TrackingControls() {
  const w = useWords()
  const { state, finish, busy, show, error } = useInstallation()
  if (!state?.record) return null
  return (
    <div className="pd-watch-install">
      <strong>
        {w('Tracking', 'Volgen')} · {state.record.name}
      </strong>
      <span>
        {state.events} {w('file events', 'bestandsgebeurtenissen')}
      </span>
      <div className="row">
        <button
          type="button"
          disabled={busy}
          className="btn-primary small pd-finish"
          onClick={() => (state.phase === 'watching' ? finish() : show({ kind: 'review' }))}
        >
          {state.phase === 'watching'
            ? w('Finish & Review', 'Afronden en controleren')
            : w('Resume review', 'Controle hervatten')}
        </button>
        <button
          type="button"
          disabled={busy}
          className="btn-ghost small"
          onClick={() => show({ kind: 'discard', resume: false })}
        >
          {w('Cancel', 'Annuleren')}
        </button>
      </div>
      {error && <p role="alert">{error}</p>}
    </div>
  )
}

export function InstallGuide({
  mod,
  download,
  fit,
  evidence,
  onFramework,
  picker,
  children,
}: {
  mod: CatalogMod
  download: DownloadState
  fit: Fit
  evidence: Evidence
  onFramework: (id?: string) => void
  picker: ReactNode
  children: ReactNode
}) {
  const { t } = useTranslation()
  const w = useWords()
  const { state } = useInstallation()
  const game = useInstalled().data
  const { pack, project, report, rules, saved, sources, warning, deps, local } = evidence
  const pkg = download.staged
  const original = pkg?.inspection
  const method = download.overrideMethod
  const scan = original && method === 'manual' ? { ...original, preferred: null, installers: [] } : original
  const summary = scan && stageSummary(scan)
  const tips = scan ? destinations(scan, project, report?.inventory, rules, game?.build_id) : []
  const { final, reason } = releaseSteps(download, fit.fit, false)
  const track = {
    install: w('Track Install', 'Installatie volgen'),
    reinstall: w('Track Reinstall', 'Herinstallatie volgen'),
    update: w('Track Update', 'Update volgen'),
    downgrade: w('Track Downgrade', 'Downgrade volgen'),
    inspect: t('installation.track'),
  }
  const live =
    !!state?.record &&
    ((!!pkg && state.record.package_id === pkg.id) ||
      (!!project && state.record.project?.toLowerCase() === project.toLowerCase()))
  const ready = !!pkg && !reason && !local.isLoading && !saved.isFetching
  const suppliers = deps.dependencies.map((d) => ({ dep: d, ...supplier(d, pack, report, rules) }))
  const activeApp = !!download.appOwner || download.appUnavailable
  const suggestion = scan?.preferred
    ? installerMethod(scan.preferred)
    : summary?.kind === 'manual'
      ? 'manual'
      : 'choose'
  const display =
    method ??
    (download.portable
      ? (download.method ?? 'portable')
      : suggestion === 'bat' || suggestion === 'cmd'
        ? 'batch'
        : suggestion)
  return (
    <div className="install-guide">
      {warning && <SafetyWarning warning={warning} project={project} />}
      <h2>{w('Install & Update Guide', 'Installatie- en updategids')}</h2>
      {live && <TrackingControls />}
      {pkg && game && !live && <StagedBindings pkg={pkg} report={report} />}
      <div className="pd-track">
        {!live &&
          !download.portable &&
          (pkg && download.hasGame ? (
            <TrackButton
              label={track[final]}
              disabled={!ready}
              warning={warning}
              method={method}
              name={mod.entry.name}
              project={project}
              pkg={pkg}
            />
          ) : (
            <button
              type="button"
              className="btn-secondary small"
              disabled
              title={reason ? t('library.' + reason) : undefined}
            >
              {track[final]}
            </button>
          ))}
        {picker}
      </div>
      {final === 'downgrade' && (
        <p className="pd-caution">
          <TriangleAlert size={15} />
          {w(
            'Downgrade · This release is older than your installation. Back up your settings.',
            'Downgrade · Deze versie is ouder. Maak een reservekopie van je instellingen.',
          )}
        </p>
      )}
      {reason && !live && !download.portable && <small>{t('library.' + reason)}</small>}
      {pkg && !activeApp && <PackageMethodEditor pkg={pkg} locked={download.locked} method={display} />}
      <Portable
        url={mod.entry.homepage}
        pkg={pkg}
        warning={warning}
        waiting={saved.isFetching || local.isLoading}
        tracking={live}
      />
      {original && scan && (
        <>
          {!download.portable && !method && (
            <div className="guide-summary">
              <StageSummary scan={scan} />
              {summary?.kind === 'manual' && summary.folders.length > 1 && (
                <span>
                  {summary.folders.map((f) => (f === 'root' || f === 'nested' ? t('guide.' + f) : f)).join(' · ')}
                </span>
              )}
            </div>
          )}
          <details className="pd-contents">
            <summary>{w('Package contents', 'Pakketinhoud')}</summary>
            {pack && pack.folders.length > 0 && <small>{pack.folders.join(' · ')}</small>}
            <Layout scan={original} />
          </details>
        </>
      )}
      {pkg && !scan && <p>{t('guide.help.unknown')}</p>}
      {(local.isError || pack?.incomplete) && (
        <small className="warn-text">
          {w('Some package evidence could not be verified.', 'Sommige pakketgegevens konden niet worden bevestigd.')}
        </small>
      )}
      {tips.map((tip) => {
        const name = tip.file.split('/').at(-1)?.toLowerCase()
        const hash = pack?.components.find((c) => c.file === tip.file)?.digest
        const seen = report?.inventory?.files.find(
          (f) =>
            f.eligible &&
            (f.name.toLowerCase() === name || (!!hash && hash === f.sha256)) &&
            (f.role === 'plugin' || f.role === 'script') &&
            (tip.path
              ? (tip.path + '\\' + name).toLowerCase() !== f.location.toLowerCase()
              : f.name.toLowerCase() !== name),
        )
        if (!tip.inactive && !tip.mismatch && !seen) return null
        return (
          <div className="pd-caution" key={tip.file}>
            <TriangleAlert size={15} />
            <b>{tip.file}</b>
            {tip.inactive && <span>{t('preview.reason.inactive')}</span>}
            {tip.mismatch && <span>{t('preview.reason.mismatch')}</span>}
            {seen && (
              <span>
                {w('Possible duplicate in another loader', 'Mogelijk duplicaat in andere lader')} · {seen.location}
              </span>
            )}
          </div>
        )
      })}
      {suppliers
        .filter((s) => s.downgrade)
        .map((s) => (
          <div className="pd-caution" key={s.dep.id}>
            <TriangleAlert size={15} />
            <b>{w('Possible shared component downgrade', 'Mogelijke downgrade van gedeeld onderdeel')}</b>
            <span>
              {deps.name(s.dep.id)} · {s.component?.version} → {s.version}
            </span>
            {s.users.length > 0 && (
              <small>
                {w('Used by', 'Gebruikt door')} · {s.users.join(', ')}
              </small>
            )}
          </div>
        ))}
      <ProjectInstructions
        {...{ project, saved, sources, installed: download.installed }}
        update={final === 'update'}
        runner={game?.build_id ?? report?.runner ?? ''}
        filename={pkg?.filename ?? download.current?.filename ?? ''}
        fallback={
          method === 'manual'
            ? w('Review the package contents before copying files.', 'Controleer de pakketinhoud voor het kopiëren.')
            : summary
              ? t('guide.help.' + summary.kind)
              : ''
        }
      />
      <div data-detail="requirements" tabIndex={-1}>
        {children}
        <Requirements mod={mod} project={project} onFramework={onFramework} pack={pack} />
      </div>
    </div>
  )
}
