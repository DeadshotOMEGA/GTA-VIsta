import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { api, toUiError, type Boot, type SourceView, type UiError } from '../api'
import wordmark from '../assets/brand/wordmark.png'
import { ErrorBox } from '../components/ErrorBox'
import { Toggle } from '../components/Toggle'
import { Dialog } from '../components/Dialog'
import { keys } from '../hooks/data'
import { setLanguage, resolveLanguage } from '../i18n'

function bytes(n: number, lang: string): string {
  const units = ['B', 'KB', 'MB', 'GB']
  let i = 0
  let v = n
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024
    i++
  }
  return `${v.toLocaleString(lang, { maximumFractionDigits: i ? 1 : 0 })} ${units[i]}`
}

export function Settings({ boot, onAddGame }: { boot: Boot; onAddGame: () => void }) {
  const { t, i18n } = useTranslation()
  const qc = useQueryClient()
  const setBoot = (b: Boot) => {
    qc.setQueryData(keys.boot, b)
    void qc.invalidateQueries({ queryKey: keys.installed })
    void qc.invalidateQueries({ queryKey: keys.catalog })
  }
  const [error, setError] = useState<UiError | null>(null)
  const [confirmRemove, setConfirmRemove] = useState<string | null>(null)
  const guard = async (f: () => Promise<void>) => {
    setError(null)
    try {
      await f()
    } catch (e) {
      setError(toUiError(e))
    }
  }

  return (
    <div className="page settings">
      <h1>{t('settings.title')}</h1>
      {error && <ErrorBox error={error} compact />}

      <section className="panel">
        <h2>{t('settings.games')}</h2>
        <ul className="mod-list">
          {boot.installs.map((i) => (
            <li key={i.id} className="mod-row">
              <div className="mod-row-main static">
                <strong>{i.label}</strong>
                <span className="path">{i.exe}</span>
              </div>
              {boot.active === i.id ? (
                <span className="badge works">{t('settings.active')}</span>
              ) : (
                <button type="button" className="btn-secondary small" onClick={() => void guard(async () => setBoot(await api.setActive(i.id)))}>
                  {t('settings.use')}
                </button>
              )}
              <button type="button" className="btn-link danger" onClick={() => setConfirmRemove(i.id)}>
                {t('settings.removeGame')}
              </button>
            </li>
          ))}
        </ul>
        <button type="button" className="btn-secondary" onClick={onAddGame}>
          + {t('settings.addGame')}
        </button>
        <Dialog
          open={!!confirmRemove}
          title={t('settings.removeGame')}
          onClose={() => setConfirmRemove(null)}
          actions={
            <>
              <button type="button" className="btn-secondary" onClick={() => setConfirmRemove(null)}>
                {t('common.cancel')}
              </button>
              <button
                type="button"
                className="btn-primary"
                onClick={() => {
                  const id = confirmRemove
                  setConfirmRemove(null)
                  if (id) void guard(async () => setBoot(await api.removeInstall(id)))
                }}
              >
                {t('common.remove')}
              </button>
            </>
          }
        >
          <p>{t('settings.removeGameConfirm', { name: boot.installs.find((i) => i.id === confirmRemove)?.label ?? '' })}</p>
        </Dialog>
      </section>

      <section className="panel">
        <h2>{t('settings.appearance')}</h2>
        <div className="two-col">
        <label>
          <span>{t('settings.language')}</span>
          <select
            className="select"
            value={boot.language ?? ''}
            onChange={(e) =>
              void guard(async () => {
                const v = e.target.value || null
                setLanguage(resolveLanguage(v))
                setBoot(await api.setPrefs({ language: v }))
              })
            }
          >
            <option value="">{t('settings.languageSystem')}</option>
            <option value="nl">Nederlands</option>
            <option value="en">English</option>
          </select>
        </label>
        <label>
          <span>{t('settings.theme')}</span>
          <select
            className="select"
            value={boot.theme === 'light' ? 'light' : 'dark'}
            onChange={(e) =>
              void guard(async () => {
                document.documentElement.dataset.theme = e.target.value
                setBoot(await api.setPrefs({ theme: e.target.value }))
              })
            }
          >
            <option value="dark">{t('settings.dark')}</option>
            <option value="light">{t('settings.light')}</option>
          </select>
        </label>
        </div>
      </section>

      <Sources />
      <Storage lang={i18n.language} />

      <section className="panel">
        <h2>{t('settings.help')}</h2>
        <Diagnostics />
      </section>

      <section className="panel about">
        <h2>{t('settings.about')}</h2>
        <img src={wordmark} alt="GTA VIsta" className="about-logo" />
        <p>GTA VIsta {boot.version}</p>
        <p>{t('settings.openSource')}</p>
        <p className="disclaimer">{t('settings.disclaimer')}</p>
        <button type="button" className="btn-link" onClick={() => void api.openLink('https://github.com/DeadshotOMEGA/GTA-VIsta')}>
          github.com/DeadshotOMEGA/GTA-VIsta ↗
        </button>
      </section>
    </div>
  )
}

