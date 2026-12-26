import { ReviewPanel } from '../components/ProjectReview'
import { Portable } from '../components/Portable'
import { PortWatch } from '../components/PortWatch'
import { Repairs } from '../components/Recovery'
import { formatTime } from '../hooks/installationView'
import { useState, useEffect, useRef } from 'react'
import { useTranslation } from 'react-i18next'
import { Link2, BookOpen, ExternalLink, History, Play, Trash2 } from 'lucide-react'
import { availableVersions, compareReleases, displayRelease, isNewerRelease } from '../releases'
import { api, sourceDisplay, sourceError, tr, type Fit } from '../api'
import { buildName, modFit, useCatalog, useInstalled, useRefresh } from '../hooks/data'
import { canManageGame } from '../availability'
import { useFlow } from '../flow/context'
import { modLink } from '../links'
import {ProjectBindings} from '../components/BindingTools'
import type { Selection } from '../components/ProjectDrawer'
import { VersionEditor } from '../components/VersionEditor'
import { PackageDetails } from '../components/PackageDetails'
import { InstallationDetails, InstallationHistory } from '../components/Installation'
import { ProjectFiles } from '../components/Inventory'
import { repositoryRoot } from '../manage'
import { usePackages } from '../hooks/data'
import { Toggle } from '../components/Toggle'
import { Loading } from '../components/Visuals'
import { ModCover } from '../components/ModCover'
import { AppearanceEditor } from '../components/ModAppearance'
import { useAppearance } from '../hooks/appearance'
import { PopularityFacts } from '../components/Popularity'
import { ErrorBox } from '../components/ErrorBox'
import { Extras } from '../components/Extras'
import { usePackageEvidence } from '../hooks/packageEvidence'
import { InstallGuide } from '../components/InstallGuide'
import { ProjectInstructions, SafetyWarning } from '../components/ProjectInstructions'
import { Requirements } from '../components/Requirements'
import { Badges, JumpLinks, WhatsNew } from '../components/ProjectOverview'
import { useInstallation } from '../hooks/useInstallation'
import '../styles/projectDetails.css'
import { RepositoryButton } from '../components/RepositoryButton'
import { DownloadAction } from '../components/DownloadAction'
import type { Downloads } from '../hooks/downloads'

import { useWords, cleanNotes } from '../hooks/projectText'

/** "GitHub" for github.com, otherwise the site's own name (git.gtahub.st). */
function hostLabel(url: string): string {
  try {
    const h = new URL(url).hostname
    return h === 'github.com' ? 'GitHub' : h
  } catch {
    return 'GitHub'
  }
}

function date(iso: string | undefined, lang: string): string {
  if (!iso) return ''
  const d = new Date(iso)
  return Number.isNaN(d.getTime())
    ? iso
    : d.toLocaleDateString(lang, { year: 'numeric', month: 'short', day: 'numeric' })
}

