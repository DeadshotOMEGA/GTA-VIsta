import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useQueryClient } from '@tanstack/react-query'
import { Copy, Download, ListPlus, Pencil, Share2, Trash2, Upload } from 'lucide-react'
import { api, sourceDisplay, toUiError, type ImportPreview, type SharedSource } from '../api'
import { Loading } from './Visuals'
import { Dialog } from './Dialog'
import { ErrorBox } from './ErrorBox'
import { keys, useInstalled, useModLists, useRefresh } from '../hooks/data'
import { listLink } from '../links'
import { useFlow } from '../flow/context'

type Open =
  | { kind: 'none' }
  | { kind: 'new' }
  | { kind: 'rename'; name: string }
  | { kind: 'share'; name: string; code: string }
  | { kind: 'import' }

const sourceLabel = (s: SharedSource) =>
  s === 'official' ? 'GTA VIsta' : 'registry' in s ? sourceDisplay(s.registry.url) : `github.com/${s.github.repo}`

/** Lists belong to an installation. A switch applies the saved set of enabled mods. */
export function ModLists({ importText, onImportShown }: { importText?: string | null; onImportShown?: () => void } = {}) {
  const { t } = useTranslation()
  const flow = useFlow()
  const lists = useModLists()
  const installed = useInstalled()
  const refresh = useRefresh()
  const qc = useQueryClient()
  const [open, setOpen] = useState<Open>({ kind: 'none' })
  const [name, setName] = useState('')
  if (lists.isError) return <ErrorBox error={toUiError(lists.error)} action={() => void lists.refetch()} />
  if (!lists.data) return <Loading label={t('common.loading')} />
  const { active } = lists.data
  const names = lists.data.lists.map((l) => l.name)
  const entries = lists.data.lists.find((l) => l.name === active)?.mods ?? []
  const close = () => setOpen({ kind: 'none' })
  const after = () => {
    refresh({ catalog: true })
    void qc.invalidateQueries({ queryKey: keys.sources })
  }

  const switchTo = (n: string) =>
    flow.run(t('lists.switching', { name: n }), async () => {
      await api.switchList(n)
      after()
    })

  return (
    <section aria-label={t('lists.title')}>
      <div className="lists-bar">
        <label className="lists-pick">
          <span className="eyebrow">{t('lists.title')}</span>
          <select className="select" value={active} onChange={(e) => switchTo(e.target.value)}>
            {names.map((n) => (
              <option key={n} value={n}>
                {n}
              </option>
            ))}
          </select>
        </label>
        <div className="row wrap">
          <button type="button" className="btn-secondary small" onClick={() => (setName(''), setOpen({ kind: 'new' }))}>
            <ListPlus size={15} />
            {t('lists.new')}
          </button>
          <button type="button" className="btn-secondary small" onClick={() => (setName(active), setOpen({ kind: 'rename', name: active }))}>
            <Pencil size={15} />
            {t('lists.rename')}
          </button>
          <button
            type="button"
            className="btn-secondary small"
            onClick={() =>
              void api
                .exportList(active)
                .then((code) => setOpen({ kind: 'share', name: active, code }))
                .catch((e) => flow.run('', () => Promise.reject(e)))
            }
          >
            <Share2 size={15} />
            {t('lists.share')}
          </button>
          <button type="button" className="btn-secondary small" onClick={() => setOpen({ kind: 'import' })}>
            <Upload size={15} />
            {t('lists.import')}
          </button>
          {names.length > 1 && (
            <button
              type="button"
              className="btn-ghost small danger"
              title={t('lists.deleteHelp')}
              onClick={() => {
                const other = names.find((n) => n !== active)!
                flow.run(t('common.loading'), async () => {
                  await api.switchList(other)
                  await api.deleteList(active)
                  after()
                })
              }}
            >
              <Trash2 size={15} />
              {t('lists.delete')}
            </button>
          )}
        </div>
        <p className="muted small lists-help">{t('lists.help')}</p>
      </div>
      <div className="panel">
        <h2>{active} <span className="muted">({entries.length})</span></h2>
        {entries.length === 0 ? (
          <p>{t('lists.noEnabled')}</p>
        ) : (
          <ul className="list-members">
            {entries.map((key) => {
              const mod = installed.data?.state.mods[key]
              return <li key={key}>{mod?.name ?? key} <span>{mod?.version}</span></li>
            })}
          </ul>
        )}
      </div>

      {(open.kind === 'new' || open.kind === 'rename') && (
        <Dialog
          open
          title={open.kind === 'new' ? t('lists.newTitle') : t('lists.renameTitle')}
          onClose={close}
          actions={
            <>
              <button type="button" className="btn-ghost" onClick={close}>
                {t('common.cancel')}
              </button>
              <button
                type="button"
                className="btn-primary"
                disabled={!name.trim()}
                onClick={() => {
                  const n = name.trim()
                  close()
                  flow.run(t('common.loading'), async () => {
                    if (open.kind === 'rename') await api.renameList(open.name, n)
                    else {
                      await api.saveList(n)
                      await api.switchList(n)
                    }
                    after()
                  })
                }}
              >
                {open.kind === 'new' ? t('lists.create') : t('common.save')}
              </button>
            </>
          }
        >
          {open.kind === 'new' && <p>{t('lists.newText')}</p>}
          <input className="search wide" autoFocus value={name} maxLength={60} onChange={(e) => setName(e.target.value)} placeholder={t('lists.namePlaceholder')} />
        </Dialog>
      )}

      {open.kind === 'share' && (
        <Dialog
          open
          title={t('lists.shareTitle', { name: open.name })}
          onClose={close}
          actions={
            <>
              <button type="button" className="btn-ghost" onClick={close}>
                {t('common.close')}
              </button>
              <button type="button" className="btn-primary" onClick={() => void navigator.clipboard.writeText(open.code)}>
                <Copy size={16} />
                {t('lists.copy')}
              </button>
            </>
          }
        >
          <p>{t('lists.shareText')}</p>
          <textarea className="search wide code" readOnly rows={4} value={open.code} onFocus={(e) => e.currentTarget.select()} />
          <p className="muted small">{t('lists.shareLinkText')}</p>
          <div className="row">
            <input className="search wide" readOnly value={listLink(open.code)} onFocus={(e) => e.currentTarget.select()} />
            <button type="button" className="btn-secondary small" onClick={() => void navigator.clipboard.writeText(listLink(open.code))}>
              <Copy size={15} />
              {t('lists.copyLink')}
            </button>
          </div>
        </Dialog>
      )}

      {(open.kind === 'import' || !!importText) && (
        <ImportDialog
          key={importText ?? 'manual'}
          initial={importText ?? ''}
          onClose={() => {
            onImportShown?.()
            close()
          }}
          onDone={after}
        />
      )}
    </section>
  )
}

