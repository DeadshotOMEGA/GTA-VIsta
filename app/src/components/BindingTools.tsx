import { useEffect, useMemo, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { useQueryClient } from '@tanstack/react-query'
import { BookOpen, Download, FileSearch, History, Keyboard, Plus, Search } from 'lucide-react'
import { api, toUiError } from '../api'
import { keys, useBindings, useFrameworks, useBoot, useRepositories } from '../hooks/data'
import { canonicalProject } from '../manage'
import { useInstallation } from '../hooks/useInstallation'
import {
  capturedKey,
  chordKey,
  keyGroup,
  keyboardGroups,
  keyboardGroupNames,
  keyLabel,
  type KeyboardGroup,
  suggestions,
  type Assignment,
  type BindingReport,
  type Change,
  type ConfigInspection,
  type Proposal,
  type RecordEntry,
  type SearchResult,
} from '../keyBindings'
import { DrawerFrame } from './ProjectDrawer'
import { Dialog } from './Dialog'
import '../styles/bindingTools.css'

type Report = BindingReport
function useW() {
  const { i18n } = useTranslation()
  return (en: string, nl: string) => (i18n.language.startsWith('nl') ? nl : en)
}
function useWork(r?: Report) {
  const client = useQueryClient()
  const { t } = useTranslation()
  const [error, fail] = useState('')
  const [busy, work] = useState(false)
  const run = async (fn: () => Promise<unknown>) => {
    fail('')
    work(true)
    try {
      await fn()
    } catch (e) {
      const msg = toUiError(e).detail
      const key = msg.split('keyBindings.')[1]
      fail(key ? t('bindings.' + key) : msg)
    } finally {
      work(false)
    }
  }
  const change = (cmd: object, done?: () => void) =>
    run(async () => {
      if (!r) return
      await api.changeBinding(r, cmd)
      done?.()
      await Promise.all(
        [keys.frameworks, keys.installed, keys.manage, ['installation-report']].map((queryKey) =>
          client.invalidateQueries({ queryKey }),
        ),
      )
    })
  return {
    run,
    change,
    busy,
    error: error && (
      <p role="alert" className="kb-warning">
        {error}
      </p>
    ),
  }
}
function Side({ title, close, children }: { title: string; close: () => void; children: ReactNode }) {
  const [wide, expand] = useState(false)
  const selection = useMemo(() => ({ key: title }), [title])
  return (
    <DrawerFrame title={title} onClose={close} wide={wide} onResize={() => expand(!wide)} selection={selection} overlay>
      <div className="kb-detail kb-tools">{children}</div>
    </DrawerFrame>
  )
}

function KeyPicker({ value, change, modifiers, unavailable }: {
  value: string
  change: (key: string) => void
  modifiers: boolean
  unavailable?: number[]
}) {
  const w = useW()
  const { t } = useTranslation()
  const [group, chooseGroup] = useState<KeyboardGroup>(() => keyGroup(chordKey(value) ?? 1))
  const [capture, listen] = useState(false)
  const [invalid, reject] = useState(false)
  const key = value.split('+').at(-1)
  const parts = ['Ctrl', 'Shift', 'Alt']
  useEffect(() => {
    if (!capture) return
    const stop = () => listen(false)
    const handle = (e: KeyboardEvent) => {
      if (document.visibilityState === 'hidden') return stop()
      e.preventDefault()
      e.stopImmediatePropagation()
      if (e.repeat) return
      if (e.key === 'Escape') return stop()
      if (['Control', 'Shift', 'Alt'].includes(e.key)) return
      const mods = [e.ctrlKey ? 'Ctrl' : '', e.shiftKey ? 'Shift' : '', e.altKey ? 'Alt' : ''].filter(Boolean)
      const id = capturedKey(e)
      if (!id || unavailable?.includes(id) || e.metaKey || (!modifiers && mods.length)) {
        reject(true)
        return
      }
      reject(false)
      chooseGroup(keyGroup(id))
      change([...mods, keyLabel(id)].join('+'))
      stop()
    }
    window.addEventListener('keydown', handle, true)
    window.addEventListener('blur', stop)
    return () => {
      window.removeEventListener('keydown', handle, true)
      window.removeEventListener('blur', stop)
    }
  }, [capture, change, modifiers, unavailable])
  return (
    <div className="kb-picker">
      <div className="kb-line">
        <kbd>{value || '—'}</kbd>
        <button
          className="btn-secondary"
          type="button"
          onBlur={() => listen(false)}
          onClick={() => {
            listen(!capture)
            reject(false)
          }}
        >
          <Keyboard size={15} />
          {capture
            ? w('Listening · Esc to cancel', 'Luisteren · Esc om te stoppen')
            : w('Press a key', 'Druk op een toets')}
        </button>
      </div>
      {invalid && (
        <small role="alert">{w('This key or modifier combination is unavailable for this binding.', 'Deze toetscombinatie is niet beschikbaar voor deze sneltoets.')}</small>
      )}
      <select aria-label={t('bindings.keyGroup')} value={group} onChange={(e) => chooseGroup(e.target.value as KeyboardGroup)}>
        {keyboardGroupNames.map((name) => <option key={name} value={name}>{t('bindings.' + name)}</option>)}
      </select>
      <div className="kb-grid">
        {keyboardGroups[group].map((n) => (
          <button
            key={n}
            type="button"
            aria-pressed={key === keyLabel(n)}
            disabled={unavailable?.includes(n)}
            onClick={() => {
              listen(false)
              change([...parts.filter((m) => value.split('+').slice(0, -1).includes(m)), keyLabel(n)].join('+'))
            }}
          >
            {keyLabel(n)}
          </button>
        ))}
      </div>
      {modifiers && (
        <div className="kb-line">
          {parts.map((m) => (
            <label key={m}>
              <input
                type="checkbox"
                checked={value.split("+").slice(0, -1).includes(m)}
                disabled={!key}
                onChange={() =>
                  change([...parts.filter((p) => (p === m) !== value.split('+').slice(0, -1).includes(p)), key].join('+'))
                }
              />
              {m}
            </label>
          ))}
        </div>
      )}
    </div>
  )
}
function Form({
  r,
  entry,
  initial,
  owner,
  inspection,
  plugins = false,
  close,
}: {
  r: Report
  entry?: RecordEntry
  initial?: string
  owner?: string
  inspection?: ConfigInspection
  plugins?: boolean
  close: () => void
}) {
  const w = useW()
  const { t } = useTranslation()
  const task = useWork(r)
  const [filter, search] = useState('')
  const [source, choose] = useState(entry?.owner ?? owner ?? '')
  const [custom, setCustom] = useState(entry?.owner ? '' : entry?.label ?? '')
  const [config, setConfig] = useState(inspection)
  const [browse, setBrowse] = useState(plugins || !!inspection)
  const [query, setQuery] = useState('')
  const [name, rename] = useState(entry?.name ?? '')
  const [context, setContext] = useState(entry?.context ?? 'unknown')
  const [notes, note] = useState(entry?.notes ?? '')
  const [key, setKey] = useState(entry?.chord ?? initial ?? '')
  const [target, match] = useState(entry?.target ?? '')
  const owners = r.workspace?.owners ?? []
  const options = owners.filter(
    (o) => o.id === source || (o.label + ' ' + o.id).toLowerCase().includes(filter.trim().toLowerCase()),
  )
  const candidates = r.actions.filter(
    (a) =>
      a.stable &&
      a.loader !== 'manual' &&
      a.stable !== entry?.id &&
      source &&
      (a.project === source || a.owner_path === source || a.evidence.some((e) => e.path === source)),
  )
  const existing = owners.some((o) => o.id === source)
  const inspect = () => task.run(async () => {
    const result = await api.inspectBindingConfig(r)
    if (result) {
      setConfig(result)
      setQuery('')
      setBrowse(true)
    }
  })
  const choices = config
    ? config.rows.map(([field, chord]) => ({ field, chord, file: config.file, owner: config.owner }))
    : (r.hints ?? []).map((h) => ({ ...h, field: h.kind === 'query' ? w('Key check', 'Toetscontrole') : w('Plugin prompt', 'Pluginmelding') }))
  const visible = choices.filter((c) => [c.field, c.chord, c.file].join(' ').toLowerCase().includes(query.toLowerCase().trim()))
  return (
    <Side
      title={entry ? w('Edit observation', 'Waarneming bewerken') : w('Add Binding', 'Toets toevoegen')}
      close={close}
    >
      <p className="muted">
        {w(
          'Record what happened in this game. Mod settings stay unchanged.',
          'Leg vast wat er in dit spel gebeurde. Modinstellingen blijven ongewijzigd.',
        )}
      </p>
      {!entry && (
        <section className="kb-tools">
          <div className="kb-line">
            <button type="button" className="btn-secondary" disabled={task.busy} onClick={inspect}>
              <FileSearch size={15} />{w('Inspect config', 'Configuratie bekijken')}
            </button>
            {(config || plugins) && <button className="btn-link" onClick={() => setBrowse(!browse)}>
              {browse ? w('Hide results', 'Resultaten verbergen') : w('Show results', 'Resultaten tonen')}
            </button>}
          </div>
          {browse && <>
            <strong>{config?.file ?? w('Plugin hints', 'Pluginhints')}</strong>
            <small>{config
              ? w('Choose a keyboard field to fill in the form. Verify the action before saving.', 'Kies een toetsenbordveld en controleer de actie voor het opslaan.')
              : w('These DLL and ASI clues may be incidental. Only save shortcuts you have verified.', 'Deze DLL- en ASI-hints kunnen toevallig zijn. Bewaar alleen gecontroleerde sneltoetsen.')}</small>
            {choices.length > 0 && <input type="search" aria-label={w('Filter results', 'Resultaten filteren')}
              placeholder={w('Filter by name or key', 'Filter op naam of toets')} value={query} onChange={(e) => setQuery(e.target.value)} />}
            <div className="kb-discovery">
              {!visible.length && <small role="status">{w('No matching keyboard fields. You can still enter the binding below.', 'Geen passende toetsenbordvelden. Voer de toets hieronder zelf in.')}</small>}
              {visible.slice(0, 100).map((row, index) => (
                <button type="button" className="kb-peer" key={index} onClick={() => {
                  const id = owner || row.owner || ''
                  choose(id)
                  setCustom(id ? '' : row.file.replace(/\.[^.]+$/, '').slice(0, 80))
                  setKey(row.chord)
                  const field = row.field.split('.').at(-1) ?? row.field
                  const matches = r.actions.filter((a) => a.stable && a.loader !== 'manual' && a.chord === row.chord
                    && (a.project === id || a.owner_path === id)
                    && a.evidence.some((e) => e.path.toLowerCase().endsWith('/' + row.file.toLowerCase()) && e.selector.toLowerCase() === row.field.toLowerCase()))
                  const hit = matches.length === 1 ? matches[0] : undefined
                  match(hit?.stable ?? '')
                  rename(hit?.name ?? (config ? field.replace(/[_-]+/g, ' ') : ''))
                  note((row.file + ' · ' + row.field).slice(0, 512))
                  setBrowse(false)
                }}>
                  <span>{!config && <strong>{row.file} · </strong>}{row.field}</span><kbd>{row.chord}</kbd>
                </button>
              ))}
              {visible.length > 100 && <small>{w('Showing 100 results. Filter to narrow the list.', '100 resultaten zichtbaar. Verfijn het filter.')}</small>}
            </div>
          </>}
        </section>
      )}
      <label>
        {t('bindings.project')}
        <input
          type="search"
          placeholder={w('Search installed projects and files', 'Zoek geïnstalleerde projecten en bestanden')}
          value={filter}
          onChange={(e) => search(e.target.value)}
        />
      </label>
      <select
        aria-label={t('bindings.project')}
        value={source}
        onChange={(e) => {
          choose(e.target.value)
          match('')
        }}
      >
        <option value="">{w('Unknown project', 'Onbekend project')}</option>
        {source && !existing && (
          <option value={source} disabled>
            {entry?.label ?? source}
          </option>
        )}
        {options.map((o) => (
          <option key={o.id} value={o.id}>
            {o.label} {o.version} {!o.active ? '· ' + t('bindings.inactive') : ''}{' '}
            {o.id.startsWith('{') ? '· ' + o.id : ''}
          </option>
        ))}
      </select>
      {!source && <label>{w('Mod name (optional)', 'Modnaam (optioneel)')}
        <input maxLength={80} value={custom} onChange={(e) => setCustom(e.target.value)} />
      </label>}
      <KeyPicker key={keyGroup(chordKey(key) ?? 1)} value={key} change={setKey} modifiers />
      {candidates.length > 0 && (
        <label>
          {w('Match an existing action', 'Koppel een bestaande actie')}
          <select
            value={target}
            onChange={(e) => {
              match(e.target.value)
              const a = candidates.find((a) => a.stable === e.target.value)
              if (a) rename(a.name)
            }}
          >
            <option value="">{w('New action', 'Nieuwe actie')}</option>
            {candidates.map((a) => (
              <option key={a.id} value={a.stable}>
                {a.name} · {a.chord}
              </option>
            ))}
          </select>
        </label>
      )}
      <label>
        {t('bindings.action')}
        <input
          maxLength={80}
          placeholder={w('Open menu', 'Menu openen')}
          value={name}
          onChange={(e) => rename(e.target.value)}
        />
      </label>
      <label>
        {w('Activation', 'Activering')}
        <select value={context} onChange={(e) => setContext(e.target.value)}>
          {['global', 'gameplay', 'menu', 'conditional', 'unknown'].map((v, i) => (
            <option value={v} key={v}>
              {
                [
                  w('Always', 'Altijd'),
                  w('During gameplay', 'Tijdens het spelen'),
                  w('While a menu is open', 'Met een geopend menu'),
                  w('Under specific conditions', 'Onder bepaalde voorwaarden'),
                  w('Unknown', 'Onbekend'),
                ][i]
              }
            </option>
          ))}
        </select>
      </label>
      <label>
        {w('Notes (optional)', 'Opmerkingen (optioneel)')}
        <textarea rows={3} maxLength={512} value={notes} onChange={(e) => note(e.target.value)} />
      </label>
      {task.error}
      <button
        className="btn-primary"
        disabled={!name.trim() || !key || task.busy || (!!source && !existing)}
        onClick={() =>
          task.change(
            { op: 'observe', id: entry?.id, owner: source, label: source ? '' : custom.trim(), chord: key, context, notes, name, target: target || null },
            close,
          )
        }
      >
        {w('Save binding', 'Toets opslaan')}
      </button>
    </Side>
  )
}
function Lookup({ project, r, close }: { project: string; r?: Report; close: () => void }) {
  const w = useW()
  const { t } = useTranslation()
  const game = useBoot().data?.active
  const [text, type] = useState('')
  const [result, set] = useState<SearchResult>()
  const [checks, mark] = useState<string[]>([])
  const [targets, associate] = useState<Record<string, string>>({})
  const candidates =
    r?.actions.filter((a) => a.stable && a.project?.toLowerCase() === project.toLowerCase() && a.loader !== 'manual') ??
    []
  const task = useWork(r)
  const search = (refresh = false) =>
    task.run(async () => {
      const doc = await api.bindingReadme(project, text, refresh, game)
      const links: Record<string, string> = {}
      for (const f of doc.findings) {
        const hits = candidates.filter((a) =>
          [f.name, f.setting].some(
            (n) =>
              n?.toLowerCase() === a.name.toLowerCase() ||
              (n &&
                a.evidence.some(
                  (e) => e.source === 'setting' && e.selector.split('.').at(-1)?.toLowerCase() === n.toLowerCase(),
                )),
          ),
        )
        if (hits.length === 1 && hits[0].stable) links[f.id] = hits[0].stable
      }
      associate(links)
      mark([])
      set(doc)
    })
  const installed = !!r?.workspace?.owners.some((o) => o.id === project)
  const version = r?.workspace?.owners.find((o) => o.id === project)?.version
  const link = (url: string) => task.run(() => api.openLink(url))
  return (
    <Side title={w('Repository key bindings', 'Toetsen in repository')} close={close}>
      <strong>{project.split('/').slice(-2).join('/')}</strong>
      <div className="kb-clue">
        <input
          aria-label={w('Search clue', 'Zoektekst')}
          maxLength={2048}
          placeholder={w('Heading, link, key or text…', 'Kop, link, toets of tekst…')}
          value={text}
          onChange={(e) => type(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !task.busy) void search()
          }}
        />
        <button className="btn-primary" disabled={task.busy} onClick={() => search()}>
          <Search size={15} />
          {w('Search README', 'README doorzoeken')}
        </button>
      </div>
      <small>
        {w(
          'Leave blank to search the entire README. Pasted text stays local.',
          'Laat leeg voor de hele README. Geplakte tekst blijft lokaal.',
        )}
      </small>
      {task.busy && <p role="status">{w('Checking…', 'Controleren…')}</p>}
      {task.error}
      {result && (
        <>
          <div className="kb-line">
            <small>
              {new URL(result.project).hostname} ·{' '}
              {result.reference || w('Default branch · version may differ', 'Standaardbranch · versie kan afwijken')} ·{' '}
              {new Date(result.checked).toLocaleString()} {result.cached ? '· cache' : ''}
              {!result.reference && (
                <>
                  <br />
                  {version
                    ? w('No matching README for', 'Geen overeenkomende README voor') + ' ' + version
                    : w('Installed version unknown', 'Geïnstalleerde versie onbekend')}
                </>
              )}
            </small>
            <button
              className="btn-link"
              onClick={() => link((result.findings[0]?.url ?? result.sections[0]?.url ?? result.project).split('#')[0])}
            >
              {w('View README', 'README openen')}
            </button>
            <button className="btn-link" disabled={task.busy} onClick={() => search(true)}>
              {w('Check README again', 'Opnieuw controleren')}
            </button>
          </div>
          {result.offline && (
            <p className="kb-warning">
              {w(
                'Refresh failed. Showing the last successful check.',
                'Vernieuwen mislukt. Laatste geslaagde controle.',
              )}
            </p>
          )}
          <section>
            <h3>{w('Documented bindings', 'Gedocumenteerde toetsen')}</h3>
            {!result.findings.length && (
              <p>
                {w(
                  'No matching keys found. Try a different heading.',
                  'Geen functietoetsen gevonden. Probeer een andere kop.',
                )}
              </p>
            )}
            {result.findings.map((f) => (
              <div className="kb-result" key={f.id}>
                <label>
                  <input
                    type="checkbox"
                    checked={checks.includes(f.id)}
                    onChange={(e) => mark(e.target.checked ? [...checks, f.id] : checks.filter((id) => id !== f.id))}
                  />
                  <kbd>{f.chord}</kbd>
                  {f.name}
                </label>
                {checks.includes(f.id) && !!candidates.length && (
                  <label>
                    {w('Link to local action', 'Koppel aan lokale actie')}
                    <select
                      value={targets[f.id] ?? ''}
                      onChange={(e) => associate({ ...targets, [f.id]: e.target.value })}
                    >
                      <option value="">{w('Separate action', 'Aparte actie')}</option>
                      {candidates.map((a) => (
                        <option key={a.id} value={a.stable}>
                          {a.name} · {a.chord}
                        </option>
                      ))}
                    </select>
                  </label>
                )}
                <button className="btn-link" onClick={() => link(f.url)}>
                  {f.heading} ↗
                </button>
              </div>
            ))}
            {installed ? (
              <button
                className="btn-primary"
                disabled={!checks.length || task.busy}
                onClick={() =>
                  task.change({ op: 'accept', project, token: result.token, selected: checks, targets }, close)
                }
              >
                {w('Add selected bindings', 'Geselecteerde toetsen toevoegen')} · {checks.length}
              </button>
            ) : (
              <small>
                {w(
                  'Select a game with this project installed to add keys.',
                  'Kies een spel met dit project om toetsen toe te voegen.',
                )}
              </small>
            )}
          </section>
          {[
            [w('Potential conflicts', 'Mogelijke conflicten'), result.warnings],
            [w('Alternative keys', 'Alternatieve toetsen'), result.alternatives],
          ].map(
            ([title, values]) =>
              Array.isArray(values) &&
              !!values.length && (
                <section key={String(title)}>
                  <h3>{title}</h3>
                  {values.map((v) => (
                    <p key={v}>{v}</p>
                  ))}
                </section>
              ),
          )}
          <h3>{w('Configuration & instructions', 'Configuratie en instructies')}</h3>
          {result.sections.map((s, i) => (
            <details key={s.url} open={s.matched || i === 0}>
              <summary>{s.heading}</summary>
              {s.lines.map((line, j) => (
                <p key={j}>{line}</p>
              ))}
              <button className="btn-link" onClick={() => link(s.url)}>
                {t('bindings.source')} ↗
              </button>
            </details>
          ))}
        </>
      )}
    </Side>
  )
}
function SearchButton({ r, project }: { r?: Report; project: string }) {
  const w = useW()
  const [open, set] = useState(false)
  if (!/^https:\/\/(github\.com|git\.gtahub\.st)\//i.test(project)) return null
  return (
    <>
      <button type="button" className="btn-secondary" onClick={() => set(true)}>
        <BookOpen size={15} />
        {w('Search README', 'README doorzoeken')}
      </button>
      {open && <Lookup key={project} project={project} r={r} close={() => set(false)} />}
    </>
  )
}
export function ProjectBindings({ url, id }: { url: string; id: string }) {
  const scan = useBindings(useFrameworks())
  const r = scan.data
  const project = canonicalProject(url, useRepositories().data) ?? url
  const p = r?.workspace?.owners.find((p) => p.id.toLowerCase() === project.toLowerCase() || p.id === id)
  const [open, set] = useState(false)
  const w = useW()
  const rows = r?.actions.filter((a) => a.project?.toLowerCase() === project.toLowerCase() || a.project === id) ?? []
  return (
    <div className="kb-tools kb-project">
      <strong>
        <Keyboard size={16} /> {w('Key Bindings', 'Toetsen')}
      </strong>
      {rows.map((a) => (
        <div key={a.id}>
          <kbd>{a.chord}</kbd> {a.name}
        </div>
      ))}
      <div className="kb-line">
        {p && (
          <button type="button" className="btn-secondary" onClick={() => set(true)}>
            <Plus size={15} />
            {w('Add Binding', 'Toets toevoegen')}
          </button>
        )}
        <SearchButton project={p?.id.startsWith('https://') ? p.id : project} r={r} />
      </div>
      {r && open && p && <Form r={r} owner={p.id} close={() => set(false)} />}
    </div>
  )
}

function issueText(w: ReturnType<typeof useW>, issue: string) {
  return (
    {
      discrepancy: w('Binding discrepancy', 'Afwijkende toets'),
      verify: w('Needs verification', 'Verificatie nodig'),
      restore: w('Project reinstalled', 'Project opnieuw geïnstalleerd'),
      update: w('Binding changed after update', 'Toets gewijzigd na update'),
      external: w('Binding changed outside VIsta', 'Toets buiten VIsta gewijzigd'),
    } as Record<string, string>
  )[issue]
}
function Person({ r, entry, a, defer }: { r: Report; entry: RecordEntry; a: Assignment; defer: () => void }) {
  const task = useWork(r)
  const w = useW()
  const [edit, setEdit] = useState(false)
  const [remove, ask] = useState(false)
  const confirm = (choice: string) => task.change({ op: 'confirm', id: entry.id, choice })
  return (
    <div className="kb-tools kb-note">
      <strong>
        {entry.source ? w('Documented', 'Gedocumenteerd') : w('Observed by you', 'Door jou waargenomen')} ·{' '}
        {entry.chord}
      </strong>
      <small>
        {entry.label} · {new Date(entry.date).toLocaleDateString()} {entry.version}
      </small>
      {entry.notes && <p>{entry.notes}</p>}
      {entry.source && (
        <button className="btn-link" onClick={() => task.run(() => api.openLink(entry.source!.url))}>
          {entry.source.heading} · {entry.source.reference || w('Default branch', 'Standaardbranch')} ↗
        </button>
      )}
      {entry.archived && <small>{w('Archived', 'Gearchiveerd')}</small>}
      {a.alternate === entry.chord && (
        <div className="kb-line">
          {[a.chord, entry.chord].map((k) => (
            <button className="btn-secondary" key={k} disabled={task.busy} onClick={() => confirm(k)}>
              {w('Confirm', 'Bevestig')} {k}
            </button>
          ))}
          <button className="btn-link" onClick={defer}>
            {w('Investigate later', 'Later onderzoeken')}
          </button>
          <small>
            {w('Confirmation leaves your mod settings unchanged.', 'Je modinstellingen blijven gelijk na bevestiging.')}
          </small>
        </div>
      )}
      {entry.verify && !entry.archived && (
        <button className="btn-secondary" onClick={() => confirm('verified')}>
          {w('Still correct', 'Nog juist')}
        </button>
      )}
      {a.issue === 'restore' && (
        <button className="btn-secondary" onClick={() => confirm('restore')}>
          {w('Restore and verify', 'Herstellen en controleren')}
        </button>
      )}
      <div className="kb-line">
        {!entry.source && (
          <button className="btn-link" onClick={() => setEdit(true)}>
            {w('Edit observation', 'Waarneming bewerken')}
          </button>
        )}
        <button
          className="btn-link"
          disabled={task.busy}
          onClick={() => (remove ? task.change({ op: 'delete', id: entry.id }) : ask(true))}
        >
          {remove
            ? w('Confirm removal', 'Verwijderen bevestigen')
            : entry.source
              ? w('Remove reference', 'Verwijzing verwijderen')
              : w('Delete observation', 'Waarneming verwijderen')}
        </button>
        {remove && (
          <button className="btn-link" onClick={() => ask(false)}>
            {w('Cancel', 'Annuleren')}
          </button>
        )}
      </div>
      {edit && <Form entry={entry} close={() => setEdit(false)} r={r} />}
      {task.error}
    </div>
  )
}
function Editor({ r, a, backup, children, scanIssueLink }: {
  r: Report
  a: Assignment
  backup?: Change
  children?: ReactNode
  scanIssueLink?: ReactNode
}) {
  const w = useW()
  const { t } = useTranslation()
  const task = useWork(r)
  const { locked } = useInstallation()
  const [key, set] = useState(a.edit?.key ?? '')
  const [pending, show] = useState<{ proposal: Proposal; request: object }>()
  const [approved, approve] = useState(false)
  const cap = a.edit
  const data = r.workspace!.data
  const changes = data.history.filter((x) => x.stable === a.stable).reverse()
  const choice = data.preferred[a.stable!]
  const disabled = !r.complete || locked || task.busy || !r.workspace?.stamp
  const propose = (value: string, kind = 'save', file?: string) =>
    task.run(async () => {
      const request = { op: 'edit', stable: a.stable, key: value, kind, backup: file }
      const proposal = await api.changeBinding(r, request)
      if (proposal) {
        approve(false)
        show({ proposal, request })
      }
    })
  const p = pending?.proposal
  const review = p && (p.conflicts.some((c) => !c.startsWith('contextual')) || p.shared.length > 0 || !!backup)
  if (!cap) return null
  return (
    <div className="kb-tools">
      {!backup && (
        <>
          <h3>{w('Edit in VIsta', 'Bewerken in VIsta')}</h3>
          <small>
            {cap.path} · {w('Configured', 'Ingesteld')} {cap.key}
          </small>
          {!a.active && (
            <p className="kb-warning">
              {w(
                'Mod disabled. Preview shows conflicts if enabled.',
                'Mod uitgeschakeld. Voorbeeld toont conflicten na inschakelen.',
              )}
            </p>
          )}
          {choice && choice.after !== cap.key && (
            <div className="kb-line">
              <span>
                {w('Your choice', 'Jouw keuze')} · {choice.after}
              </span>
              <button className="btn-secondary" disabled={disabled} onClick={() => propose(choice.after, 'reapply')}>
                {w('Reapply', 'Opnieuw toepassen')}
              </button>
              <button
                className="btn-link"
                disabled={task.busy}
                onClick={() => task.change({ op: 'keep', stable: a.stable })}
              >
                {w('Keep current', 'Huidige behouden')}
              </button>
            </div>
          )}
          <KeyPicker value={key} modifiers={cap.modifiers} unavailable={cap.unavailable} change={set} />
          {r.complete && (
            <div className="kb-suggestions">
              <small>{w('Suggested keys', 'Voorgestelde toetsen')}</small>
              <div className="kb-line">
                {suggestions(r, a)
                  .slice(0, 10)
                  .map((s) => (
                    <button className="btn-secondary" key={s.key} onClick={() => set(s.key)}>
                      {s.key}
                      {s.rank === 2 ? ' · ' + w('Separate contexts', 'Andere context') : ''}
                    </button>
                  ))}
              </div>
            </div>
          )}
          {children}
          <div className="kb-line">
            <button className="btn-primary" disabled={disabled || key === cap.key} onClick={() => propose(key)}>
              {w('Preview change', 'Wijziging bekijken')}
            </button>
            {cap.reset && (
              <button
                className="btn-link"
                disabled={disabled || cap.key === cap.reset}
                onClick={() => propose(cap.reset!, 'default')}
              >
                {w('Restore default', 'Standaard herstellen')} · {cap.reset}
              </button>
            )}
            {changes.length > 0 && (
              <button
                className="btn-link"
                disabled={disabled || changes[0].before === cap.key}
                onClick={() => propose(changes[0].before, 'undo')}
              >
                {w('Undo last change', 'Laatste wijziging ongedaan maken')}
              </button>
            )}
          </div>
          <details>
            <summary>
              <History size={14} /> {w('Change history', 'Wijzigingsgeschiedenis')} · {changes.length}
            </summary>
            {changes.map((c) => (
              <div key={c.id} className="kb-line">
                <small>
                  {new Date(c.date).toLocaleString()} · {c.before} → {c.after} {c.version}
                </small>
                {[c.before, c.after]
                  .filter((v) => v !== cap.key)
                  .map((k, i) => (
                    <button key={i} className="btn-link" disabled={disabled} onClick={() => propose(k, 'restore')}>
                      {w('Restore', 'Herstellen')} {k}
                    </button>
                  ))}
              </div>
            ))}
          </details>
        </>
      )}
      {backup && (
        <button
          className="btn-secondary"
          disabled={disabled}
          onClick={() => propose(backup.before, 'recover', backup.id)}
        >
          {w('Compare backup', 'Back-up vergelijken')}
        </button>
      )}
      {locked && <small className="kb-warning">{t('bindings.tracking')}</small>}
      {!r.complete && (
        <div className="kb-scan-help">
          <small>{t('bindings.editPaused')}</small>
          {scanIssueLink}
        </div>
      )}
      {task.error}
      {p && pending && (
        <Dialog
          open
          title={
            backup
              ? w('Recover entire configuration', 'Hele configuratie herstellen')
              : w('Review change', 'Wijziging controleren')
          }
          onClose={() => show(undefined)}
          actions={
            <>
              <button className="btn-secondary" onClick={() => show(undefined)}>
                {w('Cancel', 'Annuleren')}
              </button>
              <button
                className="btn-primary"
                disabled={disabled || (!!review && !approved)}
                onClick={() => task.change({ ...pending.request, commit: p.token }, () => show(undefined))}
              >
                {backup ? w('Recover backup', 'Back-up herstellen') : w('Save changes', 'Wijzigingen opslaan')}
              </button>
            </>
          }
        >
          <div className="kb-tools">
            <strong>
              {a.provider} · {a.name}
            </strong>
            <code>{p.path}</code>
            <div className="kb-line">
              <kbd>{p.before}</kbd> → <kbd>{p.after}</kbd>
              <small>
                {w('Stored value', 'Opgeslagen waarde')} · {p.from} → {p.to}
              </small>
            </div>
            {p.version_warning && (
              <p className="kb-warning">
                {w(
                  'Different or unknown version. Check compatibility first.',
                  'Andere of onbekende versie. Controleer de compatibiliteit.',
                )}
              </p>
            )}
            {!!p.shared.length && (
              <p>
                {w('Shared configuration', 'Gedeelde configuratie')} · {p.shared.join(', ')}
              </p>
            )}
            {p.differences.length > 0 && <pre>{p.differences.join('\n')}</pre>}
            {p.conflicts.length ? (
              p.conflicts.map((conflict, i) => (
                <small key={i} className="kb-warning">
                  {conflict}
                </small>
              ))
            ) : (
              <small>{w('No known conflicts', 'Geen bekende conflicten')}</small>
            )}
            {review && (
              <label>
                <input type="checkbox" checked={approved} onChange={(e) => approve(e.target.checked)} />
                {backup
                  ? w('I want to replace the entire file.', 'Ik wil het hele bestand vervangen.')
                  : w('I understand the overlap or shared effects.', 'Ik begrijp de overlap of gedeelde gevolgen.')}
              </label>
            )}
            <small>{w('VIsta will back up the file before saving.', 'VIsta maakt eerst een back-up.')}</small>
            {task.error}
          </div>
        </Dialog>
      )}
    </div>
  )
}
export function BindingTools({
  r,
  a,
  children,
  defer,
  scanIssueLink,
}: {
  r: Report
  a: Assignment
  children: ReactNode
  defer: () => void
  scanIssueLink: ReactNode
}) {
  const w = useW()
  if (!r.workspace) return <>{children}</>
  return (
    <div className="kb-tools">
      {a.issue && <strong className="kb-warning">{issueText(w, a.issue)}</strong>}
      {a.records?.map((id) => {
        const e = r.workspace!.data.entries.find((v) => v.id === id)
        return e ? <Person key={id} entry={e} a={a} r={r} defer={defer} /> : null
      })}
      {a.project && <SearchButton r={r} project={a.project} />}
      {a.edit ? (
        <Editor key={a.id + r.workspace.stamp} r={r} a={a} scanIssueLink={scanIssueLink}>
          {children}
        </Editor>
      ) : (
        children
      )}
    </div>
  )
}
export function BindingBackups() {
  const r = useBindings(useFrameworks()).data
  const task = useWork(r)
  const w = useW()
  const [confirm, ask] = useState(false)
  if (!r?.workspace) return null
  const { backups, history } = r.workspace.data
  return (
    <details className="kb-tools kb-project">
      <summary>
        {w('Key binding backups', 'Back-ups van toetsen')} · {backups.length}
      </summary>
      <p>
        {w(
          'Original file and 20 recent copies per configuration, for this game.',
          'Origineel en 20 recente kopieën per configuratie voor dit spel.',
        )}
      </p>
      <div className="kb-line">
        <button className="btn-secondary" onClick={() => task.run(() => api.bindingFolder(r.install_id))}>
          {w('Open backup folder', 'Back-upmap openen')}
        </button>
        {!!history.length && (
          <button
            className="btn-link"
            onClick={() => (confirm ? task.change({ op: 'clear' }, () => ask(false)) : ask(true))}
          >
            {confirm
              ? w('Confirm clearing history only', 'Alleen geschiedenis wissen bevestigen')
              : w('Clear change history', 'Geschiedenis wissen')}
          </button>
        )}
        {confirm && (
          <button className="btn-link" onClick={() => ask(false)}>
            {w('Cancel', 'Annuleren')}
          </button>
        )}
      </div>
      {task.error}
      {backups
        .slice()
        .reverse()
        .map((c) => {
          const a = r.actions.find((a) => a.stable === c.stable)
          return (
            <details key={c.id}>
              <summary>
                {backups.find((v) => v.path === c.path)?.id === c.id ? w('Original · ', 'Origineel · ') : ''}
                {c.label} · {c.before} · {new Date(c.date).toLocaleString()} {c.version}
              </summary>
              <small>{c.path}</small>
              {a?.edit ? (
                <Editor r={r} a={a} backup={c} />
              ) : (
                <small>
                  {w('A compatible setting could not be located.', 'Geen compatibele instelling gevonden.')}
                </small>
              )}
            </details>
          )
        })}
    </details>
  )
}
export function AddBinding({ r, selected }: { r: Report; selected: number | null }) {
  const w = useW()
  const [open, add] = useState(false)
  if (!r.workspace) return null
  return (
    <>
      <button className="btn-primary" disabled={!r.workspace.stamp} onClick={() => add(true)}>
        <Plus size={15} /> {w('Add Binding', 'Toets toevoegen')}
        {selected ? ' · ' + keyLabel(selected) : ''}
      </button>
      {open && <Form r={r} initial={selected ? keyLabel(selected) : ''} close={() => add(false)} />}
    </>
  )
}
export function PageTools({
  r,
  rows,
  available,
  labels,
  review,
  attention,
}: {
  r: Report
  rows: Assignment[]
  available: number[] | null
  labels: Record<string, string[]>
  review: () => void
  attention: boolean
}) {
  const w = useW()
  const [exporting, toggle] = useState(false)
  const [searching, find] = useState(false)
  const [discovery, showDiscovery] = useState<ConfigInspection | 'plugins' | null>(null)
  const [repo, pick] = useState('')
  const [format, choose] = useState('html')
  const [current, view] = useState(false)
  const [saved, done] = useState(false)
  const task = useWork(r)
  if (!r.workspace) return null
  const { data, missing, stamp } = r.workspace
  const repos = r.workspace.owners.filter((o) => /^https:\/\/(github\.com|git\.gtahub\.st)\//i.test(o.id))
  const count = missing.length + r.actions.filter((a) => a.issue).length
  return (
    <div className="kb-tools kb-page-tools">
      {discovery && <Form r={r} inspection={discovery === 'plugins' ? undefined : discovery} plugins={discovery === 'plugins'} close={() => showDiscovery(null)} />}
      {!exporting && task.error}
      <div className="kb-line">
        <button className="btn-secondary" disabled={!stamp || task.busy}
          onClick={() => task.run(async () => showDiscovery(await api.inspectBindingConfig(r)))}>
          <FileSearch size={15} />{w('Inspect config', 'Configuratie bekijken')}
        </button>
        {!!r.hints?.length && <button className="btn-secondary" disabled={!stamp} onClick={() => showDiscovery('plugins')}>
          {w('Plugin hints', 'Pluginhints')} · {r.hints.length}
        </button>}
        <button
          className="btn-secondary"
          disabled={!stamp}
          onClick={() => {
            toggle(true)
            done(false)
          }}
        >
          <Download size={15} />
          {w('Export bindings', 'Toetsen exporteren')}
        </button>
        {!!repos.length && (
          <button className="btn-secondary" aria-expanded={searching} onClick={() => find(!searching)}>
            <BookOpen size={15} />
            {w('Find shortcuts', 'Sneltoetsen vinden')}
          </button>
        )}
        {saved && <small role="status">{w('Export saved', 'Export opgeslagen')}</small>}
        {!!count && (
          <button className="btn-link kb-warning" onClick={review}>
            {count} · {w('Needs review', 'Te controleren')} →
          </button>
        )}
      </div>
      {searching && (
        <div className="kb-line">
          <select
            aria-label={w('Installed repository', 'Geïnstalleerde repository')}
            value={repo}
            onChange={(e) => pick(e.target.value)}
          >
            <option value="">{w('Select an installed project…', 'Kies een geïnstalleerd project…')}</option>
            {repos.map((o) => (
              <option value={o.id} key={o.id}>
                {o.label} · {o.id.split('/').slice(-2).join('/')}
              </option>
            ))}
          </select>
          {repos.some((o) => o.id === repo) && <SearchButton project={repo} r={r} />}
        </div>
      )}
      {attention &&
        missing.map((id) => (
          <div key={id} className="kb-note">
            {data.preferred[id].label} · {data.preferred[id].name} · {data.preferred[id].after}
            <small>{w('Binding could no longer be located', 'Toets niet meer gevonden')}</small>
          </div>
        ))}

      {exporting && (
        <Dialog
          open
          title={w('Export bindings', 'Toetsen exporteren')}
          onClose={() => toggle(false)}
          actions={
            <>
              <button className="btn-secondary" onClick={() => toggle(false)}>
                {w('Cancel', 'Annuleren')}
              </button>
              <button
                className="btn-primary"
                disabled={task.busy}
                onClick={() =>
                  task.run(async () => {
                    if (
                      await api.exportBindings(r, {
                        format,
                        current,
                        ids: available ? [] : rows.map((a) => a.id),
                        available,
                        labels,
                      })
                    ) {
                      done(true)
                      toggle(false)
                    }
                  })
                }
              >
                {w('Save as…', 'Opslaan als…')}
              </button>
            </>
          }
        >
          <div className="kb-tools">
            <select
              aria-label={w('Format', 'Formaat')}
              value={format}
              onChange={(e) => {
                choose(e.target.value)
                view(e.target.value === 'csv')
              }}
            >
              <option value="html">HTML · {w('Printable reference', 'Afdrukbaar overzicht')}</option>
              <option value="csv">CSV · Spreadsheet</option>
              <option value="json">JSON · {w('Full backup', 'Volledige back-up')}</option>
            </select>
            {format === 'json' ? (
              <small>
                {w(
                  'All observations and preferences, including archived records.',
                  'Alle waarnemingen en voorkeuren, inclusief archief.',
                )}
              </small>
            ) : (
              <select
                aria-label={w('Scope', 'Bereik')}
                value={String(current)}
                onChange={(e) => view(e.target.value === 'true')}
              >
                <option value="false">{w('All active', 'Alle actieve')}</option>
                <option value="true">{w('Current view', 'Huidige weergave')}</option>
              </select>
            )}
            <small>
              {w('Game', 'Spel')} · {r.install_id} ·{' '}
              {format === 'json'
                ? data.entries.length + Object.keys(data.preferred).length + r.actions.length
                : current
                  ? (available?.length ?? rows.length)
                  : r.actions.filter((a) => a.active).length}{' '}
              {w('records', 'items')}
            </small>
            {task.error}
          </div>
        </Dialog>
      )}
    </div>
  )
}