export function ModPage({
  selection,
  onFramework,
  downloads,
}: {
  selection: Selection
  onFramework: (id?: string) => void
  downloads: Downloads
}) {
  const modKey = selection.key
  const content = useRef<HTMLDivElement>(null)
  function reveal(section: string) {
    const el = content.current?.querySelector<HTMLElement>('[data-detail="' + section + '"]')
    if (el) {
      if (el instanceof HTMLDetailsElement) el.open = true
      for (let p = el.parentElement; p && p !== content.current; p = p.parentElement)
        if (p instanceof HTMLDetailsElement) p.open = true
      if (section === 'requirements') {
        const deps = el.querySelector('details')
        if (deps) deps.open = true
      }
    }
    el?.focus({ preventScroll: true })
    el?.scrollIntoView({ block: 'start' })
  }
  const packages = usePackages().data
  const { t, i18n } = useTranslation()
  const lang = i18n.language
  const catalog = useCatalog()
  const installed = useInstalled()
  const game = canManageGame(installed) ? installed.data : null
  const flow = useFlow()
  const refresh = useRefresh()
  const mod = catalog.data?.mods.find((m) => m.key === modKey)
  const { name, image, alias, watch } = useAppearance(mod)
  const [picked, setPicked] = useState<string | null>(null)
  const [big, setBig] = useState<string | null>(null)
  const [copied, setCopied] = useState(false)
  const [opened, setOpened] = useState(selection)
  if (selection !== opened) {
    setOpened(selection)
    if (selection.section) setPicked(null)
  }
  const w = useWords()
  const tracking = useInstallation()
  const choices = mod ? availableVersions(mod.entry) : []
  const v = choices[0]
  const tracked = packages?.find((p) => p.key === modKey && p.id === tracking.state?.record?.package_id)
  const shown = choices.find((c) => c.version === (tracked?.version ?? picked)) ?? v
  const assessment = mod && downloads.forMod(mod, shown)
  const log = shown?.changelog ? tr(shown.changelog, lang) : ''
  const localProject = !mod && repositoryRoot(modKey)
  const saved =
    !mod && packages ? packages.filter((p) => p.key === modKey || (localProject && p.project === localProject)) : []
  const localUrl = localProject || saved[0]?.project
  const localPkg = saved.find((p) => p.status === 'staged')
  const evidence = usePackageEvidence(assessment?.staged ?? localPkg, log, mod, localUrl)
  const resolved = !!mod
  useEffect(() => {
    if (selection.section) {
      const id = requestAnimationFrame(() => reveal(selection.section!))
      return () => cancelAnimationFrame(id)
    }
  }, [selection, resolved])
  if (catalog.isPending) return <Loading label={t('common.loading')} />
  if (!mod) {
    const url = localUrl
    if (!url)
      return catalog.isError ? (
        <ErrorBox error={sourceError(catalog.error)} action={() => void catalog.refetch()} />
      ) : (
        <p className="panel">{t('links.notFound')}</p>
      )
    const linked = downloads.projectMod(url)
    return (
      <div className="mod-page pd" ref={content}>
        <JumpLinks reveal={reveal} />
        <h1 data-detail="overview" data-jump="overview" tabIndex={-1}>
          {saved[0]?.name ?? url.split('/').pop()}
        </h1>
        <p>{t('preview.local')}</p>
        <ReviewPanel key={linked.key} mod={linked} download={downloads.forMod(linked)} reveal={reveal} rescan={downloads.rescan}/>
        <div className="panel install-guide" data-detail="guide" data-jump="guide" tabIndex={-1}>
          {evidence.warning && <SafetyWarning warning={evidence.warning} project={url} />}
          <h2>{w('Install & Update Guide', 'Installatie- en updategids')}</h2>
          {localPkg && (
            <strong>
              {localPkg.version} · {localPkg.filename}
            </strong>
          )}
          <Portable url={url} pkg={localPkg} warning={evidence.warning} />
          <ProjectInstructions
            project={url}
            saved={evidence.saved}
            sources={evidence.sources}
            update={false}
            runner={game?.build_id ?? ''}
            filename={localPkg?.filename ?? ''}
            fallback=""
          />
          <div data-detail="requirements" tabIndex={-1}>
            <Requirements guide project={url} onFramework={onFramework} pack={evidence.pack} />
          </div>
        </div>
        <details
          className="panel drawer-history"
          data-detail="installation"
          data-jump="installation"
          tabIndex={-1}
          open
        >
          <summary>{w('Current Installation', 'Huidige installatie')}</summary>
          <ProjectBindings url={url} id={modKey}/>
          <Repairs project={url} />
          <ProjectFiles projectKey={url} />
          <InstallationDetails project={url} />
          <InstallationHistory project={url} />
        </details>
        {!!saved.length && (
          <details className="panel pd-saved">
            <summary>
              {t('preview.saved')} · {saved.length}
            </summary>
            <PackageDetails packages={saved} />
          </details>
        )}
        <details className="panel source-panel" data-detail="source" data-jump="source" tabIndex={-1}>
          <summary>{w('Repository information', 'Repositorygegevens')}</summary>
          <button className="btn-link" onClick={() => void api.openLink(url)}>
            {url}
          </button>
          <RepositoryButton primary={url} />
        </details>
        <details className="panel pd-watch">
          <summary>PortWatch</summary>
          <PortWatch project={url} />
        </details>
      </div>
    )
  }

  const e = mod.entry
  const download = { ...assessment!, requirementBlocked: evidence.blocked ?? assessment!.requirementBlocked }
  const im = game?.state.mods[mod.key]
  const buildId = installed.data?.build_id
  const build = buildName(catalog.data, buildId)
  // The engine computes a fit for the latest release. Older ones have their own build declarations.
  const latestFit = modFit(mod, buildId)
  const fit: Fit =
    shown && shown !== v && buildId && latestFit.fit !== 'impossible'
      ? { fit: shown.builds[buildId] ?? 'untested' }
      : latestFit
  const blocked =
    fit.fit === 'broken'
      ? t('mod.notForBuild', { build })
      : fit.fit === 'impossible'
        ? t('fit.impossibleHelp', { build })
        : null
  const project = repositoryRoot(e.homepage ?? '')
  const needs = e.requires.map((r) => catalog.data?.mods.find((m) => m.entry.id === r.id)?.entry.name ?? r.id)

  return (
    <div className="mod-page pd" ref={content}>
      <JumpLinks reveal={reveal} />
      <div className="mod-banner" tabIndex={-1} data-jump="overview" data-detail="overview">
        <ModCover name={name} image={image} original={e.images[0]} />
      </div>
      <header className="mod-head">
        <span className="eyebrow">
          {e.kind === 'framework'
            ? t('discover.helper')
            : e.category[0]
              ? t(`categories.${e.category[0]}`, { defaultValue: e.category[0] })
              : 'Mod'}
        </span>
        <div className="pd-title">
          <h1 title={alias ? e.name : undefined}>{name}</h1>
          <AppearanceEditor key={mod.key} mod={mod} />
        </div>
        <p className="lead">
          {watch?.summary || tr(e.summary, lang)}{' '}
          <span className="muted">· {t('discover.by', { author: watch?.author || e.author })}</span>
        </p>
        <Badges download={download} latest={v?.version} />
        <ReviewPanel key={mod.key} mod={mod} download={download} reveal={reveal} rescan={downloads.rescan}/>
        {im && installed.data?.state.pinned?.includes(mod.key) && v && isNewerRelease(v.version, im.version) && (
          <p className="fit-note">
            {t('mod.kept', { version: im.version, newest: v.version })}{' '}
            <button
              type="button"
              className="btn-ghost small"
              onClick={() =>
                flow.run(t('common.loading'), async () => {
                  await api.setPinned(mod.key, false)
                  refresh()
                })
              }
            >
              {t('mod.offerUpdates')}
            </button>
          </p>
        )}
        <div className="mod-actions">
          <DownloadAction state={download} mod={mod} fit={fit} onGuide={() => reveal('guide')} />
        </div>
      </header>

      <WhatsNew key={shown?.version} download={download} project={project} choices={choices} />
      <section className="panel pd-guide" data-jump="guide" data-detail="guide" tabIndex={-1}>
        <InstallGuide
          key={JSON.stringify([shown?.version, download.current?.id, game?.build_id])}
          mod={mod}
          download={download}
          fit={fit}
          evidence={evidence}
          onFramework={onFramework}
          picker={
            <>
              {choices.length > 0 && (
                <label className="version-pick">
                  <span className="muted small">{t('mod.version')}</span>
                  <select
                    className="select"
                    disabled={tracking.locked || choices.length === 1}
                    value={shown?.version ?? ''}
                    onChange={(ev) => setPicked(ev.target.value)}
                  >
                    {choices.map((c, i) => (
                      <option key={c.version} value={c.version}>
                        {c.version}
                        {i === 0 ? ` (${t('mod.newest')})` : ''}
                        {download.installed &&
                        (compareReleases(download.installed, c.version) === 0 || (i===0&&download.review?.current)) && !(i===0&&download.review?.replacement)
                          ? ` · ${t('discover.installed').toLowerCase()}`
                          : ''}
                      </option>
                    ))}
                  </select>
                </label>
              )}
            </>
          }
        >
          {fit.fit === 'likely' && <p className="fit-note">{t('fit.likelyHelp', { via: fit.via, build })}</p>}
          {fit.fit === 'made_for' && (
            <p className="fit-note">{t('fit.madeForHelp', { builds: fit.builds.join(', '), build })}</p>
          )}
          {blocked && <p className="warn-text">{blocked}</p>}
          {!!needs.length && (
            <p>
              {t('mod.needs')} · {needs.join(', ')}
            </p>
          )}
        </InstallGuide>
      </section>
      <details
        className="panel drawer-history"
        data-jump="installation"
        data-detail="installation"
        tabIndex={-1}
        open={download.installed !== undefined}
      >
        <summary>{w('Current Installation', 'Huidige installatie')}</summary>
        <div className="pd-stack">
          <ProjectBindings url={e.homepage??''} id={modKey}/>
          {!game && !download.portable && <small>{t('library.noGame')}</small>}
          {download.installed !== undefined && (
            <strong>
              {t('discover.installed')} ·{' '}
              {download.installed ? displayRelease(download.installed) : t('manage.unknown')}
              {evidence.recorded && ' · ' + evidence.recorded}
            </strong>
          )}
          {download.installedAt && (
            <small>
              {t(download.observed ? 'installation.finished' : 'installation.installed')} ·{' '}
              {formatTime(download.installedAt, lang, t('installation.localDate'))}
            </small>
          )}
          <Repairs project={e.homepage} />
          <ProjectFiles projectKey={modKey} />
          {game && (
            <>
              <InstallationDetails project={e.homepage} name={name} />
              <div className="row">
                {!download.portable && <VersionEditor mod={mod} download={download} />}
                <InstallationHistory project={e.homepage} name={name} />
              </div>
            </>
          )}
          {im && (
            <div className="mod-actions">
              {im.enabled &&
                (im.programs ?? []).map((p, i) => (
                  <button
                    key={p.path}
                    type="button"
                    className="btn-primary big"
                    onClick={() => flow.run(t('common.loading'), () => api.launchProgram(im.key, i))}
                  >
                    <Play size={18} />
                    {tr(p.label, lang)}
                  </button>
                ))}
              {im.installer ? (
                <span className="muted small">{t('mod.ownInstaller')}</span>
              ) : (
                <span className="row">
                  <Toggle checked={im.enabled} label={name} onChange={(on) => flow.setEnabled(im.key, im.name, on)} />
                  <strong>{im.enabled ? t('common.on') : t('common.off')}</strong>
                </span>
              )}
              <button type="button" className="btn-secondary" onClick={() => flow.restorePrevious(im.key, im.name)}>
                <History size={16} />
                {t('mymods.restorePrevious')}
              </button>
              <button type="button" className="btn-ghost danger" onClick={() => flow.remove(im.key, im.name)}>
                <Trash2 size={16} />
                {t('mod.remove')}
              </button>
            </div>
          )}
        </div>
      </details>
      {!!download.saved.length && (
        <details className="panel pd-saved">
          <summary>
            {t('preview.saved')} · {download.saved.length}
          </summary>
          <PackageDetails packages={[...download.saved]} />
        </details>
      )}
      <div className="mod-columns">
        <div>
          {tr(e.description, lang) && (
            <section className="panel">
              <p className="pre">{cleanNotes(tr(e.description, lang))}</p>
            </section>
          )}
          {tr(e.how_to_use, lang) && (
            <section className="panel">
              <h2>
                <BookOpen size={18} />
                {t('mod.howToUse')}
              </h2>
              <p>{tr(e.how_to_use, lang)}</p>
            </section>
          )}
          {im &&
            (() => {
              const iv = e.versions.find((x) => x.version === im.version)
              return iv?.extras?.length ? <Extras mod={im} specs={iv.extras} /> : null
            })()}
          {e.images.length > 0 && (
            <section className="panel">
              <div className="gallery">
                {e.images.map((src) => (
                  <button
                    key={src}
                    type="button"
                    className="gallery-item"
                    onClick={() => setBig(src)}
                    aria-label={t('mod.enlarge')}
                  >
                    <img src={src} alt="" loading="lazy" />
                  </button>
                ))}
              </div>
            </section>
          )}
          {big && (
            <div
              className="lightbox"
              role="dialog"
              aria-modal="true"
              onClick={() => setBig(null)}
              onKeyDown={(ev) => {
                if (ev.key === 'Escape') {
                  ev.preventDefault()
                  ev.stopPropagation()
                  setBig(null)
                }
              }}
              tabIndex={-1}
              ref={(el) => el?.focus()}
            >
              <img src={big} alt="" />
            </div>
          )}
        </div>
        <details className="panel source-panel" data-jump="source" data-detail="source" tabIndex={-1}>
          <summary>{w('Repository information', 'Repositorygegevens')}</summary>
          <p>
            {hostLabel(e.homepage)} · {sourceDisplay(mod.source_name)}
          </p>
          <ul className="facts">
            {shown && (
              <li>
                <span>{t('mod.factVersion')}</span>
                <span>{shown.version}</span>
              </li>
            )}
            {shown?.released && (
              <li>
                <span>{t('mod.factUpdated')}</span>
                <span>{date(shown.released, lang)}</span>
              </li>
            )}
            {e.repo_created && (
              <li>
                <span>{t('mod.factSince')}</span>
                <span>{date(e.repo_created, lang)}</span>
              </li>
            )}
            {e.license && (
              <li>
                <span>{t('mod.factLicense')}</span>
                <span>{e.license}</span>
              </li>
            )}
            <PopularityFacts entry={e} />
          </ul>
          <button
            type="button"
            className="btn-secondary"
            style={{ width: '100%' }}
            onClick={() => void api.openLink(e.homepage)}
          >
            {t('mod.viewOnGithub', { host: hostLabel(e.homepage) })}
            <ExternalLink size={15} />
          </button>
          <RepositoryButton primary={e.homepage} installer={download.current?.installer_url} />
          {mod.source_id === 'official' && (
            <button
              type="button"
              className="btn-ghost"
              style={{ width: '100%' }}
              title={t('links.copyModHelp')}
              onClick={() => {
                void navigator.clipboard.writeText(modLink(e.id))
                setCopied(true)
              }}
            >
              <Link2 size={15} />
              {copied ? t('links.copied') : t('links.copyMod')}
            </button>
          )}
        </details>
      </div>
      {project && (
        <details className="panel pd-watch">
          <summary>PortWatch</summary>
          <PortWatch key={mod.key} project={e.homepage} />
        </details>
      )}
    </div>
  )
}
