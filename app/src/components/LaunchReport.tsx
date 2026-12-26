import { useTranslation } from 'react-i18next'
import type { LaunchEvent, LaunchReport as Report, Run } from '../portable'
import './Portable.css'

const captions: Record<string, [string, string]> = {
  started: ['Started', 'Gestart'],
  mapped: ['Mapped · startup unconfirmed', 'Geladen · start onbevestigd'],
  port: [
    'Port unavailable · check other copies and port use',
    'Poort bezet · controleer andere kopieën en poortgebruik',
  ],
  capability: [
    'Nearby objects unavailable · check the bundled runtime',
    'Objecten in de buurt niet beschikbaar · controleer de meegeleverde runtime',
  ],
  module: ['Missing module · check dependencies', 'Module ontbreekt · controleer afhankelijkheden'],
  failure: ['Initialization failed · check dependencies', 'Initialisatie mislukt · controleer afhankelijkheden'],
  crash: ['Plugin crash reported', 'Plug-incrash gemeld'],
  crash_repeated: ['Repeated crashes · check stability', 'Herhaalde crashes · controleer stabiliteit'],
  input_missing: ['GameInput unavailable', 'GameInput niet beschikbaar'],
  input_ready: ['GameInput ready', 'GameInput gereed'],
}
export function LaunchReport({ report, paths }: { report?: Report; paths?: string[] }) {
  const nl = useTranslation().i18n.language === 'nl'
  if (!report?.state) return null
  const related = new Set(paths)
  for (const run of [report.last, report.previous]) {
    const pairs = run?.doubled ?? []
    for (let n = 0; n < pairs.length; n += 2) {
      if (related.has(pairs[n]) || related.has(pairs[n + 1])) {
        related.add(pairs[n])
        related.add(pairs[n + 1])
      }
    }
  }
  const match = (p: string) => !paths || related.has(p)
  const show = (events: LaunchEvent[]) =>
    events
      .filter((e) => match(e.path))
      .map((e, i) => (
        <div className="pa-entry" data-warning={!['started', 'input_ready'].includes(e.kind)} key={i}>
          <strong>
            {e.path.split('/').pop()} · {captions[e.kind]?.[nl ? 1 : 0] ?? e.kind}
          </strong>
          <small>
            {e.loader.toUpperCase()} · {e.source} {e.time} · {e.path}
            {e.sha256 && <span title={e.sha256}> · SHA-256 {e.sha256.slice(0, 12)}…</span>}
          </small>
        </div>
      ))
  const run = (r: Run) => (
    <>
      <small>
        {new Date(r.at).toLocaleString()} {!r.complete && (nl ? '· Controle onvolledig' : '· Check incomplete')}
      </small>
      {r.doubled.some(match) && (
        <strong className="warn-text">
          {nl ? 'Tweemaal gestart' : 'Loaded twice'} · {r.doubled.filter(match).join(' + ')}
        </strong>
      )}
      {show(r.events)}
    </>
  )
  if (
    paths &&
    ![...(report.last?.events ?? []), ...report.events, ...(report.previous?.events ?? [])].some((e) =>
      match(e.path),
    )
  )
    return null
  return (
    <section className="portable-box panel launch-summary">
      <h3>{nl ? 'Laatste start' : 'Last launch'}</h3>
      {report.last ? (
        run(report.last)
      ) : (
        <strong className="muted">{nl ? 'Wachten op volgende start' : 'Awaiting next launch'}</strong>
      )}
      {!!show(report.events).length && (
        <details>
          <summary>
            {nl ? 'Losse logmeldingen · sessie onbevestigd' : 'Individual logs · session unconfirmed'}
          </summary>
          {show(report.events)}
        </details>
      )}
      {report.previous && report.previous.events.some((e) => match(e.path)) && (
        <details>
          <summary>{nl ? 'Vorige start' : 'Previous launch'}</summary>
          {run(report.previous)}
        </details>
      )}
    </section>
  )
}
