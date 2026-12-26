import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import {
  ArrowDownToLine,
  CheckCircle2,
  CircleHelp,
  MinusCircle,
  ChevronDown,
  History,
  TriangleAlert,
} from 'lucide-react'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { api, toUiError, tr, type ModVersion } from '../api'
import { compareReleases, displayRelease,releaseLabel } from '../releases'
import { notesBetween, type Note } from '../details'
import { releaseAction } from '../library'
import type { DownloadState } from '../hooks/downloads'
import { ErrorBox } from './ErrorBox'

import { useWords, cleanNotes } from '../hooks/projectText'

export function JumpLinks({ reveal }: { reveal: (section: string) => void }) {
  const w = useWords()
  const nav = useRef<HTMLElement>(null)
  const [active, setActive] = useState('overview')
  useLayoutEffect(() => {
    const d = nav.current?.closest('dialog')
    if (!d) return
    function update() {
      if (!d?.open || !d.clientHeight) return
      const top = nav.current!.getBoundingClientRect().bottom + 24
      let id = 'overview'
      for (const el of d!.querySelectorAll<HTMLElement>('[data-jump]')) {
        if (el.getBoundingClientRect().top <= top) id = el.dataset.jump!
      }
      if (d.scrollTop > 0 && d.scrollHeight - d.scrollTop <= d.clientHeight + 2) {
        // Section starts near the end cannot always reach the sticky bar.
        const target = document.activeElement?.closest<HTMLElement>('[data-jump]')
        id = target && target.getBoundingClientRect().top >= top - 24 ? target.dataset.jump! : 'source'
      }
      setActive(id)
    }
    update()
    d.addEventListener('scroll', update)
    return () => d.removeEventListener('scroll', update)
  }, [])
  return (
    <nav ref={nav} aria-label={w('Project sections', 'Projectonderdelen')} className="pd-nav">
      {Object.entries({
        overview: w('Overview', 'Overzicht'),
        guide: w('Guide', 'Gids'),
        installation: w('Installation', 'Installatie'),
        source: w('Source', 'Bron'),
      }).map(([id, label]) => (
        <button
          key={id}
          type="button"
          aria-current={id === active ? 'location' : undefined}
          onClick={() => {
            setActive(id)
            reveal(id)
          }}
        >
          {label}
        </button>
      ))}
    </nav>
  )
}

export function Bounded({ children, height }: { children: ReactNode; height: number }) {
  const ref = useRef<HTMLDivElement>(null)
  const w = useWords()
  const [more, setMore] = useState(false)
  const [open, setOpen] = useState(false)
  useLayoutEffect(() => {
    const el = ref.current!
    const observer = new ResizeObserver(() => setMore(el.scrollHeight > height + 1))
    observer.observe(el)
    return () => observer.disconnect()
  }, [height])
  return (
    <div className="pd-limit">
      <div style={{ maxHeight: open ? 'none' : height, overflow: 'hidden' }}>
        <div ref={ref}>{children}</div>
      </div>
      {more && (
        <button type="button" className="btn-link small" aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? w('Show less', 'Minder tonen') : w('Show more', 'Meer tonen')}
          <ChevronDown size={13} />
        </button>
      )}
    </div>
  )
}

export function Badges({ download, latest }: { download: DownloadState; latest?: string }) {
  const { t } = useTranslation()
  const w = useWords()
  const lang=useTranslation().i18n.language
  const InstalledIcon = download.installed === undefined ? MinusCircle : download.installed ? CheckCircle2 : CircleHelp
  const newer = download.review?.replacement || releaseAction(download.installed, latest) === 'update'
  return (
    <div className="pd-badges">
      <span data-tone={download.installed ? 'good' : 'quiet'}>
        <InstalledIcon size={13} />
        {t('discover.installed')} ·{' '}
        {download.review?.mixed ? t('release.mixed') : download.installed === undefined
          ? '—'
          : download.installed
            ? releaseLabel(download.installed,download.review?.latest,lang)
            : t('manage.unknown')}
      </span>
      <span data-tone={download.stale ? 'quiet' : newer ? 'amber' : 'blue'}>
        <ArrowDownToLine size={13} />
        {t(download.stale ? 'release.lastKnown' : 'release.latest')} · {latest ? releaseLabel(latest,download.review?.latest,lang) : '—'}
      </span>
      {download.version && download.version !== latest && (
        <span data-tone="amber">
          <TriangleAlert size={13} />
          {w('Selected', 'Gekozen')} · {displayRelease(download.version)}
        </span>
      )}
    </div>
  )
}

