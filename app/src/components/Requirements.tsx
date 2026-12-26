import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useAuthorNotes } from '../hooks/refresh'
import { networkMessage, showApiUsage } from '../network'
import {
  Box,
  CheckCircle2,
  CircleAlert,
  CircleHelp,
  ExternalLink,
  FileSearch,
  Network,
  TriangleAlert,
} from 'lucide-react'
import { api, sourceDisplay, toUiError, type CatalogMod } from '../api'
import { dependenciesFor } from '../dependencies'
import { useFrameworks, useRepositories, useRules } from '../hooks/data'
import { repositoryRoot } from '../manage'
import './Requirements.css'

import { supplier, type PackageGuide } from '../details'
import { useWords } from '../hooks/projectText'

type Props = {
  review?: boolean
  guide?: boolean
  pack?: PackageGuide | null
  path?: string
  project?: string | null
  mod?: CatalogMod
  onFramework: (id?: string) => void
}

function useDependencies({ path, project, mod }: Partial<Props>) {
  const scan = useFrameworks()
  const rules = useRules()
  const links = useRepositories()
  return dependenciesFor(scan.isError ? undefined : scan.data, rules.data, links.data, path, project, mod)
}

function Summary({ status }: { status: ReturnType<typeof dependenciesFor>['status'] }) {
  const { t } = useTranslation()
  const Icon =
    status === 'satisfied'
      ? CheckCircle2
      : status === 'warning'
        ? TriangleAlert
        : status === 'missing' || status === 'conflict'
          ? CircleAlert
          : CircleHelp
  return (
    <span className="dep-status" data-health={status}>
      <Icon size={14} />
      {t('deps.' + status)}
    </span>
  )
}

export function RequirementBadge({ mod }: { mod: CatalogMod }) {
  const data = useDependencies({ mod })
  return <Summary status={data.status} />
}

/** Only expand a README into tentative hints when the player explicitly asks. */
function AuthorNotes({ url }: { url: string }) {
  const { t, i18n } = useTranslation()
  const saved = useAuthorNotes(url)
  const warning = networkMessage(t, saved.error)
  const [error, setError] = useState('')
  return (
    <div className="dep-author">
      {saved.data && (
        <small>
          {t('deps.hints', { date: new Date(saved.data.checked_at).toLocaleString(i18n.language) })}{' '}
          {saved.data.hints.join(', ') || t('deps.noHints')}
        </small>
      )}
      <div className="managed-links">
        <button
          className="btn-link small"
          type="button"
          onClick={() => {
            setError('')
            void saved.check()
          }}
          disabled={saved.isFetching || saved.blocked}
        >
          <FileSearch size={14} />
          {t(saved.isFetching ? 'deps.checking' : 'deps.check')}
        </button>
        <button
          className="btn-link small"
          type="button"
          title={url}
          onClick={() => void api.openLink(url).catch((e) => setError(sourceDisplay(toUiError(e).detail)))}
        >
          {t('deps.docs')}
          <ExternalLink size={12} />
        </button>
      </div>
      {(saved.isError || error) && (
        <small className="managed-warning" role="alert">
          {error || warning || t('deps.unavailable')}
          {warning && (
            <button type="button" className="btn-link small" onClick={showApiUsage}>
              {t('usage.view')}
            </button>
          )}
        </small>
      )}
    </div>
  )
}

