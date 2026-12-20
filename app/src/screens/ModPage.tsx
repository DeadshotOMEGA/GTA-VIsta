import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link2, ArrowLeft, BookOpen, Download, ExternalLink, History, Play, Puzzle, ShieldAlert, ShieldCheck, Trash2 } from 'lucide-react'
import { api, compareVersions, latestVersion, toUiError, tr } from '../api'
import { buildName, modFit, modStatus, useCatalog, useInstalled, useRefresh } from '../hooks/data'
import { canManageGame } from '../availability'
import { useFlow } from '../flow/context'
import { modLink } from '../links'
import { TrustBadges } from './Discover'
import { Toggle } from '../components/Toggle'
import { Loading, ModArt } from '../components/Visuals'
import { PopularityFacts } from '../components/Popularity'
import { ErrorBox } from '../components/ErrorBox'
import { Extras } from '../components/Extras'

/** Release notes from GitHub are markdown; show them as clean text (never as HTML). */
/** "GitHub" for github.com, otherwise the site's own name (git.gtahub.st). */
function hostLabel(url: string): string {
  try {
    const h = new URL(url).hostname
    return h === 'github.com' ? 'GitHub' : h
  } catch {
    return 'GitHub'
  }
}

function plain(md: string): string {
  return md
    .replace(/\r\n/g, "\n")
    .replace(/!\[[^\]]*\]\([^)]*\)/g, "")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/(\*\*|__|`)/g, "")
    .replace(/^#{1,6}\s+/gm, "")
    .replace(/\n{3,}/g, "\n\n")
    .trim()
}

function date(iso: string | undefined, lang: string): string {
  if (!iso) return ''
  const d = new Date(iso)
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleDateString(lang, { year: 'numeric', month: 'short', day: 'numeric' })
}

export function ModPage({ modKey, onBack, onAddGame }: { modKey: string; onBack: () => void; onAddGame: () => void }) {
  const { t, i18n } = useTranslation()
  const lang = i18n.language
  const catalog = useCatalog()
  const installed = useInstalled()
  const flow = useFlow()
  const refresh = useRefresh()
  const mod = catalog.data?.mods.find((m) => m.key === modKey)
  const [picked, setPicked] = useState<string | null>(null)
  const [big, setBig] = useState<string | null>(null)
  const [copied, setCopied] = useState(false)
  const back = (
    <button type="button" className="back" onClick={onBack}>
      <ArrowLeft size={16} />
      {t('common.back')}
    </button>
  )
  if (catalog.isPending) return <Loading label={t('common.loading')} />
  if (!mod) return (
    <div className="page missing-mod">
      {back}
      {catalog.isError
        ? <ErrorBox error={toUiError(catalog.error)} action={() => void catalog.refetch()} />
        : <p>{t('links.notFound')}</p>}
    </div>
  )

  const e = mod.entry
  const v = latestVersion(e)
  const status = modStatus(mod, installed.data)
  const choices = e.versions.filter((x) => x.available !== false).sort((a, b) => compareVersions(b.version, a.version))
  const chosen = picked ?? choices[0]?.version ?? ''
  const shown = choices.find((c) => c.version === chosen) ?? v
  const canManage = canManageGame(installed)
  const im = canManage ? installed.data?.state.mods[mod.key] : undefined
  const build = buildName(catalog.data, installed.data?.build_id)
  const fit = modFit(mod, installed.data?.build_id)
  const blocked = fit.fit === 'broken' ? t('mod.notForBuild', { build }) : fit.fit === 'impossible' ? t('fit.impossibleHelp', { build }) : null
  const needs = e.requires.map((r) => catalog.data?.mods.find((m) => m.entry.id === r.id)?.entry.name ?? r.id)
  const checked = mod.trust === 'checked' && shown?.reviewed

  return (
    <div className="page mod-page">
      <div className="mod-banner">
        {e.images[0] ? <img src={e.images[0]} alt="" /> : <ModArt name={e.name} />}
        {back}
      </div>
      <header className="mod-head">
        <span className="eyebrow">{e.kind === 'framework' ? t('discover.helper') : e.category[0] ? t(`categories.${e.category[0]}`, { defaultValue: e.category[0] }) : 'Mod'}</span>
        <h1>{e.name}</h1>
        <p className="lead">
          {tr(e.summary, lang)} <span className="muted">· {t('discover.by', { author: e.author })}</span>
        </p>
        <TrustBadges mod={mod} buildId={installed.data?.build_id} build={build} />
        {fit.fit === 'likely' && <p className="fit-note">{t('fit.likelyHelp', { via: fit.via, build })}</p>}
        {fit.fit === 'made_for' && <p className="fit-note">{t('fit.madeForHelp', { builds: fit.builds.join(', '), build })}</p>}
        {build && fit.fit === 'untested' && <p className="fit-note">{t('fit.untestedHelp', { build })}</p>}
        {shown?.installer && !im && <p className="fit-note">{t('mod.installerNote')}</p>}
        {(shown?.launch?.length ?? 0) > 0 && !im && (
          <p className="fit-note">{t('mod.programNote', { programs: shown!.launch!.map((l) => tr(l.label, lang)).join(', ') })}</p>
        )}
        {im && installed.data?.state.pinned?.includes(mod.key) && v && compareVersions(v.version, im.version) > 0 && (
          <p className="fit-note">
            {t('mod.kept', { version: im.version, newest: v.version })}{' '}
            <button
              type="button"
              className="btn-ghost small"
              onClick={() =>
                flow.run(t('common.loading'), async () => {
                  await api.setPinned(mod.key, false)
                  refresh()
                })
              }
            >
              {t('mod.offerUpdates')}
            </button>
          </p>
        )}
        <div className="mod-actions">
          {choices.length > 1 && !blocked && (
            <label className="version-pick">
              <span className="muted small">{t('mod.version')}</span>
              <select className="select" value={chosen} onChange={(ev) => setPicked(ev.target.value)}>
                {choices.map((c, i) => (
                  <option key={c.version} value={c.version}>
                    {c.version}
                    {i === 0 ? ` (${t('mod.newest')})` : ''}
                    {im?.version === c.version ? ` · ${t('discover.installed').toLowerCase()}` : ''}
                  </option>
                ))}
              </select>
            </label>
          )}
          {!canManage ? (
            <button type="button" className="btn-primary" onClick={onAddGame}>{t('settings.addGame')}</button>
          ) : choices.length > 1 && !blocked && picked && picked !== choices[0].version ? (
            im?.version === picked ? null : (
              <button
                type="button"
                className="btn-primary big"
                onClick={() => (im ? flow.update(mod.key, e.name, picked) : flow.install(mod, picked))}
              >
                <Download size={18} />
                {im ? t('mod.switchVersion', { version: picked }) : t('mod.installVersion', { version: picked })}
              </button>
            )
          ) : blocked && !im ? (
            <p className="note">{blocked}</p>
          ) : status === 'none' ? (
            <button type="button" className="btn-primary big" onClick={() => flow.install(mod)}>
              <Download size={18} />
              {t('discover.install')}
            </button>
          ) : status === 'update' ? (
            <button type="button" className="btn-primary big" onClick={() => flow.update(mod.key, e.name)}>
              <Download size={18} />
              {t('discover.update')}
            </button>
          ) : null}
          {im && (
            <>
              {im.enabled &&
                (im.programs ?? []).map((p, i) => (
                  <button
                    key={p.path}
                    type="button"
                    className="btn-primary big"
                    onClick={() => flow.run(t('common.loading'), () => api.launchProgram(im.key, i))}
                  >
                    <Play size={18} />
                    {tr(p.label, lang)}
                  </button>
                ))}
              {im.installer ? (
                <span className="muted small">{t('mod.ownInstaller')}</span>
              ) : (
                <span className="row">
                  <Toggle checked={im.enabled} label={e.name} onChange={(on) => flow.setEnabled(im.key, im.name, on)} />
                  <strong>{im.enabled ? t('common.on') : t('common.off')}</strong>
                </span>
              )}
              <button type="button" className="btn-secondary" onClick={() => flow.restorePrevious(im.key, im.name)}>
                <History size={16} />
                {t('mymods.restorePrevious')}
              </button>
              <button type="button" className="btn-ghost danger" onClick={() => flow.remove(im.key, im.name)}>
                <Trash2 size={16} />
                {t('mod.remove')}
              </button>
            </>
          )}
        </div>
      </header>

      <div className="mod-columns">
        <div>
          {tr(e.description, lang) && (
            <section className="panel">
              <p className="pre">{plain(tr(e.description, lang))}</p>
            </section>
          )}
          {tr(e.how_to_use, lang) && (
            <section className="panel">
              <h2>
                <BookOpen size={18} />
                {t('mod.howToUse')}
              </h2>
              <p>{tr(e.how_to_use, lang)}</p>
            </section>
          )}
          {im && (() => {
            const iv = e.versions.find((x) => x.version === im.version)
            return iv?.extras?.length ? <Extras mod={im} specs={iv.extras} /> : null
          })()}
          <section className="panel">
            <h2>
              <Puzzle size={18} />
              {t('mod.needs')}
            </h2>
            <p>{needs.length ? needs.join(', ') : t('mod.needsNothing')}</p>
          </section>
          {e.images.length > 0 && (
            <section className="panel">
              <div className="gallery">
                {e.images.map((src) => (
                  <button key={src} type="button" className="gallery-item" onClick={() => setBig(src)} aria-label={t('mod.enlarge')}>
                    <img src={src} alt="" loading="lazy" />
                  </button>
                ))}
              </div>
            </section>
          )}
          {big && (
            <div className="lightbox" role="dialog" aria-modal="true" onClick={() => setBig(null)} onKeyDown={(ev) => ev.key === 'Escape' && setBig(null)} tabIndex={-1} ref={(el) => el?.focus()}>
              <img src={big} alt="" />
            </div>
          )}
          {shown?.changelog && tr(shown.changelog, lang) && (
            <section className="panel">
              <h2>
                <History size={18} />
                {t('mod.changelog')}
                {shown !== v && <span className="muted small"> · {shown.version}</span>}
              </h2>
              <p className="pre">{plain(tr(shown.changelog, lang))}</p>
            </section>
          )}
        </div>
        <aside className="panel trust-panel" aria-label={t('mod.trust')}>
          <h2>{t('mod.trust')}</h2>
          {checked ? (
            <div className="trust-state ok">
              <ShieldCheck size={20} />
              <p>{t('mod.checkedBy', { date: date(checked.on, lang), by: checked.by })}</p>
            </div>
          ) : mod.trust === 'checked' ? (
            <div className="trust-state ok">
              <ShieldCheck size={20} />
              <p>{t('mod.inOfficialList')}</p>
            </div>
          ) : mod.trust === 'signed' ? (
            <div className="trust-state ok">
              <ShieldCheck size={20} />
              <p>{t('mod.signedList', { source: mod.source_name })}</p>
            </div>
          ) : (
            <div className="trust-state warn">
              <ShieldAlert size={20} />
              <p>{t('mod.notChecked', { source: mod.source_name })}</p>
            </div>
          )}
          <ul className="facts">
            {v && (
              <li>
                <span>{t('mod.factVersion')}</span>
                <span>{v.version}</span>
              </li>
            )}
            {v?.released && (
              <li>
                <span>{t('mod.factUpdated')}</span>
                <span>{date(v.released, lang)}</span>
              </li>
            )}
            {e.repo_created && (
              <li>
                <span>{t('mod.factSince')}</span>
                <span>{date(e.repo_created, lang)}</span>
              </li>
            )}
            {e.license && (
              <li>
                <span>{t('mod.factLicense')}</span>
                <span>{e.license}</span>
              </li>
            )}
            <PopularityFacts entry={e} />
          </ul>
          <button type="button" className="btn-secondary" style={{ width: '100%' }} onClick={() => void api.openLink(e.homepage)}>
            {t('mod.viewOnGithub', { host: hostLabel(e.homepage) })}
            <ExternalLink size={15} />
          </button>
          {mod.source_id === 'official' && (
            <button
              type="button"
              className="btn-ghost"
              style={{ width: '100%' }}
              title={t('links.copyModHelp')}
              onClick={() => {
                void navigator.clipboard.writeText(modLink(e.id))
                setCopied(true)
              }}
            >
              <Link2 size={15} />
              {copied ? t('links.copied') : t('links.copyMod')}
            </button>
          )}
        </aside>
      </div>
    </div>
  )
}
