import { useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import { useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { FolderOpen, Play, Plus, RefreshCw } from 'lucide-react'
import { toUiError, type PackageInfo } from '../api'
import { keys, useBoot, useGameScan, useRepositories, repositoriesFor } from '../hooks/data'
import { appKey, useApps } from '../hooks/portable'
import { repositoryRoot } from '../manage'
import { application, loot, suggestion, pluginChecks, type AppRecord, type Review, type Method } from '../portable'
import { TrackButton } from './Installation'
import { LaunchReport } from './LaunchReport'
import { ErrorBox } from './ErrorBox'
import './Portable.css'

function useWords() {
  const nl = useTranslation().i18n.language === 'nl'
  return (en: string, dutch: string) => (nl ? dutch : en)
}
function useRefreshApps() {
  const client = useQueryClient()
  return () =>
    Promise.all(
      [appKey, keys.frameworks, keys.installed, keys.manage, keys.packages, ['installation-report']].map(
        (queryKey) => client.invalidateQueries({ queryKey }),
      ),
    )
}
export function Shortcuts({ app }: { app: AppRecord }) {
  const w = useWords()
  const [error, setError] = useState<unknown>()
  const [busy, setBusy] = useState(false)
  const refresh = useRefreshApps()
  async function run(which: string) {
    setBusy(true)
    setError(undefined)
    try {
      if (which === 'launch') await invoke('portable_launch', { id: app.id, revision: app.revision })
      else if (which !== 'refresh') await invoke('portable_folder', { id: app.id, which })
    } catch (e) {
      setError(e)
    } finally {
      await refresh()
      setBusy(false)
    }
  }
  const status = {
    running: w('Running', 'Actief'),
    stopped: w('Stopped', 'Gestopt'),
    missing: w('Missing', 'Ontbreekt'),
    incomplete: w('Check incomplete', 'Controle onvolledig'),
  }[app.status]
  return (
    <>
      <div className="pa-entry" data-warning={app.changed || ['incomplete', 'missing'].includes(app.status)}>
        <strong>
          {app.project ? `${w('Application', 'Toepassing')} · ${app.version ?? '?'} · ` : ''}{status}
        </strong>
        {app.changed && (
          <small>
            {w(
              'Executable changed. Review before launching.',
              'Programma gewijzigd. Controleer het voor de start.',
            )}
          </small>
        )}
      </div>
      <div className="pa-controls">
        <button
          className="btn-primary small"
          disabled={busy || app.status !== 'stopped' || app.changed || !!app.pending}
          onClick={() => void run('launch')}
        >
          <Play size={14} />
          {w('Launch', 'Starten')}
        </button>
        <button className="btn-secondary small" disabled={busy} onClick={() => void run('active')}>
          <FolderOpen size={14} />
          {w('Open folder', 'Map openen')}
        </button>
        <button
          className="btn-icon"
          aria-label={w('Rescan', 'Opnieuw scannen')}
          title={w('Rescan', 'Opnieuw scannen')}
          disabled={busy}
          onClick={() => void run('refresh')}
        >
          <RefreshCw size={15} />
        </button>
      </div>
      {!!error && <ErrorBox compact error={toUiError(error)} />}
    </>
  )
}
export function ModPrograms({ apps }: { apps: AppRecord[] }) {
  const w = useWords()
  const refresh = useRefreshApps()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>()
  async function change(action: 'add' | 'remove' | 'confirm', app?: AppRecord) {
    setBusy(true)
    setError(undefined)
    try {
      if (action === 'add') {
        const path = await open({ multiple: false, filters: [{ name: 'Windows executable', extensions: ['exe'] }] })
        if (!path) return
        await invoke('portable_shortcut', { request: { action, path } })
      } else if (app) {
        await invoke('portable_shortcut', { request: { action, id: app.id, revision: app.revision, token: app.token } })
      }
      await refresh()
    } catch (e) {
      setError(e)
    } finally {
      setBusy(false)
    }
  }
  return (
    <section className="portable-box panel mod-programs" aria-labelledby="mod-programs-title">
      <div className="pa-controls">
        <h2 id="mod-programs-title">{w('Mod Programs', 'Modprogramma’s')}</h2>
        <button type="button" className="btn-secondary small" disabled={busy} onClick={() => void change('add')}>
          <Plus size={15} />{w('Add executable', 'Programma toevoegen')}
        </button>
      </div>
      {apps.filter(app => app.active).map(app => (
        <div key={app.id} className="mod-program">
          <h3>{app.active!.exe.split(/[\\/]/).at(-1)}</h3>
          <small>{app.active!.root}</small>
          <Shortcuts app={app} />
          {!app.project && <div className="pa-controls">
            {app.changed && <button type="button" className="btn-secondary small" disabled={busy}
              onClick={() => void change('confirm', app)}>
              {w('Trust updated executable', 'Bijgewerkt programma vertrouwen')}
            </button>}
            <button type="button" className="btn-link small" disabled={busy} onClick={() => void change('remove', app)}>
              {w('Remove shortcut', 'Snelkoppeling verwijderen')}
            </button>
          </div>}
        </div>
      ))}
      {!!error && <ErrorBox compact error={toUiError(error)} />}
    </section>
  )
}
export function Portable({ url, pkg, warning,waiting,tracking }: { tracking?:boolean;warning?:string;waiting?:boolean;url?: string | null; pkg?: PackageInfo }) {
  const boot = useBoot().data
  const list = useApps()
  const repos = useRepositories().data
  if (!boot?.preview_23 || !url || !repositoryRoot(url)) return null
  if (list.isError) return <ErrorBox compact error={toUiError(list.error)} />
  if (!list.data) return null
  const project = repositoriesFor(repos, url)?.primary_url ?? url
  const app = application(list.data, project)
  return (
    <Editor
      key={[project, boot.active, app?.revision, pkg?.id].join('/')}
      project={project}
      game={boot.active}
      app={app}
      warning={warning} waiting={waiting} tracking={tracking} pkg={pkg}
    />
  )
}
function Editor({
  project,
  app,
  pkg,
  warning,
  waiting,
  tracking,
  game,
}: {
  project: string
  app?: AppRecord
  warning?:string
  waiting?:boolean
  tracking?:boolean
  pkg?: PackageInfo
  game?: string | null
}) {
  const w = useWords()
  const refresh = useRefreshApps()
  const scan = useGameScan()
  const report = scan.data?.install_id === game ? scan.data : undefined
  const [review, setReview] = useState<Review>()
  const [request, setRequest] = useState<Record<string, unknown>>({})
  const [exe, setExe] = useState('')
  const [working, setWorking] = useState('')
  const [data, setData] = useState<string[]>([])
  const [manual, setManual] = useState(app?.evidence === 'manual' ? (app.active?.manual ?? '') : '')
  const [error, setError] = useState<unknown>()
  const [busy, setBusy] = useState(false)
  const [confirm, setConfirm] = useState('')
  const [ack, setAck] = useState(false)
  const guessed = suggestion(project, pkg)
  const owner = app?.owner ?? (loot(project) ? 'application' : 'manual')
  const correction=app?.method && app.method !== 'auto' ? app.method : pkg?.inspection?.override_method
  const method:Method = !app?.active && correction ? correction==='script'||correction==='msi'?'manual':correction : app?.method ?? 'auto'
  const selected = method === 'auto' ? guessed : method
  const portable = selected === 'portable' || selected === 'portable_plugins'
  const active = app?.active
  const pending = app?.pending
  const attached = !!(game && app && game in app.games)
  const checks = pluginChecks(app, report?.inventory, game)
  const proposed =
    app && review?.plugins ? pluginChecks({ ...app, bundle: review.plugins }, report?.inventory, game) : []
  const evidence: Record<string, string> = {
    observed: w('Application', 'Toepassing'),
    manual: w('Manual', 'Handmatig'),
    receipt: w('Release receipt', 'Releasebewijs'),
    unknown: w('Unknown', 'Onbekend'),
  }
  const methods: Record<Method, string> = {
    auto: w('Automatic detection', 'Automatisch detecteren'),
    manual: w('Manual file copy', 'Handmatig kopiëren'),
    exe: w('EXE installer', 'EXE-installatie'),
    batch: w('Batch/CMD installer', 'Batch/CMD-installatie'),
    ps1: w('PowerShell installer', 'PowerShell-installatie'),
    portable: w('Portable application', 'Draagbare toepassing'),
    portable_plugins: w('Portable application with game plugins', 'Draagbare toepassing met spelplug-ins'),
  }
  const owners = {
    application: w('Application managed', 'Door de toepassing'),
    assisted: w('VIsta assisted', 'Met hulp van VIsta'),
    manual: w('Manual', 'Handmatig'),
  }
  const states: Record<string, string> = {
    match: w('Matches bundle', 'Komt overeen'),
    different: w('Different · review', 'Afwijkend · controleren'),
    inactive: w('Inactive', 'Inactief'),
    missing: w('Missing', 'Ontbreekt'),
    unknown: w('Check incomplete', 'Controle onvolledig'),
  }
  function choose(value: string) {
    setExe(value)
    setWorking(value.split('/').slice(0, -1).join('/'))
  }
  async function change(action: string, extra: Record<string, unknown> = {}) {
    setBusy(true)
    setError(undefined)
    try {
      const result = await invoke<Review | null>('portable_change', {
        request: {
          project,
          game: game ?? null,
          revision: app?.revision,
          action,
          method: portable ? selected : method,
          owner,
          ...extra,
        },
      })
      if (result) {
        setReview(result)
        setRequest(extra)
        choose(result.executables.length === 1 ? result.executables[0] : '')
        setData([])
        setAck(false)
      } else {
        setReview(undefined)
        setConfirm('')
        await refresh()
      }
    } catch (e) {
      setError(e)
      await refresh()
    } finally {
      setBusy(false)
    }
  }
  async function pick() {
    try {
      const root = await open({ directory: true, multiple: false })
      if (root) await change('inspect', { root })
    } catch (e) {
      setError(e)
    }
  }
  async function folder(which: string) {
    try {
      await invoke('portable_folder', { id: app?.id, which })
    } catch (e) {
      setError(e)
    }
  }
  function decision(action: string, label: string, description: string, disabled = false) {
    return confirm !== action ? (
      <button
        type="button"
        className="btn-link small"
        disabled={busy || disabled}
        onClick={() => setConfirm(action)}
      >
        {label}
      </button>
    ) : (
      <div className="pa-review">
        <p>{description}</p>
        <div className="pa-controls">
          <button className="btn-secondary small" disabled={busy || disabled} onClick={() => void change(action)}>
            {label}
          </button>
          <button className="btn-link small" onClick={() => setConfirm('')}>
            {w('Cancel', 'Annuleren')}
          </button>
        </div>
      </div>
    )
  }
  return (
    <section className="portable-box" data-portable={selected}>
      {(!pkg || active || waiting===undefined) && <label>
        {w('Installation type', 'Installatietype')}
        <select
          value={method}
          disabled={busy || !!pending || !!review}
          onChange={(e) => void change('preferences', { method: e.target.value })}
        >
          {Object.entries(methods).map(([k, v]) => (
            <option key={k} value={k} disabled={!!active && !k.startsWith('portable')}>
              {v}
            </option>
          ))}
        </select>
      </label>}
      {!pkg && method === 'auto' && guessed !== 'auto' && (
        <small>
          {guessed === 'choose'
            ? w('Multiple programs found. Choose a type.', 'Meerdere programma’s gevonden. Kies een type.')
            : w('Suggested', 'Voorgesteld') + ' · ' + methods[guessed]}
        </small>
      )}
      {portable && (
        <>
          <h3>{w('Portable application', 'Draagbare toepassing')}</h3>
          {app && active && (
            <>
              <Shortcuts app={app} />
              <small>
                {active.root} / {active.exe}
              </small>
              {active.manual && app.evidence !== 'manual' && (
                <small className="warn-text">
                  {w('Review the previous manual version', 'Controleer de vorige handmatige versie')} ·{' '}
                  {active.manual}
                </small>
              )}
              <details>
                <summary>{w('Executable and version evidence', 'Programma en versiebewijs')}</summary>
                <p>
                  {w('Working folder', 'Werkmap')} · {active.root}/{active.working}
                </p>
                <small>SHA-256 · {active.sha256}</small>
                {active.confirmed_at && (
                  <small>
                    {w('Confirmed', 'Bevestigd')} · {new Date(active.confirmed_at).toLocaleString()}
                  </small>
                )}
                <small>
                  {w('Version source', 'Versiebron')} · {evidence[app.evidence]} · {app.version ?? '?'}{' '}
                  {app.observed_version &&
                    app.observed_version !== app.version &&
                    ' · APP_VERSION ' + app.observed_version}
                </small>
              </details>
              {app.token && (
                <details open={app.changed || undefined}>
                  <summary>
                    {w('Confirm executable or edit version', 'Programma bevestigen of versie aanpassen')}
                  </summary>
                  <small>
                    {active.exe} ·{' '}
                    {w(
                      'Only confirm changes you recognize. Clear the field to use detection.',
                      'Bevestig alleen bekende wijzigingen. Wis het veld voor detectie.',
                    )}
                  </small>
                  {app.changed && (
                    <small>
                      {w('New SHA-256', 'Nieuwe SHA-256')} · {app.current_hash}
                    </small>
                  )}
                  <label>
                    {w('Manual version', 'Handmatige versie')}
                    <input value={manual} onChange={(e) => setManual(e.target.value)} maxLength={100} />
                  </label>
                  <button
                    className="btn-secondary small"
                    disabled={busy || !!pending}
                    onClick={() => void change('confirm', { token: app.token, version: manual })}
                  >
                    {w('Confirm this copy', 'Dit exemplaar bevestigen')}
                  </button>
                </details>
              )}
            </>
          )}
          <label>
            {w('Update owner', 'Updates beheren')}
            <select
              disabled={busy || !!pending || !!review}
              value={owner}
              onChange={(e) => void change('preferences', { owner: e.target.value })}
            >
              {Object.entries(owners).map(([k, v]) => (
                <option key={k} value={k}>
                  {v}
                </option>
              ))}
            </select>
          </label>
          <small>
            {owner === 'application'
              ? w(
                  'Use the built-in updater, then rescan the app and plugins.',
                  'Gebruik de ingebouwde updater en scan opnieuw.',
                )
              : owner === 'assisted'
                ? w(
                    'Prepare a separate copy and keep the original for rollback.',
                    'Maak een apart exemplaar en bewaar het origineel.',
                  )
                : w('Update the files yourself, then rescan.', 'Werk bestanden zelf bij en scan opnieuw.')}
          </small>
          {active && app && !pending && (
            <>
              {game && !attached && (
                <button className="btn-secondary small" disabled={busy} onClick={() => void change('associate')}>
                  {w('Use with this game', 'Met dit spel gebruiken')}
                </button>
              )}
              {game && attached && (
                <label className="pa-check">
                  <input
                    type="checkbox"
                    checked={app.games[game]}
                    disabled={busy}
                    onChange={(e) => void change('associate', { alongside: e.target.checked })}
                  />
                  {w('Start alongside game', 'Samen met het spel starten')}
                </label>
              )}
              {attached &&
                decision(
                  'detach',
                  w('Detach this game', 'Dit spel ontkoppelen'),
                  w(
                    'Keep all files and history. Stop launching this app for this game.',
                    'Bewaar bestanden en geschiedenis. Stop automatisch starten voor dit spel.',
                  ),
                )}
              {!Object.keys(app.games).length &&
                decision(
                  'unlink',
                  w('Unlink application', 'Toepassing ontkoppelen'),
                  w(
                    'Forget the application and previous paths. All folders stay on disk.',
                    'Vergeet de koppeling. Alle mappen blijven op schijf.',
                  ),
                )}
              {app.previous && (
                <details>
                  <summary>{w('Recovery copy', 'Herstelexemplaar')}</summary>
                  <small>{app.previous.root}</small>
                  <button className="btn-link small" onClick={() => void folder('previous')}>
                    {w('Open previous folder', 'Vorige map openen')}
                  </button>
                  {decision(
                    'rollback',
                    w('Roll back', 'Terugzetten'),
                    w(
                      'Check recent settings and progress first. Both folders stay intact. Game plugins stay unchanged.',
                      'Controleer de voortgang eerst. Beide mappen en spelplug-ins blijven behouden.',
                    ),
                    app.status === 'running',
                  )}
                </details>
              )}
            </>
          )}
          {!pending && !review && (
            <div className="pa-controls">
              <button className="btn-secondary small" disabled={busy} onClick={() => void pick()}>
                {active
                  ? w('Locate again', 'Opnieuw zoeken')
                  : w('Link existing folder', 'Bestaande map koppelen')}
              </button>
              {pkg && (!active || owner === 'assisted') && (
                <button
                  className="btn-primary small"
                  disabled={busy || app?.status === 'running'}
                  onClick={() => void change('inspect', { receipt: pkg.id })}
                >
                  {w('Set up from Staging', 'Vanuit Staging instellen')}
                </button>
              )}
            </div>
          )}
          {review && (
            <div className="pa-review">
              <strong>
                {w('Review copy', 'Exemplaar controleren')} {review.release && '· ' + review.release} · {review.count}{' '}
                {w('files', 'bestanden')} · {(review.bytes / 1048576).toFixed(1)} MiB
              </strong>
              {active && (
                <small>
                  {w('Current', 'Huidig')} · {app.version ?? '?'} · {active.root}
                </small>
              )}
              <small>{review.destination}</small>
              {review.available != null && (
                <small>
                  {(review.available / 1073741824).toFixed(1)} GiB {w('free', 'vrij')}
                </small>
              )}
              {app && (
                <small>
                  {w('Linked games', 'Gekoppelde spellen')} · {Object.keys(app.games).length}
                </small>
              )}
              {!!proposed.length && (
                <details>
                  <summary>{w('Plugin comparison after switch', 'Plug-ins na overstap')}</summary>
                  {proposed.map((c) => (
                    <small key={c.name}>
                      {c.name} · {states[c.state]}
                    </small>
                  ))}
                </details>
              )}
              <label>
                {w('Launcher', 'Startprogramma')}
                <select value={exe} onChange={(e) => choose(e.target.value)}>
                  <option value="">{w('Select an EXE', 'Kies een EXE')}</option>
                  {review.executables.map((e) => (
                    <option key={e}>{e}</option>
                  ))}
                </select>
              </label>
              {exe && <small>APP_VERSION · {review.versions?.[exe] ?? evidence.unknown}</small>}
              {review.hashes?.[exe] && <small>SHA-256 · {review.hashes[exe]}</small>}
              <label>
                {w('Working folder relative to the app', 'Werkmap binnen de toepassing')}
                <input
                  placeholder="."
                  value={working}
                  onChange={(e) => setWorking(e.target.value.replaceAll('\\', '/'))}
                />
              </label>
              {active && !!request.receipt && (
                <>
                  <strong>{w('Personal data', 'Persoonlijke gegevens')}</strong>
                  <small>
                    {w(
                      'Select only settings and progress you want to carry over. Check other files manually.',
                      'Kies alleen instellingen en voortgang die je wilt meenemen. Controleer de rest handmatig.',
                    )}
                  </small>
                  <div className="pa-review-list">
                    {review.data.map((p) => (
                      <label className="pa-check" key={p}>
                        <input
                          type="checkbox"
                          checked={data.includes(p)}
                          onChange={(e) => setData(e.target.checked ? [...data, p] : data.filter((a) => a !== p))}
                        />
                        {p}{' '}
                        {review.collisions.includes(p) && w('· replaces default', '· vervangt standaardbestand')}
                      </label>
                    ))}
                  </div>
                  {!!review.other.length && (
                    <details>
                      <summary>
                        {w('Other changes left in the original', 'Andere wijzigingen blijven in het origineel')} ·{' '}
                        {review.other.length}
                      </summary>
                      <div className="pa-review-list">
                        {review.other.map((p) => (
                          <small key={p}>{p}</small>
                        ))}
                      </div>
                    </details>
                  )}
                </>
              )}
              <label className="pa-check">
                <input type="checkbox" checked={ack} onChange={(e) => setAck(e.target.checked)} />
                {w(
                  'I reviewed the program, folders and data.',
                  'Ik heb het programma, de mappen en de gegevens gecontroleerd.',
                )}
              </label>
              <div className="pa-controls">
                <button
                  className="btn-primary small"
                  disabled={!exe || !ack || busy}
                  onClick={() =>
                    void change(request.receipt ? 'prepare' : 'link', {
                      ...request,
                      exe,
                      working,
                      token: review.token,
                      data,
                    })
                  }
                >
                  {request.receipt
                    ? w('Prepare copy', 'Exemplaar voorbereiden')
                    : w('Confirm link', 'Koppeling bevestigen')}
                </button>
                <button className="btn-link small" disabled={busy} onClick={() => setReview(undefined)}>
                  {w('Cancel', 'Annuleren')}
                </button>
              </div>
            </div>
          )}
          {pending && (
            <div className="pa-review">
              <strong>
                {pending.ready
                  ? w('Resume review', 'Controle hervatten')
                  : w('Copy interrupted · prepare again', 'Kopiëren onderbroken · probeer opnieuw')}
              </strong>
              <small>
                {pending.copy.root} · {pending.copy.exe} · {pending.copy.release}
              </small>
              <small>
                {w('Personal files', 'Persoonlijke bestanden')} · {pending.data.length} ·{' '}
                {w('Linked games', 'Gekoppelde spellen')} · {Object.keys(app!.games).length}
              </small>
              <button className="btn-link small" onClick={() => void folder('pending')}>
                {w('Inspect folder', 'Map bekijken')}
              </button>
              {pending.ready && (
                <button
                  className="btn-primary small"
                  disabled={busy || app?.status === 'running'}
                  onClick={() => void change('activate')}
                >
                  {w('Switch to this copy', 'Dit exemplaar gebruiken')}
                </button>
              )}
              <button className="btn-secondary small" disabled={busy} onClick={() => void change('cancel')}>
                {active
                  ? w('Keep previous copy', 'Vorig exemplaar behouden')
                  : w('Cancel setup', 'Installatie annuleren')}
              </button>
            </div>
          )}
          {selected === 'portable_plugins' && active && (
            <>
              <h3>{w('Game plugins', 'Spelplug-ins')}</h3>
              {!attached ? (
                <small>
                  {w(
                    'Select and associate a game to compare files.',
                    'Koppel een spel om bestanden te vergelijken.',
                  )}
                </small>
              ) : (
                <>
                  {checks.map((c) => (
                    <div key={c.name} className="pa-entry" data-warning={c.state !== 'match'}>
                      <strong>
                        {c.name} · {states[c.state]}
                      </strong>
                      <small>
                        {c.file?.version ?? '?'} · {c.file?.location ?? '—'}
                      </small>
                    </div>
                  ))}
                  {!checks.length && (
                    <small>
                      {w(
                        'No matching bundle evidence. Review plugin files manually.',
                        'Geen bundel gevonden. Controleer bestanden handmatig.',
                      )}
                    </small>
                  )}
                  {loot(project) && (
                    <small>
                      {w(
                        'In LootGoblin, check Setup → Plugin. Check shared ScriptHookVI users in Frameworks before updating.',
                        'Controleer Setup → Plugin in LootGoblin en kijk bij Frameworks welke mods ScriptHookVI delen.',
                      )}
                    </small>
                  )}
                  <div className="pa-controls">
                    <button
                      className="btn-secondary small"
                      disabled={scan.isFetching}
                      onClick={() => void refresh()}
                    >
                      {w('Check game plugins', 'Spelplug-ins controleren')}
                    </button>
                    {!tracking && <TrackButton warning={warning} disabled={waiting} label={w('Track plugin installation','Plugininstallatie volgen')} name={project.split('/').pop()} project={project} />}
                  </div>
                </>
              )}
            </>
          )}
        </>
      )}
      {busy && <small role="status">{w('Checking files…', 'Bestanden controleren…')}</small>}
      {!!error && <ErrorBox compact error={toUiError(error)} />}
      <LaunchReport
        report={report?.launch}
        paths={[
          ...(report?.inventory?.files ?? [])
            .filter(
              (f) =>
                f.project?.toLowerCase() === project.toLowerCase() ||
                checks.some((c) => c.name === f.name.toLowerCase()),
            )
            .map((f) => f.path),
        ]}
      />
    </section>
  )
}
