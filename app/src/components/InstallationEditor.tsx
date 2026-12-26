import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { CircleAlert, FolderOpen, Link2, ScanLine } from 'lucide-react'
import type { InstallDraft, InstallRecord } from '../installation'
import type { PackageInfo } from '../api'
import { SafetyWarning } from './ProjectInstructions'
import { useAuthorNotes } from '../hooks/refresh'
import { Requirements } from './Requirements'
import { useBoot, useCatalog, useSources } from '../hooks/data'
import { initialDraft, installerMethod, methods, normalizeDraft, type TrackTarget } from '../hooks/installationView'
import { addedProjects, repositoryRoot } from '../manage'
import { Dialog } from './Dialog'
import { Confidence, FileGroups, RecordInfo } from './InstallationFiles'

function ready(value: InstallDraft) {
  return value.name.trim() && (!value.project?.trim() || !!repositoryRoot(value.project))
}

function DraftFields({
  value,
  update,
  pkg,
  reviewing = false,
  correcting = false,
}: {
  value: InstallDraft
  update: (next: InstallDraft) => void
  pkg?: PackageInfo | null
  reviewing?: boolean
  correcting?: boolean
}) {
  const { t } = useTranslation()
  const catalog = useCatalog(false)
  const sources = useSources()
  const choices = addedProjects(sources.data ?? [], catalog.data?.mods ?? [])
  const project = repositoryRoot(value.project ?? '')
  const invalid = !!value.project?.trim() && !project
  const installers = pkg?.inspection?.installers ?? []
  const program = value.method !== 'manual' && value.method !== 'archive'
  return (
    <div className="install-fields">
      <label>
        {t('installation.project')}
        <input
          id="install-name"
          className="search"
          maxLength={200}
          value={value.name}
          required
          onChange={(e) => update({ ...value, name: e.target.value })}
        />
      </label>
      <label>
        {t(reviewing ? 'installation.version' : 'installation.expected')}
        <input
          id="install-version"
          className="search"
          maxLength={100}
          value={value.version ?? ''}
          placeholder={t('manage.unknown')}
          onChange={(e) => update({ ...value, version: e.target.value })}
        />
      </label>
      <div className="install-url">
        <div>
          <label htmlFor="install-project">{t('installation.repository')}</label>
          {!pkg && !correcting && !!choices.length && (
            <select
              className="select"
              aria-label={t('installation.choose')}
              value=""
              id="install-sources"
              onChange={(e) => {
                const selected = choices.find((c) => c.url === e.target.value)
                if (selected) update({ ...value, project: selected.url, name: value.name || selected.name })
              }}
            >
              <option value="">{t('installation.choose')}</option>
              {choices.map((c) => (
                <option key={c.url} value={c.url}>
                  {c.owner}/{c.name} · {c.provider}
                </option>
              ))}
            </select>
          )}
        </div>
        <input
          id="install-project"
          type="url"
          className="search"
          maxLength={2048}
          spellCheck={false}
          readOnly={correcting}
          aria-invalid={invalid}
          placeholder="https://github.com/…"
          value={value.project ?? ''}
          onChange={(e) => update({ ...value, project: e.target.value })}
        />
        {invalid && <span role="alert">{t('installation.invalid')}</span>}
      </div>
      <label>
        {t('installation.method')}
        <select
          id="install-method"
          className="select"
          value={value.method}
          onChange={(e) => {
            const method = e.target.value
            const matches = installers.filter((file) => installerMethod(file) === method)
            const installer = matches.length === 1 ? matches[0] : null
            update({ ...value, method, installer: installer ?? null })
          }}
        >
          {methods.map((method) => (
            <option key={method} value={method}>
              {t('installation.methods.' + method)}
            </option>
          ))}
        </select>
      </label>
      {(program || value.installer) && (
        <label>
          {t('installation.installer')}
          {installers.length && (value.installer === null || installers.includes(value.installer)) ? (
            <select
              id="install-installer"
              className="select"
              value={value.installer ?? ''}
              onChange={(e) => {
                const installer = e.target.value || null
                update({ ...value, installer, method: installer ? installerMethod(installer) : 'unknown' })
              }}
            >
              <option value="">{t('manage.unknown')}</option>
              {installers.map((file) => (
                <option key={file} value={file}>
                  {file}
                </option>
              ))}
            </select>
          ) : (
            <input
              id="install-installer"
              className="search"
              maxLength={4096}
              value={value.installer ?? ''}
              placeholder={t('installation.installerHint')}
              onChange={(e) => update({ ...value, installer: e.target.value })}
            />
          )}
        </label>
      )}
    </div>
  )
}

