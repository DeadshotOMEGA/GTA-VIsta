import { useProjectCheck } from '../hooks/refresh'
import { networkMessage } from '../network'
import { useId, useState } from 'react'
import { createPortal } from 'react-dom'
import { useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { ExternalLink, GitFork, RefreshCw, X } from 'lucide-react'
import { api, sourceDisplay, toUiError, type RepositoryLinks } from '../api'
import { keys, repositoriesFor, useRepositories } from '../hooks/data'
import { repositoryRoot } from '../manage'
import { Dialog } from './Dialog'
import './RepositoryButton.css'

interface Props {
  primary: string
  installer?: string | null
  compact?: boolean
}

function errorText(error: unknown, message: string) {
  const detail = sourceDisplay(toUiError(error).detail)
  return detail ? message + ' ' + detail : message
}

export function RepositoryButton({ primary, installer, compact }: Props) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const project = repositoryRoot(sourceDisplay(primary))
  if (!project) return null
  return (
    <>
      <button type="button" className={compact ? 'repo-button btn-link small' : 'repo-button btn-secondary'}
        title={project} aria-haspopup="dialog" onClick={() => setOpen(true)}>
        <GitFork size={15} />{t('repos.title')}
      </button>
      {open && createPortal(
        <RepositoryEditor key={project} primary={project} installer={installer} onClose={() => setOpen(false)} />,
        document.body,
      )}
    </>
  )
}

function RepositoryEditor({ primary, installer, onClose }: Props & { onClose: () => void }) {
  const { t } = useTranslation()
  const client = useQueryClient()
  const repositories = useRepositories()
  const saved = repositoriesFor(repositories.data, primary)
  const [fallbackDraft, setFallback] = useState<string>()
  const [installerDraft, setInstaller] = useState<string>()
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const project = repositoryRoot(saved?.primary_url ?? primary) ?? primary
  const fallback = fallbackDraft ?? sourceDisplay(saved?.fallback_url ?? '')
  // A saved null deliberately disables even an installer advertised by the mod.
  const setup = installerDraft ?? sourceDisplay((saved ? saved.installer_url : installer) ?? '')
  const mirror = repositoryRoot(fallback) ?? ''
  const setupProject = repositoryRoot(setup) ?? ''
  const fallbackError = fallback.trim() && !mirror ? t('repos.invalid')
    : mirror.toLowerCase() === project.toLowerCase() ? t('repos.duplicate')
    : mirror && mirror.toLowerCase() === setupProject.toLowerCase() ? t('repos.installerConflict') : ''
  const installerError = setup.trim() && !setupProject ? t('repos.invalid') : ''
  const ready = repositories.isSuccess && !saving && !fallbackError && !installerError

  async function save() {
    if (!ready) return
    const links: RepositoryLinks = {
      primary_url: project,
      fallback_url: mirror || null,
      installer_url: setupProject ? setupProject + '/releases' : null,
    }
    setSaving(true)
    setError('')
    try {
      const updated = await api.setRepositories(links)
      await client.cancelQueries({ queryKey: keys.repositories })
      client.setQueryData(keys.repositories, updated)
      void client.invalidateQueries({ queryKey: keys.manage })
      void client.invalidateQueries({ queryKey: keys.frameworks })
      void client.invalidateQueries({ queryKey: keys.packages })
      onClose()
    } catch (e) {
      setError(errorText(e, t('matchDialog.saveFailed')))
      setSaving(false)
    }
  }

  return (
    <Dialog open title={t('repos.title')} required={saving} onClose={onClose}
      actions={(
        <>
          <button type="button" className="btn-secondary" disabled={saving} onClick={onClose}>{t('common.cancel')}</button>
          <button type="button" className="btn-primary" disabled={!ready} onClick={() => void save()}>
            {saving ? t('matchDialog.saving') : t('common.save')}
          </button>
        </>
      )}>
      <div className="repo-editor">
        {repositories.isPending ? <p role="status">{t('common.loading')}</p> : repositories.isError ? (
          <>
            <p role="alert">{errorText(repositories.error, t('repos.loadFailed'))}</p>
            <button type="button" className="btn-secondary small" disabled={repositories.isFetching}
              onClick={() => void repositories.refetch()}>{t('common.tryAgain')}</button>
          </>
        ) : (
          <>
            <RepoField label={t('repos.primary')} value={project} root={project} disabled={saving} />
            <RepoField label={t('repos.fallback')} value={fallback} root={mirror} disabled={saving}
              placeholder={t('matchDialog.placeholderProject')} help={t('repos.fallbackHelp')} error={fallbackError}
              onChange={next => { setError(''); setFallback(next) }} />
            <RepoField label={t('repos.installer')} value={setup} root={setupProject} disabled={saving}
              placeholder={t('matchDialog.placeholderInstaller')} help={t('repos.installerHelp')} error={installerError}
              onChange={next => { setError(''); setInstaller(next) }} />
            <p className="repo-help">{t('repos.clearHelp')}</p>
          </>
        )}
      </div>
      {error && <p role="alert" className="repo-save-error">{error}</p>}
    </Dialog>
  )
}

