import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import {
  Activity, ArrowRight, Blocks, Braces, CheckCircle2, ChevronRight, CircleAlert, FileText,
  FolderCheck, PackageCheck, Plug, Settings2, ShieldCheck, Stethoscope, TriangleAlert,
} from 'lucide-react'
import { filterFindings, groupFindings, pathKey, type Finding } from '../diagnostics'
import { useChecks } from '../hooks/diagnostics'
import type { FrameworkReport } from '../frameworks'
import { CheckBadge, CheckedAt, CheckNotice, FindingDetail, RunProgress, SeveritySelect, type Level } from './CheckDetails'

const icons = {
  installation: PackageCheck, configuration: Settings2, compatibility: Blocks, plugins: Plug,
  scripts: Braces, integrity: FolderCheck, runtime: Activity,
}

interface Props {
  snapshot: FrameworkReport
  query: string
  onClear: () => void
  onManage: (path: string) => void
  onCard: (id: string) => void
  onLogs: () => void
}

export function Diagnostics({ snapshot, query, onClear, onManage, onCard, onLogs }: Props) {
  const { t } = useTranslation()
  const job = useChecks(snapshot.install_id)
  const { data } = job
  const doctor = data?.doctor
  const [level, setLevel] = useState<Level>('all')
  const rows = filterFindings(doctor?.findings ?? [], query, level,
    f => t('checks.group.' + f.category) + ' ' + t('checks.status.' + f.severity))
  const groups = groupFindings(rows)
  const filtering = level !== 'all' || !!query.trim()
  const reset = () => { setLevel('all'); onClear() }

  function links(f: Finding) {
    const file = f.path && snapshot.mods.find(m => pathKey(m.path) === pathKey(f.path!))
    const component = snapshot.components.find(c => c.id === f.component)
    return <div className="check-links">
      {file && <button type="button" className="btn-link small" onClick={() => onManage(file.path)}>
        {t('checks.manage')}<ArrowRight size={14} />
      </button>}
      {component && <button type="button" title={component.name} className="btn-link small" onClick={() => onCard(component.id)}>
        {t('checks.framework')}<ArrowRight size={14} />
      </button>}
      {f.category === 'runtime' && <button type="button" className="btn-link small" onClick={onLogs}>
        <FileText size={14} />{t('frameworks.viewLogs')}
      </button>}
    </div>
  }

  return <section className="diagnostics" aria-label={t('checks.doctor')}>
    <div className="check-dashboard">
      <header>
        <span className="fw-icon"><Stethoscope size={21} /></span>
        <div>
          <h2>{t('checks.doctor')}{data?.vise && <small>{data.vise}</small>}</h2>
          {doctor ? <CheckedAt time={doctor.checked_at} /> : <span>{t('checks.intro')}</span>}
        </div>
        <button className="btn-primary small" type="button" disabled={job.disabled}
          onClick={() => job.run({ kind: 'doctor' }, reset)}>
          <ShieldCheck size={16} />{t('checks.run')}
        </button>
      </header>
      <CheckNotice job={job} />
      {doctor ? <>
        {doctor.stale && <div className="check-stale"><CheckBadge value="stale" />{t('checks.stale')}</div>}
        <div className="check-totals" aria-label={t('checks.summary')} role="group">
          <div data-check="ok"><CheckCircle2 size={18} /><strong>{doctor.ok}</strong>{t('checks.passed')}</div>
          <div data-check="warning"><TriangleAlert size={18} /><strong>{doctor.warnings}</strong>{t('checks.warnings')}</div>
          <div data-check="error"><CircleAlert size={18} /><strong>{doctor.errors}</strong>{t('checks.errors')}</div>
        </div>
        <div className="check-filter">
          <small>{t('checks.raw')}</small>
          <SeveritySelect value={level} onChange={setLevel} />
        </div>
      </> : !job.message && <p className="check-before" role="status">{t(job.loading ? 'common.loading' : 'checks.before')}</p>}
    </div>
    {doctor && <div className="check-groups" key={doctor.checked_at + level + !!query.trim()}>
      {groups.length === 0 && <div className="check-empty">
        <span>{t('frameworks.empty')}</span>
        {filtering && <button className="btn-link small" type="button" onClick={reset}>{t('frameworks.reset')}</button>}
      </div>}
      {groups.map(({ category, rows }, index) => {
        const Icon = icons[category]
        const highest = rows[0].severity
        return <details className="check-group" key={category} open={filtering || index === 0}>
          <summary>
            <Icon size={17} /><span>{t('checks.group.' + category)}</span>
            <CheckBadge value={highest} /><ChevronRight size={16} />
          </summary>
          {rows.map(f => <FindingDetail key={f.id} finding={f} stale={doctor.stale}>{links(f)}</FindingDetail>)}
        </details>
      })}
    </div>}
    {job.task && <RunProgress job={job} />}
  </section>
}
