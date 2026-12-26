import { useQuery } from '@tanstack/react-query'
import { TriangleAlert } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { api, type PackageInfo } from '../api'
import type { FrameworkReport } from '../frameworks'
import { useBoot } from '../hooks/data'
import type { StagedBindingParticipant } from '../stagedBindings'

function BindingEvidence({ heading, binding }: { heading: string; binding: StagedBindingParticipant }) {
  const { t } = useTranslation()
  return (
    <div className="guide-binding-evidence">
      <small>{heading}</small>
      <span>
        <kbd>{binding.chord}</kbd> {binding.provider} ·{' '}
        {t('bindings.names.' + binding.action, { defaultValue: binding.action.replace(/[_-]+/g, ' ') })}
      </span>
      {binding.project && <small>{binding.project}</small>}
      {binding.path && <small className="path">{binding.path}</small>}
    </div>
  )
}

export function StagedBindings({ pkg, report }: { pkg: PackageInfo; report?: FrameworkReport }) {
  const { t } = useTranslation()
  const active = useBoot().data?.active
  const revision = active && report?.install_id === active ? report.binding_revision : undefined
  const scan = useQuery({
    queryKey: ['staged-bindings', active, revision, pkg.id, pkg.digest],
    queryFn: () => api.scanStagedBindings(active!, revision!, pkg.id),
    enabled: !!revision,
    retry: false,
    gcTime: 0,
  })

  if (!revision) return null
  if (scan.isFetching) return <small role="status">{t('bindings.staged.checking')}</small>
  if (scan.isError) {
    return (
      <div className="row guide-binding-unavailable">
        <small role="status">{t('bindings.staged.failed')}</small>
        <button type="button" className="btn-link small" onClick={() => void scan.refetch()}>
          {t('bindings.retry')}
        </button>
      </div>
    )
  }
  if (!scan.data) return null
  const { warnings, complete } = scan.data
  if (!warnings.length) {
    return <small role="status">{t(complete ? 'bindings.staged.clear' : 'bindings.staged.partial')}</small>
  }

  return (
    <div className="guide-binding-check" aria-label={t('bindings.staged.title')}>
      <p className="pd-caution" role="status">
        <TriangleAlert size={15} aria-hidden="true" />
        <strong>{t('bindings.staged.title')}</strong> {t('bindings.staged.advisory')}
      </p>
      <details className="guide-files">
        <summary>{t('bindings.staged.details', { count: warnings.length })}</summary>
        <ul>
          {warnings.map(({ kind, staged, installed }, index) => (
            <li key={index}>
              <strong>{t(kind === 'conflict' ? 'bindings.staged.conflict' : 'bindings.possible')}</strong>
              <div className="guide-binding-pair">
                <BindingEvidence heading={t('bindings.staged.package')} binding={staged} />
                <BindingEvidence heading={t('bindings.staged.installed')} binding={installed} />
              </div>
            </li>
          ))}
        </ul>
      </details>
      {!complete && <small>{t('bindings.staged.partial')}</small>}
    </div>
  )
}