function ImportDialog({ initial = '', onClose, onDone }: { initial?: string; onClose: () => void; onDone: () => void }) {
  const { t } = useTranslation()
  const flow = useFlow()
  const [text, setText] = useState(initial)
  const [preview, setPreview] = useState<ImportPreview | null>(null)
  const [error, setError] = useState<unknown>(null)
  const lists = useModLists()

  const check = (value = text) => {
    setError(null)
    api.importPreview(value).then(setPreview, setError)
  }
  // Opened from a link: show what it holds straight away (installing still needs a click).
  useEffect(() => {
    if (initial) api.importPreview(initial).then(setPreview, setError)
  }, [initial])

  const go = (p: ImportPreview) => {
    onClose()
    flow.run(t('lists.importing', { name: p.list.name }), async () => {
      let cur = p
      // Lists and repos the player does not have yet (they agreed below).
      for (const s of p.missing_sources) {
        if (s === 'official') continue
        if ('registry' in s) await api.addSource(s.registry.url, s.registry.public_key)
        else await api.addSource(`https://github.com/${s.github.repo}`)
      }
      if (p.missing_sources.length) {
        await api.catalog()
        cur = await api.importPreview(text)
      }
      for (const item of cur.items.filter((i) => i.status === 'install' && i.key)) {
        // Only install the version the player confirmed in the shared list.
        const plan = await api.planInstall(item.key!, item.version || undefined)
        if (plan.blocked) throw new Error(plan.blocked)
        await api.apply(
          plan.steps,
          plan.conflicts.map((c) => c.other_key),
        )
      }
      const keysOn = cur.items.filter((i) => i.key && (i.status === 'install' || i.status === 'installed')).map((i) => i.key!)
      const taken = new Set(lists.data?.lists.map((l) => l.name) ?? [])
      let name = cur.list.name
      for (let n = 2; taken.has(name); n++) name = `${cur.list.name} (${n})`
      await api.saveList(name, keysOn)
      await api.switchList(name)
      onDone()
    })
  }

  const counts = (p: ImportPreview) => ({
    install: p.items.filter((i) => i.status === 'install' || i.status === 'needs_source').length,
    have: p.items.filter((i) => i.status === 'installed').length,
  })

  return (
    <Dialog
      open
      title={t('lists.importTitle')}
      onClose={onClose}
      actions={
        <>
          <button type="button" className="btn-ghost" onClick={onClose}>
            {t('common.cancel')}
          </button>
          {preview ? (
            <button type="button" className="btn-primary" onClick={() => go(preview)}>
              <Download size={16} />
              {counts(preview).install
                ? t('lists.installAndSwitch', { count: counts(preview).install })
                : t('lists.switchNow')}
            </button>
          ) : (
            <button type="button" className="btn-primary" disabled={!text.trim()} onClick={() => check()}>
              {t('lists.check')}
            </button>
          )}
        </>
      }
    >
      {!preview ? (
        <>
          <p>{t('lists.importText')}</p>
          <textarea className="search wide code" rows={4} autoFocus value={text} onChange={(e) => setText(e.target.value)} placeholder="GTAVISTA-LIST:…" />
          {error != null && <ErrorBox error={toUiError(error)} compact />}
        </>
      ) : (
        <>
          <p>
            <strong>{preview.list.name}</strong> · {t('lists.counts', counts(preview))}
          </p>
          <ul className="import-list">
            {preview.items.map((i) => (
              <li key={`${i.id}-${sourceLabel(i.source)}`}>
                <span>
                  {i.name || i.id} <span className="muted small">{i.version}</span>
                </span>
                <span className={`badge ${i.status === 'not_found' ? 'broken' : i.status === 'installed' ? 'works' : 'untested'}`}>
                  {t(`lists.status.${i.status}`)}
                </span>
              </li>
            ))}
          </ul>
          {preview.missing_sources.some((s) => s !== 'official') && (
            <div className="trust-state warn">
              <p>
                {t('lists.newSources')}
                <br />
                {preview.missing_sources.map((s) => (
                  <code key={sourceLabel(s)} className="block">
                    {sourceLabel(s)}
                  </code>
                ))}
              </p>
            </div>
          )}
        </>
      )}
    </Dialog>
  )
}