interface EditorProps {
  close: () => void
  busy: boolean
  error: string
}

export type PreparingStep = 'validating' | 'snapshot' | 'watching'

const preparingLabel = {
  validating: 'installation.validating',
  snapshot: 'installation.preparing',
  watching: 'installation.startingWatch',
} as const

export function StartTracking({
  target,
  begin,
  close,
  busy,
  step,
  error,
}: EditorProps & {
  step: PreparingStep
  target: TrackTarget
  begin: (draft: InstallDraft) => void
}) {
  const { t } = useTranslation()
  const [value, update] = useState(() => initialDraft(target))
  const url = repositoryRoot(value.project ?? '')
  const notes = useAuthorNotes(url ?? '')
  const [approved, approve] = useState('')
  const warning = [target.warning, notes.data?.guide?.warning]
    .filter((s, i) => s && (!i || !target.warning?.includes(s)))
    .join('\n')
  const fingerprint = JSON.stringify([warning, value.project, value.version, value.package_id, value.installer])
  const ambiguous =
    (target.pkg?.inspection?.installers.length ?? 0) > 1 &&
    !value.installer &&
    !['manual', 'archive'].includes(value.method)
  const allowed = !ambiguous && !notes.isFetching && (!warning || approved === fingerprint)
  const nl = useTranslation().i18n.language === 'nl'
  const boot = useBoot().data
  const label = boot?.installs.find((i) => i.id === boot.active)?.label
  if (busy) {
    return <Dialog open required title={t('installation.preparingTitle')} actions={null}>
      <div className="install-preparing" role="status">
        <div className="spinner" aria-hidden="true" />
        <div>
          <strong>{t(preparingLabel[step])}</strong>
          <p>{t('installation.preparingWait')}</p>
        </div>
      </div>
    </Dialog>
  }
  return (
    <Dialog
      open
      title={t('installation.track')}
      onClose={close}
      actions={
        <>
          <button type="button" className="btn-ghost" onClick={close}>
            {t('common.cancel')}
          </button>
          <button
            type="submit"
            form="install-start"
            disabled={!ready(value) || !allowed}
            className="btn-primary install-begin"
          >
            <ScanLine size={16} />
            {t('installation.start')}
          </button>
        </>
      }
    >
      <form
        className="installation-editor"
        id="install-start"
        onSubmit={(e) => {
          e.preventDefault()
          if (ready(value) && allowed) begin(normalizeDraft(value))
        }}
      >
        <p>{t('installation.intro')}</p>
        <div className="install-heading">
          <FolderOpen size={17} />
          <strong>{label}</strong>
          {target.pkg && <span>{target.pkg.filename}</span>}
        </div>
        {warning && (
          <>
            <SafetyWarning warning={warning} project={url} />
            <label>
              <input
                className="pd-ack"
                type="checkbox"
                checked={approved === fingerprint}
                onChange={(e) => approve(e.target.checked ? fingerprint : '')}
              />
              {nl ? 'Ik heb de waarschuwing voor deze versie gelezen.' : 'I have read the warning for this release.'}
            </label>
          </>
        )}
        {ambiguous && (
          <p role="alert">
            {nl
              ? 'Kies het installatieprogramma of handmatig kopiëren.'
              : 'Choose the installer or select manual copying.'}
          </p>
        )}
        <DraftFields value={value} update={update} pkg={target.pkg} />
        <p className="install-note">
          <CircleAlert size={15} />
          {t('installation.caution')}
        </p>
        {error && <p role="alert">{error}</p>}
      </form>
    </Dialog>
  )
}

