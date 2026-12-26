import { useEffect, useMemo, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import {
  AlertCircle,
  CheckCheck,
  ChevronRight,
  Circle,
  CircleDashed,
  CircleSlash,
  Diamond,
  FileText,
  Keyboard,
  Layers,
  RefreshCw,
  Split,
  TriangleAlert,
  X,
} from 'lucide-react'
import { api, toUiError } from '../api'
import { DrawerFrame, type Selection } from '../components/ProjectDrawer'
import { useAppearances } from '../hooks/appearance'
import { useCatalog, useRepositories, type useBindings } from '../hooks/data'
import { useInstallation } from '../hooks/useInstallation'
import { canonicalProject } from '../manage'
import { PageTools, BindingTools, AddBinding } from '../components/BindingTools'
import {
  claims,
  capability,
  filters,
  allKeys,
  keyGroup,
  keyLabel,
  keyboardGroups,
  keyboardGroupNames,
  type KeyboardGroup,
  selectBindings,
  status,
  type Assignment,
  type KeyFilter,
  type BindingReport,
} from '../keyBindings'
import '../styles/keyBindings.css'

type Scan = ReturnType<typeof useBindings>
const icons = {
  conflict: AlertCircle,
  possible: TriangleAlert,
  reviewed: CheckCheck,
  contextual: Split,
  inactive: CircleSlash,
  free: Circle,
  incomplete: CircleDashed,
  system: Layers,
  mod: Diamond,
}

function useLabels() {
  const { t, i18n } = useTranslation()
  const mods = useCatalog().data?.mods
  const appearances = useAppearances().data
  const links = useRepositories().data
  const names = useMemo(() => {
    const map = new Map<string, string | undefined>()
    for (const { key, entry } of mods ?? []) {
      const id = canonicalProject(entry.homepage ?? '', links)
      const name = appearances?.[key]?.name || entry.name
      map.set(key, name)
      if (id) map.set(id, map.has(id) ? undefined : name)
    }
    return map
  }, [mods, appearances, links])
  const project = (a: Assignment) =>
    a.project
      ? names.get(canonicalProject(a.project, links) ?? a.project) ||
        a.project.split('/').filter(Boolean).pop() ||
        a.provider
      : a.provider
  const action = (a: Assignment) => {
    const field = 'bindings.names.' + a.name
    return i18n.exists(field) ? t(field) : a.name.replace(/[_-]+/g, ' ')
  }
  return { t, project, action }
}

function Badge({ report, item }: { report: BindingReport; item: Assignment }) {
  const { t } = useTranslation()
  const state = status(report, item.key, item)
  const Icon = icons[state]
  return (
    <span className="kb-badge" data-tone={state}>
      <Icon size={14} />
      {t('bindings.' + state)}
    </span>
  )
}

function Coverage({ report: r }: { report: BindingReport }) {
  const { t, i18n } = useTranslation()
  const stamp = new Date(r.scanned_at).toLocaleTimeString(i18n.language, {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  })
  return (
    <details className="kb-coverage">
      <summary>
        <ChevronRight size={15} />
        {t('bindings.local')} · {stamp} · {t('bindings.checked', { count: r.checked })}
        <span>{t('bindings.coverage')}</span>
      </summary>
      <p>{t('bindings.scope')}</p>
      <p>{t('bindings.summary', { visited: r.visited, bytes: Math.ceil(r.bytes / 1024), skipped: r.skipped })}</p>
      {Object.entries(r.warnings)
        .filter(([k]) => k !== 'storage')
        .map(([k, n]) => (
          <div className="kb-warning" key={k}>
            {t('bindings.' + k)} ({n})
          </div>
        ))}
      {r.uncertain.length > 0 && (
        <>
          <h3>{t('bindings.unresolved')}</h3>
          {r.uncertain.map((p) => (
            <code key={p}>{p}</code>
          ))}
        </>
      )}
      {r.unknown.length > 0 && (
        <>
          <h3>
            {t('bindings.unknown')} ({r.unknown.length})
          </h3>
          <p>{t('bindings.unknownHelp')}</p>
          {r.unknown.map((p) => (
            <code key={p}>{p}</code>
          ))}
        </>
      )}
    </details>
  )
}

// Keep the full, unambiguous name in the accessible label and tooltip.
const keyCaps: Record<string, string> = {
  Semicolon: ';', Equal: '=', Comma: ',', Minus: '-', Period: '.', Slash: '/', Backquote: '`',
  BracketLeft: '[', Backslash: '\\', BracketRight: ']', Quote: "'", IntlBackslash: 'Intl \\',
  Backspace: 'Bksp', PageUp: 'PgUp', PageDown: 'PgDn', PrintScreen: 'PrtSc',
  CapsLock: 'Caps', ScrollLock: 'ScrLk', NumLock: 'Num', Escape: 'Esc',
  NumpadMultiply: '*', NumpadAdd: '+', NumpadSubtract: '-', NumpadDivide: '/',
  NumpadSeparator: 'Sep', NumpadDecimal: 'Dec', NumpadEnter: 'Enter',
}

export function KeyBindings({
  scan,
  query,
  onOpen,
  onClear,
}: {
  scan: Scan
  query: string
  onOpen: (id: string) => void
  onClear: () => void
}) {
  const { t, project, action } = useLabels()
  const [selected, select] = useState<number | null>(null)
  const [group, chooseGroup] = useState<KeyboardGroup>('keys')
  const visibleKeys = keyboardGroups[group]
  const [filter, filterBy] = useState<KeyFilter>('all')
  const [inactive, include] = useState(false)
  const clear = () => {
    select(null)
    chooseGroup('keys')
    filterBy('all')
    include(false)
    onClear()
  }
  const r = scan.data
  const last = useRef<{ stable?: string; key: number } | undefined>(undefined)
  useEffect(() => {
    const old = last.current
    if (!r || !old?.stable) return
    const next = r.actions.find((a) => a.stable === old.stable)
    if (next && next.key !== old.key) {
      select((k) => (k === old.key ? next.key : k))
      if (selected === old.key) chooseGroup(keyGroup(next.key))
      filterBy('all')
      last.current = undefined
    }
  }, [r, selected])
  const { rows, available } = r
    ? selectBindings(r, filter, selected, query, inactive, project, action, visibleKeys)
    : { rows: [], available: [] }
  const retry = scan.error || (r && (!r.complete || r.warnings.storage))
  const free = filter === 'available' || (filter === 'all' && selected && !rows.length && available.length > 0)
  return (
    <div className="page kb-page">
      <div className="kb-head">
        <h1>{t('nav.bindings')}</h1>
        {r && r.unresolved > 0 && <span className="kb-warning">{t('bindings.badge', { count: r.unresolved })}</span>}
        {r && <AddBinding key={r.install_id} r={r} selected={selected} />}
        <button className="btn-ghost" type="button" disabled={scan.busy} onClick={scan.rescan}>
          <RefreshCw size={15} />
          {t(retry ? 'bindings.retry' : 'bindings.rescan')}
        </button>
      </div>
      {scan.error ? (
        <p className="banner warn" role="alert">
          {t('bindings.failed')}
        </p>
      ) : !r ? (
        <p role="status">{t('bindings.working')}</p>
      ) : (
        <>
          <PageTools
            key={r.install_id}
            r={r}
            rows={rows}
            available={free ? available : null}
            labels={Object.fromEntries(r.actions.map((a) => [a.id, [project(a), action(a)]]))}
            attention={filter === 'attention'}
            review={() => {
              clear()
              filterBy('attention')
            }}
          />
          <Coverage report={r} />
          {!r.complete && (
            <div className="banner warn" role="alert">
              <strong>{t('bindings.limited')}</strong>
              {t('bindings.partial')}
            </div>
          )}
          {!!r.warnings.storage && (
            <div className="banner warn" role="alert">
              {t('bindings.storage')}
            </div>
          )}
          <section className="kb-board" aria-label={t('nav.bindings')}>
            <div className="kb-section">
              <Keyboard size={19} />
              <h2>{t('bindings.' + group)}</h2>
              <span>{t('bindings.rowCount', { count: r.actions.filter((a) => inactive || a.active).length })}</span>
            </div>
            <div className="kb-filters kb-key-groups" aria-label={t('bindings.keyGroup')}>
              {keyboardGroupNames.map((name) => (
                <button type="button" key={name} aria-pressed={group === name} onClick={() => {
                  chooseGroup(name)
                  select(null)
                }}>
                  {t('bindings.' + name)}
                </button>
              ))}
            </div>
            <div className="kb-keys">
              {Array.from({ length: Math.ceil(visibleKeys.length / 4) }, (_, i) => i * 4).map((start) => (
                <div className="kb-group" key={start}>
                  {visibleKeys.slice(start, start + 4).map((k) => {
                    const count = r.actions.filter((a) => claims(a, k) && (a.active || inactive)).length
                    const state = status(r, k)
                    const Icon = icons[state]
                    const label = [keyLabel(k), t('bindings.rowCount', { count }), t('bindings.' + state)].join(' · ')
                    return (
                      <button
                        type="button"
                        data-tone={state}
                        key={k}
                        aria-label={label}
                        title={label}
                        onClick={() => select(k === selected ? null : k)}
                        aria-pressed={k === selected}
                      >
                        <strong>{keyCaps[keyLabel(k)] ?? keyLabel(k).replace(/^Numpad/, '')}</strong>
                        <span>
                          <Icon size={14} />
                          {count}
                        </span>
                      </button>
                    )
                  })}
                </div>
              ))}
            </div>
            <div className="kb-legend" aria-label={t('bindings.legend')}>
              {Object.entries(icons)
                .filter(([s]) => visibleKeys.some((k) => status(r, k) === s))
                .reverse()
                .map(([s, Icon]) => (
                  <span key={s} data-tone={s}>
                    <Icon size={14} />
                    {t('bindings.' + s)}
                  </span>
                ))}
            </div>
          </section>
          <div className="kb-filters">
            {filters.map((f) => (
              <button
                key={f}
                type="button"
                aria-pressed={filter === f}
                disabled={!r.complete && f === 'available'}
                onClick={() => filterBy(f)}
              >
                {t('bindings.' + f)}
              </button>
            ))}
            <label>
              <input type="checkbox" checked={inactive} onChange={(e) => include(e.target.checked)} />
              {t('bindings.include')}
            </label>
          </div>
          <div className="kb-summary">
            <strong>
              {selected ? keyLabel(selected) + ' · ' : ''}
              {free
                ? t('bindings.keyCount', { count: available.length })
                : t('bindings.rowCount', { count: rows.length }) +
                  ' · ' +
                  t('bindings.keyCount', { count: allKeys.filter((k) => rows.some((a) => claims(a, k))).length })}
            </strong>
            {(query || selected || filter !== 'all' || inactive || group !== 'keys') && (
              <button className="btn-link" type="button" onClick={clear}>
                <X size={14} />
                {t('bindings.clear')}
              </button>
            )}
          </div>
          {free && r.complete && !!available.length ? (
            <div className="kb-free">
              {available.map((k) => (
                <kbd key={k}>{keyLabel(k)}</kbd>
              ))}
              <p>{t('bindings.freeHelp')}</p>
            </div>
          ) : rows.length ? (
            <div className="kb-list">
              <div className="kb-row kb-columns">
                {['key', 'project', 'action', 'source', 'status'].map((s) => (
                  <span key={s}>{t('bindings.' + s)}</span>
                ))}
              </div>
              {rows.map((a) => (
                <button
                  type="button"
                  className="kb-row"
                  key={a.id}
                  onClick={() => {
                    last.current = { stable: a.stable, key: a.key }
                    onOpen(a.stable ?? a.id)
                  }}
                >
                  <kbd>
                    {a.chord}
                    {a.alternate ? ' / ' + a.alternate : ''}
                  </kbd>
                  <span>
                    <strong>{a.loader === 'manual' && !a.provider ? t('bindings.unlinked') : project(a)}</strong>
                    <small>
                      {!a.project && !a.system
                        ? t('bindings.unlinked')
                        : a.provider !== project(a)
                          ? a.provider
                          : a.loader.toUpperCase()}
                    </small>
                  </span>
                  <span>
                    {action(a)}
                    {a.issue && <small className="kb-warning">{t('bindings.attention')}</small>}
                  </span>
                  <span>
                    {t('bindings.' + a.evidence[0].source)}
                    <small>{t('bindings.' + capability(a))}</small>
                  </span>
                  <Badge report={r} item={a} />
                  <ChevronRight size={16} />
                </button>
              ))}
            </div>
          ) : (
            <p className="kb-empty">{t(r.actions.length ? 'bindings.noMatches' : 'bindings.empty')}</p>
          )}
        </>
      )}
    </div>
  )
}

export function BindingDrawer({
  scan,
  selection,
  onOpen,
  ...drawer
}: {
  scan: Scan
  selection: Selection
  onOpen: (id: string) => void
  onClose: () => void
  wide: boolean
  overlay: boolean
  onResize: () => void
}) {
  const { t, project, action } = useLabels()
  const { locked } = useInstallation()
  const client = useQueryClient()
  const r = scan.data
  const item = r?.actions.find((a) => a.id === selection.key || a.stable === selection.key)
  const review = useMutation({
    mutationFn: async ({ id, reviewed }: { id: string; reviewed: boolean }) => {
      const result = await api.reviewBinding(r!.install_id, r!.revision, id, reviewed ? 'reopen' : 'keep')
      if (
        result.install_id !== r!.install_id ||
        result.revision !== r!.revision ||
        result.fingerprint !== r!.fingerprint
      )
        throw new Error('stale')
      client.setQueryData(scan.queryKey, result)
    },
  })
  if (!r || !item) return null
  const problem = review.error ? toUiError(review.error).detail : ''
  const groups = r.groups.filter((g) => g.participants.includes(item.id))
  const related = allKeys.filter((k) => claims(item, k))
  const same = r.actions.filter((a) => related.some((k) => claims(a, k)) && (a.active || a === item))
  const reason =
    problem.includes('tracking') || locked
      ? 'tracking'
      : problem.includes('storage') || r.warnings.storage
        ? 'storage'
        : 'stale'
  return (
    <DrawerFrame {...drawer} selection={selection} title={t('bindings.details')}>
      <div className="kb-detail">
        <div className="kb-section">
          <kbd>
            {item.chord}
            {item.alternate ? ' / ' + item.alternate : ''}
          </kbd>
          <Badge report={r} item={item} />
        </div>
        <div>
          <h2>{action(item)}</h2>
          <p>
            {project(item)} · {item.provider === project(item) ? item.loader.toUpperCase() : item.provider}
          </p>
        </div>
        <BindingTools r={r} a={item} defer={drawer.onClose}>
          {groups.map((g) => (
            <section className="kb-review" key={g.id} data-tone={g.reviewed ? 'reviewed' : g.kind}>
              <strong>
                {keyLabel(g.key)} · {t('bindings.' + g.kind)}
                {g.reviewed && ' · ' + t('bindings.reviewed')}
              </strong>
              <p>{t('bindings.reason.' + g.reason)}</p>
              {groups.length > 1 && (
                <p>
                  {same
                    .filter((a) => g.participants.includes(a.id))
                    .map((a) => project(a) + ' · ' + a.chord)
                    .join(', ')}
                </p>
              )}
              {g.kind !== 'contextual' && (
                <>
                  <button
                    type="button"
                    className="btn-ghost"
                    disabled={locked || !r.complete || !!r.warnings.storage || review.isPending || scan.busy}
                    onClick={() => review.mutate(g)}
                  >
                    <CheckCheck size={15} />
                    {t(
                      g.reviewed ? 'bindings.reopen' : g.participants.length > 2 ? 'bindings.allKeep' : 'bindings.keep',
                    )}
                  </button>
                  <small>{t('bindings.reviewHelp')}</small>
                </>
              )}
            </section>
          ))}
          {(!r.complete || locked || review.error || !!r.warnings.storage) && (
            <div className="kb-warning" role="alert">
              {t(!r.complete ? 'bindings.partial' : 'bindings.' + reason)}
              {!locked && (
                <button
                  type="button"
                  className="btn-link"
                  onClick={() => {
                    review.reset()
                    scan.rescan()
                  }}
                >
                  {t('bindings.retry')}
                </button>
              )}
            </div>
          )}
          <section>
            <h3>{t('bindings.other', { key: related.map(keyLabel).join(' / ') })}</h3>
            {same.map((a) => (
              <button
                className="kb-peer"
                type="button"
                key={a.id}
                aria-current={a === item}
                onClick={() => onOpen(a.stable ?? a.id)}
              >
                <span>
                  <strong>{project(a)}</strong>
                  <small>
                    {a.chord}
                    {a.alternate ? ' / ' + a.alternate : ''} · {action(a)}
                  </small>
                </span>
                <ChevronRight size={16} />
              </button>
            ))}
          </section>
          <details open>
            <summary>
              {t('bindings.source')} · {t('bindings.' + item.confidence)}
            </summary>
            <p>
              {t('bindings.context')} · {t('bindings.' + (item.context === 'unknown' ? 'conditional' : item.context))} ·{' '}
              {item.loader.toUpperCase()}
            </p>
            {item.default && (
              <p>
                {t('bindings.defaultValue')} · {item.default}
              </p>
            )}
            {item.name === 'viseMenu' && <p>{t('bindings.reason.viseMenu')}</p>}
            {item.confidence === 'uncertain' && <p>{t('bindings.reason.uncertainOwner')}</p>}
            {item.evidence.map((e, i) => (
              <div className="kb-evidence" key={i}>
                <strong>
                  <FileText size={15} />
                  {t('bindings.' + e.source)} {e.version}
                </strong>
                <code>
                  {e.path} · {e.selector} → {e.value}
                </code>
                <p>{t('bindings.reason.' + e.reason)}</p>
              </div>
            ))}
          </details>
        </BindingTools>
        {!item.edit && (
          <section>
            <h3>{t(item.configurable ? 'bindings.configure' : 'bindings.readonly')}</h3>
            <p>{t(item.loader === 'application'
              ? 'bindings.lootgoblinHelp'
              : item.configurable ? 'bindings.configHelp' : 'bindings.fixedHelp')}</p>
          </section>
        )}
      </div>
    </DrawerFrame>
  )
}