export function Requirements(props: Props) {
  const { t } = useTranslation()
  const { dependencies, status, file, component, issues, rule, conflict, find, name } = useDependencies(props)
  const w = useWords()
  const report = useFrameworks().data
  const rules = useRules().data
  const [expanded, setExpanded] = useState(!!props.review || (!!props.mod && status !== 'satisfied'))
  const [oldStatus, setOldStatus] = useState(status)
  if (oldStatus !== status) {
    setOldStatus(status)
    if (props.mod) setExpanded(status !== 'satisfied')
  }
  const project = repositoryRoot(props.project ?? file?.project ?? rule?.project ?? '')
  return (
    <details className="dep-details" open={expanded} onToggle={(e) => setExpanded(e.currentTarget.open)}>
      <summary>
        {t('deps.heading')} <Summary status={status} />
      </summary>
      {expanded && (
        <div className="dep-body">
          {file && (
            <small>
              {t('deps.file')} · {t('frameworks.' + file.status)}
            </small>
          )}
          {dependencies.map((dep, i) => {
            const supply = supplier(dep, props.pack, report, rules)
            const provider = find(dep.provider ?? dep.id)
            const need = rule?.requires?.find((n) => n.any_of.includes(dep.id))
            return (
              <div className="dep-requirement" key={dep.id + i}>
                <button
                  type="button"
                  disabled={props.review}
                  className="btn-link small"
                  title={dep.evidence}
                  onClick={() => props.onFramework(provider?.id ?? dep.id)}
                >
                  <Box size={14} />
                  <span>
                    {need?.any_of.map(name).join(' ' + t('deps.or') + ' ') || name(dep.id)}
                    {dep.min && ' ≥ ' + dep.min}
                    {dep.optional && ' · ' + t('frameworks.optional')}
                  </span>
                </button>
                <small data-health={dep.status}>
                  {props.mod && dep.status === 'conflict' && dep.min
                    ? w('Update required', 'Update nodig')
                    : t('frameworks.' + dep.status)}
                </small>
                {props.mod && (
                  <small
                    className="pd-supply"
                    data-tone={supply.managed ? 'purple' : supply.included ? 'blue' : 'quiet'}
                  >
                    <Box size={12} />
                    {supply.managed
                      ? w('Installer managed', 'Via installatieprogramma') + ' · ' + props.mod.entry.name
                      : supply.included
                        ? w('Included', 'Inbegrepen')
                        : !props.pack || props.pack.incomplete
                          ? w('Needs verification', 'Controle nodig')
                          : w('Separate installation', 'Aparte installatie')}
                    {supply.included && ' · ' + (supply.version ?? w('Needs verification', 'Controle nodig'))}
                    {supply.provides &&
                      dep.status === 'missing' &&
                      ' · ' + w('Recheck after installation', 'Controleer na de installatie')}
                  </small>
                )}
                {provider && ['loaded', 'detected'].includes(provider.status) && (
                  <small>
                    {t('deps.provider', { name: provider.name })}
                    {provider.version && ' · ' + provider.version}
                  </small>
                )}
              </div>
            )
          })}
          {rule && <small>{t('deps.reviewed')}</small>}
          {issues.map((issue) => (
            <small className="managed-warning" key={issue.id}>
              {t('frameworks.findings.' + issue.id.split(':')[0] + '.title', { defaultValue: issue.title })}
              {' · '}
              {t('frameworks.findings.' + issue.id.split(':')[0] + '.action', { defaultValue: issue.action })}
            </small>
          ))}
          {conflict && !issues.length && (
            <small className="managed-warning">
              {t('frameworks.findings.' + conflict.code + '.action', { defaultValue: t('deps.warning') })}
            </small>
          )}
          {!!file?.evidence.length && (
            <details className="dep-evidence">
              <summary>{t('deps.evidence')}</summary>
              {file.evidence.map((line, i) => (
                <small key={i}>{line}</small>
              ))}
            </details>
          )}
          {!props.review && (
            <button
              type="button"
              className="btn-link small"
              onClick={() =>
                props.onFramework(
                  conflict?.id ??
                    issues[0]?.component ??
                    component?.id ??
                    dependencies[0]?.provider ??
                    dependencies[0]?.id,
                )
              }
            >
              <Network size={14} />
              {t('deps.view')}
            </button>
          )}
          {project && !props.review && !props.mod && !props.guide && <AuthorNotes key={project} url={project} />}
        </div>
      )}
    </details>
  )
}

export function FrameworkColumn(props: Props) {
  const { t } = useTranslation()
  const { dependencies, component, name, find } = useDependencies(props)
  const first = dependencies.find((d) => !d.optional) ?? dependencies[0]
  const id = first?.provider ?? first?.id ?? component?.id
  const label = id ? name(id) : t('frameworks.unknown')
  const text = id && find(id)?.parent === 'vise' && first?.id === 'vicehook' ? t('deps.bridge') : label
  return (
    <button
      type="button"
      className="btn-link small file-framework"
      disabled={!id}
      title={text}
      aria-label={t('deps.column') + ' · ' + text}
      onClick={() => props.onFramework(id)}
    >
      <Box size={13} />
      <span>{text}</span>
    </button>
  )
}
