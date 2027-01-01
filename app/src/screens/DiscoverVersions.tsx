import { useTranslation } from 'react-i18next'
import {
  ArrowRight, ArrowUpCircle, CheckCircle2, CircleAlert, Clock3, Download, FolderCheck,
  Info, LayoutGrid, Link2, LoaderCircle, Monitor, PackageCheck, Pin,
} from 'lucide-react'
import type { PackageInfo } from '../api'
import { statusFilters, type CardStatus, type StatusFilter } from '../discoverStatus'
import type { DownloadState } from '../hooks/downloads'
import { releaseLabel, isUpdate, type ReleaseState } from '../releases'
import './DiscoverVersions.css'

const icons = {
  update: ArrowUpCircle, updateStaged: FolderCheck, updateDownloaded: Download,
  current: CheckCircle2, ahead: Info, pinned: Pin, compare: Info, installed: PackageCheck,
  cached: Clock3, incompatible: CircleAlert, checkBuild: CircleAlert,
  downloaded: Download, staged: FolderCheck, source: Link2, checking: LoaderCircle, unavailable: CircleAlert,
  portable: Monitor, all: LayoutGrid, updates: ArrowUpCircle, review: CircleAlert, mixed: CircleAlert, replacement: ArrowUpCircle,
}

export function StatusFilters({ counts, filter, setFilter }: {
  counts: Record<StatusFilter, number>
  filter: StatusFilter
  setFilter: (filter: StatusFilter) => void
}) {
  const { t } = useTranslation()
  return (
    <div className="status-filters" role="group" aria-label={t('discover.filterStatus')}>
      {statusFilters.map(key => {
        const Icon = icons[key]
        const label = key === 'all' ? t('categories.all') : key === 'portable' ? t('release.portableApplications') : t('release.' + (key === 'updates' ? 'update' : key))
        return (
          <button type="button" key={key} aria-pressed={key === filter} data-filter={key} data-tone={key}
            title={t('discover.filters.' + key)} onClick={() => setFilter(key)}>
            <Icon size={15} aria-hidden />
            {label}
            <span className="filter-count">{counts[key]}</span>
          </button>
        )
      })}
    </div>
  )
}

export function ReleaseBadge({ state }: { state: CardStatus }) {
  const { t } = useTranslation()
  const Icon = icons[state]
  return (
    <span className="release-status" data-tone={state} data-status={state}>
      <Icon size={15} className={state === 'checking' ? 'spin' : undefined} aria-hidden />{t('release.' + state)}
    </span>
  )
}

export interface ReleaseView {
  state: ReleaseState
  status: CardStatus
  local: PackageInfo[]
  download: DownloadState
  stale: boolean
}

export function VersionPair({ release }: { release: ReleaseView }) {
  const { t,i18n } = useTranslation()
  const { status, state, local, stale, download: { installed, version } } = release
  const update = isUpdate(state)
  const hasInstall = installed !== undefined
  const localOnly = !!release.download.importProjectZip
  const first = hasInstall ? undefined : local[0]
  const value = hasInstall ? installed : first?.version
  return (
    <div className="release-info" data-tone={status}>
      <dl className="version-pair" data-update={update}>
        {(hasInstall || first) && <div>
          <dt>{first ? t('release.' + first.status) : t(release.download.portableApplication ? 'release.appVersion' : 'discover.installed')}</dt>
          <dd title={value || undefined}>{state==='mixed'? t('release.mixed') : value === 'Local ZIP' ? t('download.localZip') : value ? releaseLabel(value,release.download.review?.latest,i18n.language) : t('manage.unknown')}</dd>
        </div>}
        {localOnly && !hasInstall && !first && <div><dt>{t('download.noPublishedDownload')}</dt></div>}
        {!localOnly && <div className="latest-version">
          {update && <ArrowRight size={16} aria-hidden />}
          <dt>{t(stale ? 'release.lastKnown' : 'release.latest')}</dt>
          <dd title={version}>{version ? releaseLabel(version,release.download.review?.latest,i18n.language) : t('manage.unknown')}</dd>
        </div>}
      </dl>
    </div>
  )
}
