import { useDeadline } from '../hooks/deadline'
import { useNetworkState, useProjectCheck } from '../hooks/refresh'
import { networkMessage, type NetworkError } from '../network'
import { useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { AlertTriangle, Check, ChevronDown, ChevronRight, File, Files, Link2, Rss, Search, Unlink } from 'lucide-react'
import { api, sourceDisplay, toUiError, type ManagedItem, type ModLink, type ProjectHit } from '../api'
import { useCatalog, useRepositories, useSources, repositoriesFor } from '../hooks/data'
import { addedProjects, repositoryRoot } from '../manage'
import type { ProjectDetails } from '../screens/manageProjects'
import { Dialog } from './Dialog'
import './MatchDialog.css'

type Props = ({ item: ManagedItem; group?: never } | { item?: never; group: ProjectDetails }) & {
  onChecked: (url: string, version: string | null) => void
  onSave: (link: ModLink | null) => Promise<void>
  onClose: () => void
}

type Host = 'github.com' | 'git.gtahub.st'
type Review = 'save' | 'unlink' | 'discard'

function projectRoot(value: string) {
  return repositoryRoot(value) ?? ''
}

function errorText(error: unknown, fallback: string) {
  const detail = sourceDisplay(toUiError(error).detail)
  return detail ? fallback + ' ' + detail : fallback
}

function AddedSources({ selected, onPick }: { selected: string; onPick: (url: string) => void }) {
  const { t } = useTranslation()
  const sources = useSources()
  // Manage already loads the catalog. Opening this picker must never refresh it.
  const catalog = useCatalog(false)
  const [filter, setFilter] = useState('')
  const projects = addedProjects(sources.data ?? [], catalog.data?.mods ?? [], filter)
  return (
    <div className="match-search match-sources" id="match-sources">
      <div className="search-wrap">
        <Search size={16} aria-hidden />
        <input id="match-sources-filter" className="search" type="search" autoFocus value={filter}
          aria-label={t('matchDialog.filterSources')} placeholder={t('matchDialog.filterSources')}
          onChange={event => setFilter(event.target.value)}
          onKeyDown={event => {
            if (event.key === 'Enter' && !event.nativeEvent.isComposing && projects.length === 1 && sources.isSuccess) {
              event.preventDefault()
              onPick(projects[0].url)
            }
          }} />
      </div>
      {sources.isPending ? <p role="status">{t('common.loading')}</p>
        : sources.isError ? <p role="alert">{t('matchDialog.sourcesFailed')}{' '}
          <button className="btn-link small" type="button" onClick={() => void sources.refetch()}>{t('common.tryAgain')}</button>
        </p>
        : !projects.length ? <p role="status">{t(filter.trim() ? 'matchDialog.noProjects' : 'matchDialog.noSources')}</p>
        : <div className="match-options" role="group" aria-label={t('matchDialog.addedSources')}>
          {projects.map(({ url, name, owner, provider, enabled }) => {
            const picked = url.toLowerCase() === selected.toLowerCase()
            return (
              <button key={url} type="button" data-project={url} title={url}
                aria-pressed={picked} onClick={() => onPick(url)}>
                <span><span className="source-owner">{owner}/</span><strong>{name}</strong></span>
                <span className="source-host">
                  {!enabled && <span>{t('matchDialog.disabledSource')}</span>}
                  {provider}{picked ? <Check size={16} /> : <ChevronRight size={16} />}
                </span>
              </button>
            )
          })}
        </div>}
    </div>
  )
}

function ProjectSearch({ name, onPick }: { name: string; onPick: (url: string) => void }) {
  const { t } = useTranslation()
  const [host, setHost] = useState<Host>('github.com')
  const [query, setQuery] = useState(name.replace(/\.[^.]+$/, ''))
  const [hits, setHits] = useState<ProjectHit[] | null>(null)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const request = useRef(0)
  const [throttle, setThrottle] = useState<NetworkError | null>(null)
  const provider = useNetworkState().data?.usage.find(row => host === 'github.com'
    ? row.host === 'api.github.com' && row.resource === 'search' : row.host === host)
  const now = useDeadline([provider?.retry_at, throttle?.retry_at])
  const paused = throttle?.retry_at && throttle.retry_at > now ? throttle
    : provider?.retry_at && provider.retry_at > now ? { ...provider, kind: 'rate_limited' } : null
  const blocked = networkMessage(t, paused)

  const reset = () => {
    request.current++
    setThrottle(null)
    setBusy(false)
    setHits(null)
    setError('')
  }
  const search = async () => {
    if (!query.trim() || busy || !!blocked) return
    reset()
    const id = request.current
    setBusy(true)
    try {
      const found = await api.searchProjects(host, query.trim())
      if (id === request.current) setHits(found)
    } catch (e) {
      if (id !== request.current) return
      const { network } = toUiError(e)
      if (network?.kind === 'rate_limited' && network.retry_at) setThrottle(network)
      else setError(networkMessage(t, e) ?? errorText(e, t('matchDialog.searchFailed')))
    } finally {
      if (id === request.current) setBusy(false)
    }
  }

  return (
    <form className="match-search" onSubmit={(event) => { event.preventDefault(); void search() }}>
      <div className="match-controls">
        <select className="select" value={host} aria-label={t('matchDialog.searchHost')}
          onChange={(event) => { reset(); setHost(event.target.value as Host) }}>
          <option value="github.com">GitHub</option>
          <option value="git.gtahub.st">GTA Hub</option>
        </select>
        <input className="search" autoFocus maxLength={256} value={query} aria-label={t('matchDialog.searchName')}
          onChange={(event) => { reset(); setQuery(event.target.value) }} />
        <button type="submit" className="btn-secondary" disabled={!query.trim() || busy || !!blocked}>
          {busy ? t('matchDialog.searching') : t('matchDialog.search')}
        </button>
      </div>
      <p>{t('matchDialog.searchPrivacy', { host })}</p>
      {(blocked || error) && <p role="alert">{blocked || error}</p>}
      {hits?.length === 0 && <p role="status">{t('matchDialog.noProjects')}</p>}
      {!!hits?.length && (
        <div className="match-options">
          {hits.map((hit) => (
            <button key={hit.url} type="button" disabled={!projectRoot(hit.url)} onClick={() => onPick(hit.url)}>
              <span><strong>{sourceDisplay(hit.url)}</strong>{hit.description && <small>{hit.description}</small>}</span>
              <ChevronRight size={16} />
            </button>
          ))}
        </div>
      )}
    </form>
  )
}

export function MatchDialog(props: Props) {
  return <LinkEditor key={JSON.stringify(props.group ?? props.item)} {...props} />
}

function LinkEditor({ item, group, onSave, onClose, onChecked }: Props) {
  const { t } = useTranslation()
  const candidates = item?.candidates ?? []
  const suggested = candidates.length === 1 ? candidates[0] : null
  const detected = item?.evidence === 'manifest' || item?.evidence === 'vista' || item?.evidence === 'hash'
  const link = item?.project_link ?? item?.link
  const initialUrl = group?.url ?? link?.url ?? suggested?.url ?? ''
  const initialInstaller = (group ? group.installerUrl : link ? link.installer_url : suggested?.installer_url) ?? ''
  const fileVersion = detected || !item?.changed ? item?.installed_version : null
  const initialVersion = (group ? group.version : item?.project_link && !detected ? link?.version : fileVersion) ?? ''
  const initialMethod = group ? (group.method === 'mixed' ? '' : group.method ?? '') : link?.method ?? 'manual'
  const canReset = group ? group.saved : !!item?.link && !item.project_link
  const reviewTitle = t(group ? 'matchDialog.reviewProject' : 'matchDialog.reviewTitle')
  const unlinkLabel = t(group ? 'matchDialog.resetProject' : 'matchDialog.unlink')
  const [url, setUrl] = useState(initialUrl)
  const [installerDraft, setInstaller] = useState(initialInstaller)
  const [method, setMethod] = useState<ModLink['method'] | ''>(initialMethod)
  const [version, setVersion] = useState(initialVersion)
  const [panel, setPanel] = useState<'sources' | 'search' | null>(null)
  const sourceToggle = useRef<HTMLButtonElement>(null)
  const [previewing, setPreviewing] = useState(false)
  const [review, setReview] = useState<Review | null>(null)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const projectInput = useRef<HTMLInputElement>(null)
  const reasons: Record<string, string> = {
    name: t('matchDialog.reasonName'),
    manifest: t('matchDialog.reasonManifest'),
    readme: 'README',
    hash: t('matchDialog.reasonHash'),
    linked: t('matchDialog.reasonLinked'),
    file: t('matchDialog.reasonFile'),
  }
  const evidence: Record<string, string> = {
    manifest: t('matchDialog.evidenceManifest'),
    manifest_mismatch: t('matchDialog.evidenceMismatch'),
    recorded: t('matchDialog.evidenceRecorded'),
    hash: reasons.hash,
    vista: 'GTA VIsta',
  }
  const methods = {
    manual: t('matchDialog.methodManual'),
    archive: t('matchDialog.methodArchive'),
    exe: t('matchDialog.methodExe'),
    bat: t('matchDialog.methodBat'),
    cmd: t('installation.methods.cmd'),
    msi: t('installation.methods.msi'),
    ps1: t('installation.methods.ps1'),
    script: t('installation.methods.script'),
    unknown: t('installation.methods.unknown'),
  }
  const repo = projectRoot(url)
  const { check, info, failure, checking, blocked } = useProjectCheck(previewing ? repo : '', data => onChecked(data.url, data.version))
  const project = previewing ? info : null
  const warning = networkMessage(t, failure) ?? (failure ? t('matchDialog.previewFailed') : undefined)
  const links = repositoriesFor(useRepositories().data, repo)
  const installer = links ? links.installer_url ?? '' : installerDraft
  const installerRepo = projectRoot(installer)
  const valid = !!repo && !!method && (!installer.trim() || !!installerRepo)
  const dirty = url !== initialUrl || (!links && installerDraft !== initialInstaller) || method !== initialMethod || version !== initialVersion

  const resetPreview = () => {
    setPreviewing(false)
    setError('')
  }
  const choose = (next: string, nextInstaller?: string | null) => {
    resetPreview()
    setUrl(next)
    // Reselecting the same project must keep a manually entered installer and method.
    if (repo && projectRoot(next).toLowerCase() === repo.toLowerCase()) return
    setInstaller(nextInstaller ?? '')
    if (!group) setMethod('manual')
  }
  const pick = (next: string) => {
    const target = projectRoot(next).toLowerCase()
    const candidate = candidates.find(c => projectRoot(c.url).toLowerCase() === target)
    choose(next, candidate?.installer_url)
    setPanel(null)
    projectInput.current?.focus()
  }
  const preview = () => {
    if (checking || !repo) return
    setError('')
    setPreviewing(true)
    void check(repo)
  }

  const confirm = (action: Review | null) => {
    resetPreview()
    setPanel(null)
    setReview(action)
  }
  const close = () => {
    if (saving) return
    if (review) confirm(null)
    else if (dirty) confirm('discard')
    else onClose()
  }
  const commit = async () => {
    if (saving || checking || !review) return
    if (review === 'discard') return onClose()
    if (review === 'save' && (!valid || !method)) return
    setSaving(true)
    setError('')
    try {
      await onSave(review === 'unlink' ? null : {
        url: repo, installer_url: installerRepo ? installerRepo + '/releases' : null, method: method || 'manual', version: version.trim() || null,
      })
      onClose()
    } catch (e) {
      setError(errorText(e, t('matchDialog.saveFailed')))
      setSaving(false)
    }
  }

  const title = review === 'unlink' ? t(group ? 'matchDialog.resetTitle' : 'matchDialog.unlinkTitle')
    : review === 'discard' ? t('matchDialog.discardTitle')
    : review === 'save' ? reviewTitle
    : group ? t('matchDialog.projectTitle')
    : link ? t('matchDialog.editTitle') : t('matchDialog.addTitle')
  const installerSuggestion = project?.installer_url ?? candidates.find((c) => c.url === repo)?.installer_url
  const suggestedMethod = project?.installer_kind
  const urlHelp = t('matchDialog.urlHelp')
  const versionLocked = detected && !!item?.installed_version
  const installerName = group && method === group.method && projectRoot(group.url).toLowerCase() === repo.toLowerCase()
    ? group.installer : undefined

  return (
    <Dialog open title={title} onClose={close} required={saving} actions={
      <>
        {!review && canReset && (
          <button type="button" className="btn-ghost danger match-unlink" onClick={() => confirm('unlink')}>
            <Unlink size={15} />{unlinkLabel}
          </button>
        )}
        <button type="button" className="btn-ghost" disabled={saving} onClick={close}>
          {review ? t('common.back') : t('common.cancel')}
        </button>
        {review ? (
          <button key="commit" type="button" className={review === 'save' ? 'btn-primary' : 'btn-secondary danger'}
            disabled={saving} onClick={() => void commit()}>
            {saving ? t('matchDialog.saving') : review === 'save' ? t(group ? 'matchDialog.saveProject' : 'matchDialog.save')
              : review === 'unlink' ? unlinkLabel : t('matchDialog.discard')}
          </button>
        ) : (
          <button key="review" type="button" className="btn-primary" disabled={!valid || checking} onClick={() => confirm('save')}>
            <Link2 size={16} />{reviewTitle}
          </button>
        )}
      </>
    }>
      <div className="match-editor" key={review ?? 'editing'}>
        {group ? <section className="match-file match-members">
          <div className="match-heading">
            <strong><Files size={16} />{group.name}</strong>
            <span>{t('manage.files', { count: group.files.length })}</span>
          </div>
          <ul>{group.files.map(file => (
            <li key={file.path}><File size={13} /><span className="path">{file.path}</span></li>
          ))}</ul>
        </section> : <div className="match-file">
          <File size={20} />
          <div><strong>{item.name}</strong><span className="path">{item.path}</span></div>
        </div>}
        {item?.project_link && review !== 'discard' && <p className="match-warning">{t('matchDialog.fileOverride')}</p>}
        {(item?.changed || group?.changed) && (!review || review === 'save') && (
          <p className="match-warning"><AlertTriangle size={16} />
            {t(group ? 'matchDialog.projectChanged' : 'matchDialog.fileChanged')}
          </p>
        )}
        {review === 'unlink' ? (
          <p>{t(group ? 'matchDialog.resetText' : 'matchDialog.unlinkText')}<br />{group?.url ?? item?.link?.url}</p>
        ) : review === 'discard' ? (
          <p>{t('matchDialog.discardText')}</p>
        ) : review === 'save' ? (
          <dl className="match-review">
            <dt>{t('matchDialog.project')}</dt><dd>{repo}</dd>
            <dt>{t('matchDialog.installedVersion')}</dt><dd>{version.trim() || t('matchDialog.unknown')}</dd>
            <dt>{t('matchDialog.installMethod')}</dt><dd>{method && methods[method]}{installerName && ' · ' + installerName}</dd>
            {installerRepo && <><dt>{t('matchDialog.installer')}</dt><dd>{installerRepo}/releases</dd></>}
          </dl>
        ) : (
          <>
            {!panel && candidates.length > 0 && (
              <div className="match-field">
                <strong>{suggested ? t('matchDialog.suggestion') : t('matchDialog.matches')}</strong>
                <div className="match-options">
                  {candidates.map((c) => (
                    <button type="button" key={c.url} aria-pressed={url.trim() === c.url} onClick={() => pick(c.url)}>
                      <span><strong>{sourceDisplay(c.url).replace(/^https:\/\//, '')}</strong>
                        <small>{reasons[c.reason] ?? c.reason}{c.version && ' · ' + t('matchDialog.latestRelease', { version: c.version })}</small>
                      </span>
                      {url.trim() === c.url ? <Check size={16} /> : <ChevronRight size={16} />}
                    </button>
                  ))}
                </div>
              </div>
            )}
            <div className="match-field">
              <div className="match-heading">
                <label htmlFor="match-project">{t('matchDialog.projectUrl')}</label>
                <div className="row">
                  <button type="button" id="match-sources-toggle" ref={sourceToggle} className="btn-secondary small"
                    aria-expanded={panel === 'sources'} aria-controls={panel === 'sources' ? 'match-sources' : undefined}
                    onClick={() => setPanel(panel === 'sources' ? null : 'sources')}>
                    <Rss size={14} />{t('matchDialog.addedSources')}<ChevronDown size={14} />
                  </button>
                  <button type="button" id="match-search-toggle" className="btn-link small" aria-expanded={panel === 'search'}
                    onClick={() => setPanel(panel === 'search' ? null : 'search')}>
                    <Search size={14} />{t(panel === 'search' ? 'matchDialog.closeSearch' : 'matchDialog.findProject')}
                  </button>
                </div>
              </div>
              {panel === 'sources' && <div onKeyDown={event => {
                if (event.key === 'Escape') {
                  event.preventDefault()
                  setPanel(null)
                  sourceToggle.current?.focus()
                }
              }}>
                <AddedSources selected={repo} onPick={pick} />
              </div>}
              {panel === 'search' && <ProjectSearch name={group?.name ?? item?.name ?? ''} onPick={pick} />}
              <div className="match-controls">
                <input ref={projectInput} className="search" type="url" id="match-project" required value={url}
                  placeholder={t('matchDialog.placeholderProject')} spellCheck={false}
                  onChange={(event) => choose(event.target.value)} aria-invalid={!!url && !repo} />
                <button type="button" className="btn-secondary" disabled={checking || blocked || !repo} onClick={() => void preview()}>
                  {checking ? t('matchDialog.checking') : t('matchDialog.checkProject')}
                </button>
              </div>
              {!repo && <p>{urlHelp}</p>}
              {error && <p role="alert">{error}</p>}
              {previewing && warning && <p role="alert">{warning}</p>}
              {project && (
                <div className="match-preview" role="status">
                  <strong>{project.version ? t('matchDialog.latestRelease', { version: project.version }) : t('matchDialog.noRelease')}</strong>
                  <span className="path">{sourceDisplay(project.release_url)}</span>
                </div>
              )}
            </div>
            <div className="match-columns">
              <div className="match-field">
                <label htmlFor="match-version">{t('matchDialog.installedVersion')}</label>
                <input id="match-version" className="search" value={version} aria-describedby={item?.evidence ? 'match-evidence' : undefined} maxLength={100} readOnly={versionLocked} onChange={(event) => setVersion(event.target.value)}
                  placeholder={t('matchDialog.optionalVersion')} />
                {item?.evidence && <small id="match-evidence">{evidence[item.evidence] ?? item.evidence}</small>}
              </div>
              <div className="match-field">
                <label htmlFor="match-method">{t('matchDialog.installMethod')}</label>
                <select id="match-method" className="select" value={method} onChange={(event) => setMethod(event.target.value as ModLink['method'])}>
                  {!initialMethod && <option value="" disabled>{t('matchDialog.chooseMethod')}</option>}
                  {Object.entries(methods).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
                </select>
                {installerName && <small>{installerName}</small>}
                {(suggestedMethod === 'exe' || suggestedMethod === 'bat' || suggestedMethod === 'archive') && (
                  <small>{t('matchDialog.suggestedMethod', { method: methods[suggestedMethod] })}</small>
                )}
              </div>
            </div>
            <div className="match-field">
              <label htmlFor="match-installer">{t('matchDialog.installerUrl')}</label>
              <input id="match-installer" className="search" type="url" value={installer} readOnly={!!links} spellCheck={false}
                placeholder={t('matchDialog.placeholderInstaller')} aria-invalid={!!installer.trim() && !installerRepo}
                onChange={(event) => setInstaller(event.target.value)} />
              {installer.trim() && !installerRepo && <p>{urlHelp}</p>}
              {links && <p>{t('repos.managedInstaller')}</p>}
              {!links && installerSuggestion && installerSuggestion !== installer.trim() && (
                <button type="button" className="btn-link small" onClick={() => setInstaller(installerSuggestion)}>
                  {t('matchDialog.useSuggestion')} · {sourceDisplay(installerSuggestion)}
                </button>
              )}
            </div>
          </>
        )}
        {(!review || review === 'save') && <p>{t(group ? 'matchDialog.projectHelp' : 'matchDialog.saveHelp')}</p>}
        {review && error && <p role="alert">{error}</p>}
      </div>
    </Dialog>
  )
}