export function WhatsNew({
  choices,
  download,
  project,
}: {
  choices: ModVersion[]
  download: DownloadState
  project: string | null
}) {
  const { t, i18n } = useTranslation()
  const w = useWords()
  const client = useQueryClient()
  const [older, setOlder] = useState<Note[]>([])
  const [page, setPage] = useState(2)
  const [stale, setStale] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>()
  const { installed, version } = download
  const update = download.review?.replacement || releaseAction(installed, version) === 'update'
  const installer = /^app-v/i.test(version ?? '')
  const snapshot = useQuery({
    queryKey: ['release-notes', project, installer, version],
    enabled: update && !!project,
    queryFn: () => api.releaseNotesPage(project!, 1, installer),
    retry: false,
    gcTime: 0,
  })
  if (!version) return null
  const primary = choices.map((v) => ({ version: v.version, body: v.changelog ? tr(v.changelog, i18n.language) : '' }))
  const all = [...primary, ...(snapshot.data?.entries ?? []), ...older]
  const known = !!installed && all.some((n) => n.version === installed || compareReleases(n.version, installed) === 0)
  const notes = notesBetween(all, installed, version)
  const uncertain = all.filter(
    (n, i) =>
      n.version !== version &&
      n.version !== installed &&
      !!n.body &&
      (compareReleases(n.version, version) === null ||
        (!!installed && compareReleases(n.version, installed) === null)) &&
      all.findIndex((other) => other.version === n.version) === i,
  )
  const incomplete = update && !known
  if (!update && !notes.some((n) => n.body)) return null
  async function load() {
    setBusy(true)
    setError(undefined)
    try {
      const result = await api.releaseNotesPage(project!, page, installer)
      setOlder((prev) => [...prev, ...result.entries])
      setPage(result.more && page < 1000 ? page + 1 : 0)
      if (result.stale) setStale(true)
    } catch (e) {
      setError(e)
    } finally {
      setBusy(false)
      void client.invalidateQueries({ queryKey: ['api-usage'] })
    }
  }
  const body = (n: Note) => (
    <div className="pd-release">
      <p className="pre">{cleanNotes(n.body) || w('No release notes supplied.', 'Geen versienotities beschikbaar.')}</p>
      {(n.clipped || Array.from(n.body).length >= 4000) && (
        <small>
          {w('Excerpt · see the full release at the source.', 'Fragment · bekijk de volledige versie bij de bron.')}
        </small>
      )}
    </div>
  )
  return (
    <details className="pd-notes panel" open={update}>
      <summary>
        <History size={15} /> {t('mod.changelog')} · {displayRelease(version)}
      </summary>
      {notes[0] && <Bounded height={120}>{body(notes[0])}</Bounded>}
      {notes.slice(1).map((n) => (
        <details key={n.version}>
          <summary>{n.version}</summary>
          <Bounded height={120}>{body(n)}</Bounded>
        </details>
      ))}
      {update && !!uncertain.length && (
        <details>
          <summary>{w('Uncertain release order', 'Onzekere versievolgorde')}</summary>
          {uncertain.map((n) => (
            <details key={n.version}>
              <summary>{n.version}</summary>
              <Bounded height={120}>{body(n)}</Bounded>
            </details>
          ))}
        </details>
      )}
      {(incomplete || stale || snapshot.data?.stale) && (
        <small>{w('Release history may be incomplete.', 'Versiegeschiedenis is mogelijk onvolledig.')}</small>
      )}
      {incomplete && project && !!page && (
        <button type="button" className="btn-link small pd-older" disabled={busy} onClick={() => void load()}>
          {w('Load older release notes', 'Oudere versienotities laden')}
        </button>
      )}
      {!!error && <ErrorBox compact error={toUiError(error)} />}
    </details>
  )
}