interface FieldProps {
  label: string
  value: string
  root: string
  disabled: boolean
  placeholder?: string
  error?: string
  help?: string
  onChange?: (next: string) => void
}

function RepoField({ label, value, root, disabled, placeholder, error, help, onChange }: FieldProps) {
  const { t } = useTranslation()
  const id = useId()
  return (
    <section className="repo-field" aria-labelledby={id}>
      {onChange ? <label id={id} htmlFor={id + '-url'}>{label}</label> : <strong id={id}>{label}</strong>}
      {onChange ? (
        <div className="repo-input">
          <input type="url" id={id + '-url'} className="search" value={value} disabled={disabled}
            placeholder={placeholder} spellCheck={false} autoComplete="off" aria-invalid={!!error}
            aria-describedby={id + '-help'} onChange={event => onChange(event.target.value)} />
          {value && (
            <button type="button" className="btn-icon" disabled={disabled}
              title={t('repos.clear')} aria-label={t('repos.clear') + ' · ' + label} onClick={() => onChange('')}>
              <X size={15} />
            </button>
          )}
        </div>
      ) : <span className="repo-primary">{value}</span>}
      <div id={id + '-help'} className="repo-help">
        {error && <p role="alert">{error}</p>}
        {help && <p>{help}</p>}
      </div>
      {/* A changed address must never inherit an in-flight check or result. */}
      <RepoActions key={root} root={root} disabled={disabled || !root || !!error} labelId={id} />
    </section>
  )
}

function RepoActions({ root, disabled, labelId }: { root: string; disabled: boolean; labelId: string }) {
  const { t } = useTranslation()
  const { check, info, failure, checking, blocked } = useProjectCheck(root)
  const version = info?.version
  const [error, setError] = useState('')
  const warning = networkMessage(t, failure) ?? (failure ? t('matchDialog.previewFailed') : undefined)

  async function openReleases() {
    setError('')
    try {
      await api.openLink(root + '/releases')
    } catch (e) {
      setError(errorText(e, t('repos.openFailed')))
    }
  }

  return (
    <>
      <div className="repo-actions">
        <button type="button" className="btn-secondary small" aria-describedby={labelId} disabled={disabled || checking || blocked}
          onClick={() => { setError(''); void check() }}>
          <RefreshCw size={13} className={checking ? 'spin' : undefined} />
          {checking ? t('matchDialog.checking') : t('repos.check')}
        </button>
        <button type="button" className="btn-link small" aria-describedby={labelId} disabled={disabled || checking}
          onClick={() => void openReleases()}>
          {t('manage.releases')} <ExternalLink size={14} />
        </button>
      </div>
      {version !== undefined && (
        <span className={version ? 'badge works' : 'badge untested'} role="status">
          {version ? t('matchDialog.latestRelease', { version }) : t('matchDialog.noRelease')}
        </span>
      )}
      {(error || warning) && <p role="alert">{error || warning}</p>}
    </>
  )
}