export function ReviewInstallation({
  state,
  record,
  expected,
  open,
  close,
  busy,
  error,
  save,
  discard,
}: EditorProps & {
  state: import('../installation').TrackingState
  record: InstallRecord
  expected: string | null
  open: boolean
  save: (draft: InstallDraft, paths: string[], link: boolean, reviewed?: string) => void
  discard: () => void
}) {
  const { t } = useTranslation()
  const [draft, setDraft] = useState<InstallDraft>(record)
  const [paths, setPaths] = useState(() => new Set(record.files.filter((f) => f.selected).map((f) => f.path)))
  const linkable = record.files.filter((f) => paths.has(f.path) && f.linkable && !f.shared)
  const [ack, setAck] = useState('')
  const nl = useTranslation().i18n.language === 'nl'
  const changes: Record<string, string> = nl
    ? {
        added: 'Toegevoegd',
        enabled: 'Opnieuw actief',
        overwrite: 'Vervangen',
        existing: 'Bestaand conflict',
        both: 'Beide gewijzigd',
        incomplete: 'Onvolledige scan',
      }
    : {
        added: 'Added',
        enabled: 'Re-enabled',
        overwrite: 'Replaced',
        existing: 'Pre-existing',
        both: 'Both changed',
        incomplete: 'Incomplete scan',
      }
  const unchanged=record.source==='Verified reinstall'&&!record.recorded_at
  const canSave = (!unchanged||paths.size===record.files.length)&&(!state.review_token || ack === state.review_token) && ready(draft) && paths.size > 0 && !busy
  const canLink = !unchanged && canSave && !!repositoryRoot(draft.project ?? '') && !!linkable.length
  const submitted = normalizeDraft(draft)
  const edited =
    (Object.keys(submitted) as Array<keyof InstallDraft>).some((key) => submitted[key] !== record[key]) ||
    record.files.some((file) => paths.has(file.path) && !file.selected) ||
    record.verification_files?.some((path) => !paths.has(path))
  const commit = (link: boolean) => save(submitted, [...paths], link, ack || undefined)
  return (
    <Dialog
      open={open}
      title={t('installation.review')}
      required={busy}
      onClose={close}
      actions={
        <>
          <button type="button" className="btn-link danger install-discard" disabled={busy} onClick={discard}>
            {t('installation.discard')}
          </button>
          <button type="button" className="btn-ghost install-later" disabled={busy} onClick={close}>
            {t('installation.later')}
          </button>
          <button
            type="button"
            className="btn-secondary install-save"
            onClick={() => commit(false)}
            disabled={!canSave}
          >
            {unchanged?(nl?'Herinstallatie vastleggen':'Record verified reinstall'):t(busy ? 'installation.saving' : 'installation.save')}
          </button>
          <button type="button" className="btn-primary install-link" onClick={() => commit(true)} disabled={!canLink}>
            <Link2 size={15} />
            {t('installation.link')}
          </button>
        </>
      }
    >
      <div className="installation-editor install-review" inert={busy}>
        <div className="install-heading">
          <strong>{record.name}</strong>
          <Confidence record={edited ? { ...record, confidence: 'manual' } : record} />
        </div>
        {!!state.conflicts?.length && (
          <section className="review-duplicates recovery-box">
            <strong>{nl ? 'Mogelijk dubbel geladen' : 'Possible duplicate loading'}</strong>
            {state.conflicts.map((c) => (
              <div key={c.id}>
                <b>{changes[c.change]}</b>
                <span className="path">
                  {['added', 'enabled', 'overwrite'].includes(c.change) && (nl ? 'Bestaand · ' : 'Original · ')}
                  {c.first_loader} · {c.original}
                </span>
                <span className="path">
                  {c.second_loader} · {c.extra}
                </span>
              </div>
            ))}
            {state.review_token && (
              <label>
                <input
                  type="checkbox"
                  checked={ack === state.review_token}
                  onChange={(e) => setAck(e.target.checked ? state.review_token! : '')}
                />
                {nl
                  ? 'Ik heb de kopieën gecontroleerd. Opslaan wijzigt geen bestanden of conflictkeuzes.'
                  : 'I reviewed the copies. Saving leaves files and conflict choices unchanged.'}
              </label>
            )}
          </section>
        )}
        {record.project && <Requirements project={record.project} review onFramework={() => {}} />}
        <RecordInfo record={record} brief />
        {expected && (
          <p className="install-expected">
            {t('installation.expected')} · {expected}
            {record.confidence === 'verified' && record.version ? (
              <strong>
                {' '}
                · {t('installation.confidence.verified')} · {record.version}
              </strong>
            ) : (
              <span> · {t('installation.confirmVersion')}</span>
            )}
          </p>
        )}
        {record.recorded_at && <p className="install-note">{t('installation.correction')}</p>}
        {unchanged?<p className="install-note">{nl?'Door jou gemelde herinstallatie · Bestanden geverifieerd · Geen wijzigingen gevonden':'Reinstall reported by you · Files verified · No changes detected'}</p>:<DraftFields value={draft} update={setDraft} reviewing correcting={!!record.recorded_at} />}
        {!!record.files.length && <p>{t('installation.reviewHelp')}</p>}
        <FileGroups
          record={record}
          selection={{
            paths,
            change(files, checked) {
              setPaths((old) => {
                const next = new Set(old)
                for (const item of files) {
                  if (checked) next.add(item.path)
                  else next.delete(item.path)
                }
                return next
              })
            },
          }}
        />
        <div className="install-footnote">
          <span>{t('installation.linkHelp')}</span>
          <strong role="status">{t('installation.linkable', { count: linkable.length })}</strong>
        </div>
        {error && <p role="alert">{error}</p>}
      </div>
    </Dialog>
  )
}
