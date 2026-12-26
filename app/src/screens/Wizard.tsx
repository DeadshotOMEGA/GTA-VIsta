import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useQueryClient } from '@tanstack/react-query'
import { listen } from '@tauri-apps/api/event'
import { open } from '@tauri-apps/plugin-dialog'
import { api, toUiError, type AlImport, type Boot, type Detected, type UiError } from '../api'
import { Loading, SuccessIcon } from '../components/Visuals'
import { ErrorBox } from '../components/ErrorBox'
import { keys } from '../hooks/data'
import { useFolderDrop } from '../hooks/drop'
import wordmark from '../assets/brand/wordmark.png'
import { ChevronRight, FolderSearch, Gamepad2, ScanSearch } from 'lucide-react'

type Stage = 'americas' | 'choose' | 'pick' | 'done'

/**
 * First run: if Americas Launcher's settings exist, offer to use them; otherwise (or when the user says
 * no) the user picks the game folder, with a PC search as an extra.
 */
export function Wizard({ boot, onDone }: { boot: Boot; onDone: () => void }) {
  const { t } = useTranslation()
  const qc = useQueryClient()
  const [stage, setStage] = useState<Stage>('choose')
  const [al, setAl] = useState<AlImport | null>(null)
  const [found, setFound] = useState<Detected[] | null>(null)
  const [busy, setBusy] = useState<'scan' | 'folder' | 'import' | null>(null)
  const [scanPath, setScanPath] = useState('')
  const [error, setError] = useState<UiError | null>(null)

  const setBoot = (b: Boot) => qc.setQueryData(keys.boot, b)

  useEffect(() => {
    if (!boot.americas_found) return
    void api.americasPreview().then(setAl).catch(() => setAl(null))
  }, [boot.americas_found])

  useEffect(() => {
    const un = listen<string>('scan-progress', (e) => setScanPath(e.payload))
    return () => void un.then((f) => f())
  }, [])

  const importAl = async () => {
    setBusy('import')
    setError(null)
    try {
      setBoot(await api.americasImport())
      setStage('done')
    } catch (e) {
      setError(toUiError(e))
    } finally {
      setBusy(null)
    }
  }

  const choose = async (d: Detected) => {
    setBoot(await api.addInstall(d, true))
    setStage('done')
  }

  const fromFolder = async (path: string) => {
    setBusy('folder')
    setError(null)
    try {
      const r = await api.resolveFolder(path)
      if (r.length === 1) return await choose(r[0])
      setFound(r)
      setStage('pick')
    } catch (e) {
      setError(toUiError(e))
    } finally {
      setBusy(null)
    }
  }

  const pickFolder = async () => {
    const dir = await open({ directory: true, multiple: false, title: t('wizard.chooseTitle') })
    if (typeof dir === 'string') await fromFolder(dir)
  }

  useFolderDrop(stage === 'choose' || stage === 'pick', (p) => void fromFolder(p))

  const scan = async () => {
    setBusy('scan')
    setError(null)
    try {
      setFound(await api.scan())
      setStage('pick')
    } catch (e) {
      setError(toUiError(e))
    } finally {
      setBusy(null)
    }
  }

  const finish = async () => {
    try {
      setBoot(await api.setPrefs({ first_run_done: true }))
    } catch (e) {
      setError(toUiError(e))
      return
    }
    void qc.invalidateQueries({ queryKey: keys.catalog })
    void qc.invalidateQueries({ queryKey: keys.installed })
    void qc.invalidateQueries({ queryKey: keys.frameworks })
    onDone()
  }

  return (
    <main className="wizard">
      <div className="ambient" aria-hidden="true" />
      <img src={wordmark} alt="GTA VIsta" className="wizard-brand" />
      <section className="wizard-card" aria-live="polite">
        {stage === 'americas' && al && (
          <>
            <h1>{t('wizard.alTitle')}</h1>
            <p>{t('wizard.alText')}</p>
            <p className="muted">{t('wizard.alGames')}</p>
            <ul className="choice-list">
              {al.candidates.map((c) => (
                <li key={c.exe} className="choice static">
                  <span className="choice-icon"><Gamepad2 size={18} /></span>
                  <span className="choice-title">
                    {c.label}
                    {c.preferred && <span className="badge accent">{t('wizard.alPreferred')}</span>}
                  </span>
                  <span className="path">{c.exe}</span>
                  {c.build_id === 'vodka' && (c.mods_dir || c.scripts_dir || c.plugins_dir) && (
                    <dl className="choice-paths" aria-label={t('wizard.destinations')}>
                      {c.mods_dir && <><dt>Mods</dt><dd className="path">{c.mods_dir}</dd></>}
                      {c.scripts_dir && <><dt>Scripts</dt><dd className="path">{c.scripts_dir}</dd></>}
                      {c.plugins_dir && <><dt>Plugins</dt><dd className="path">{c.plugins_dir}</dd></>}
                    </dl>
                  )}
                </li>
              ))}
            </ul>
            {error && <ErrorBox error={error} compact />}
            <div className="row">
              <button type="button" className="btn-secondary" onClick={() => { setError(null); setStage('choose') }} disabled={!!busy}>
                {t('wizard.alNo')}
              </button>
              <button type="button" className="btn-primary" onClick={() => void importAl()} disabled={!!busy} autoFocus>
                {t('wizard.alUse')}
              </button>
            </div>
          </>
        )}

        {stage === 'choose' && (
          <>
            <h1>{t('wizard.chooseTitle')}</h1>
            <p>{t('wizard.chooseText')}</p>
            <p className="muted small">{t('wizard.separateGame')}</p>
            {busy === 'scan' ? (
              <>
                <Loading label={t('wizard.searching')} />
                <p className="path scan-path">{scanPath}</p>
                <button type="button" className="btn-secondary" onClick={() => void api.scanStop()}>
                  {t('wizard.stop')}
                </button>
              </>
            ) : (
              <div className="drop-zone">
                <FolderSearch size={36} />
                <button type="button" className="btn-primary big" onClick={() => void pickFolder()} disabled={!!busy} autoFocus>
                  {t('wizard.chooseFolder')}
                </button>
                <button type="button" className="btn-link" onClick={() => void scan()} disabled={!!busy}>
                  <ScanSearch size={16} />
                  {t('wizard.orSearch')}
                </button>
              </div>
            )}
            {error && <ErrorBox error={error} compact />}
            <div className="row">
              {al && al.candidates.length > 0 && (
                <button type="button" className="btn-secondary" disabled={!!busy} onClick={() => { setError(null); setStage('americas') }}>
                  <Gamepad2 size={18} />{t('wizard.fromLauncher')}
                </button>
              )}
              <button type="button" className="btn-link" disabled={!!busy} onClick={onDone}>{t('common.cancel')}</button>
            </div>
          </>
        )}

        {stage === 'pick' && found && (
          <>
            <h1>{found.length ? t('wizard.found') : t('wizard.nothingFound')}</h1>
            {found.length === 0 && <p>{t('wizard.nothingFoundHelp')}</p>}
            <ul className="choice-list">
              {found.map((d) => (
                <li key={d.exe}>
                  <button type="button" className="choice" onClick={() => void choose(d)}>
                    <span className="choice-icon"><Gamepad2 size={18} /></span>
                    <span className="choice-title">{d.label}</span>
                    <span className="path">{d.exe}</span>
                    <span className="choice-cta" aria-label={t('wizard.useThis')}><ChevronRight size={20} /></span>
                  </button>
                </li>
              ))}
            </ul>
            {error && <ErrorBox error={error} compact />}
            <div className="row">
              <button type="button" className="btn-secondary" onClick={() => setStage('choose')}>
                {t('common.back')}
              </button>
              <button type="button" className="btn-link" onClick={() => void pickFolder()}>
                {t('wizard.chooseFolder')}
              </button>
            </div>
          </>
        )}

        {stage === 'done' && (
          <>
            <SuccessIcon />
            {error && <ErrorBox error={error} compact />}
            <h1>{t('wizard.doneTitle')}</h1>
            <p className="lead">{t('wizard.doneText')}</p>
            <button type="button" className="btn-primary big" onClick={() => void finish()} autoFocus>
              {t('common.continue')}
            </button>
          </>
        )}
      </section>
      <p className="disclaimer">{t('settings.disclaimer')}</p>
    </main>
  )
}