export function Sources({ onAdded }: { onAdded?: () => void }) {
  const { t } = useTranslation()
  const qc = useQueryClient()
  const sources = useQuery({ queryKey: keys.sources, queryFn: api.sources })
  const [url, setUrl] = useState('')
  const [key, setKey] = useState('')
  const [error, setError] = useState<UiError | null>(null)
  const [busy, setBusy] = useState(false)
  const set = (s: SourceView[]) => {
    qc.setQueryData(keys.sources, s)
    void qc.invalidateQueries({ queryKey: keys.catalog })
  }
  const isList = url.trim().endsWith('.json')
  const add = async () => {
    setBusy(true)
    setError(null)
    try {
      set(await api.addSource(url, isList ? key : undefined))
      setUrl('')
      setKey('')
      onAdded?.()
    } catch (e) {
      setError(toUiError(e))
    } finally {
      setBusy(false)
    }
  }
  const label = (s: SourceView) =>
    ({ official: t('settings.sourceOfficial'), github: t('settings.sourceGithub'), registry: t('settings.sourceList'), registry_signed: t('settings.sourceListSigned') })[s.kind]

  return (
    <section className={onAdded ? 'source-dialog' : 'panel'}>
      {!onAdded && <h2>{t('settings.sources')}</h2>}
      <p className="muted">{t('settings.sourcesHelp')}</p>
      <ul className="mod-list">
        {!onAdded && (sources.data ?? []).map((s) => (
          <li key={s.id} className={s.enabled ? 'mod-row' : 'mod-row off'}>
            <Toggle
              checked={s.enabled}
              label={s.name}
              disabled={!s.removable}
              onChange={(on) => void api.setSource(s.id, on).then(set).catch((e) => setError(toUiError(e)))}
            />
            <div className="mod-row-main static">
              <strong>{s.name}</strong>
              <span className="muted small">
                {label(s)} · {s.detail}
              </span>
            </div>
            {s.removable && (
              <button type="button" className="btn-link danger" onClick={() => void api.setSource(s.id, null, true).then(set).catch((e) => setError(toUiError(e)))}>
                {t('common.remove')}
              </button>
            )}
          </li>
        ))}
      </ul>
      {sources.isError && <ErrorBox error={toUiError(sources.error)} compact />}
      <form
        className="row add-source"
        onSubmit={(e) => {
          e.preventDefault()
          if (url.trim()) void add()
        }}
      >
        <input type="url" autoFocus={!!onAdded} className="search" placeholder={t('settings.addSourcePlaceholder')} aria-label={t('settings.sources')} value={url} onChange={(e) => setUrl(e.target.value)} />
        {isList && <input className="search" placeholder={t('settings.sourceKey')} aria-label={t('settings.sourceKey')} value={key} onChange={(e) => setKey(e.target.value)} />}
        <button type="submit" className="btn-primary" disabled={busy || !url.trim()}>
          {t('settings.addSource')}
        </button>
      </form>
      {error && <ErrorBox error={error} compact />}
    </section>
  )
}

function Storage({ lang }: { lang: string }) {
  const { t } = useTranslation()
  const qc = useQueryClient()
  const storage = useQuery({ queryKey: keys.storage, queryFn: api.storage })
  return (
    <section className="panel">
      <h2>{t('settings.storage')}</h2>
      <div className="row">
        <span>{t('settings.storageText', { size: bytes(storage.data?.library_bytes ?? 0, lang) })}</span>
        <button type="button" className="btn-secondary small" onClick={() => void api.cleanUp().then((s) => qc.setQueryData(keys.storage, s))}>
          {t('settings.cleanUp')}
        </button>
      </div>
    </section>
  )
}

function Diagnostics() {
  const { t } = useTranslation()
  const [copied, setCopied] = useState(false)
  const copy = async () => {
    const text = await api.diagnostics()
    await navigator.clipboard.writeText(text)
    setCopied(true)
    setTimeout(() => setCopied(false), 2000)
  }
  return (
    <button type="button" className="btn-secondary" onClick={() => void copy()}>
      {copied ? `✓ ${t('common.copied')}` : t('settings.copyDiag')}
    </button>
  )
}
