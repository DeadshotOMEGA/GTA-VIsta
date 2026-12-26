import { useCallback, useRef, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { FolderArchive } from 'lucide-react'
import { api, type PackageInfo } from '../api'
import { LargeStageContext, type ReviewStage } from '../hooks/useLargeStage'
import { stageSize } from '../staging'
import { Dialog } from './Dialog'
import './LargeStage.css'

interface Request {
  pkg: PackageInfo
  resolve: (result: PackageInfo | null) => void
  reject: (error: unknown) => void
}

/** A Manage retry can still be pending when another package finishes.
 * Keep each decision tied to its own download and never remember approval. */
export function LargeStageProvider({ children }: { children: ReactNode }) {
  const [requests, setRequests] = useState<Request[]>([])
  const pending = useRef(new Map<string, Promise<PackageInfo | null>>())
  const review = useCallback<ReviewStage>(pkg => {
    if (!pkg.stage_review) return Promise.resolve(pkg)
    // A second view of the same pending challenge must not open a stale dialog.
    const key = pkg.id + pkg.digest
    const existing = pending.current.get(key)
    if (existing) return existing
    const decision = new Promise<PackageInfo | null>((resolve, reject) =>
      setRequests(queue => [...queue, { pkg, resolve, reject }]))
      .finally(() => pending.current.delete(key))
    pending.current.set(key, decision)
    return decision
  }, [])
  const active = requests[0]
  return <LargeStageContext.Provider value={review}>
    {children}
    {active && <LargeStageDialog key={active.pkg.id + active.pkg.digest} request={active}
      done={() => setRequests(queue => queue.filter(r => r !== active))} />}
  </LargeStageContext.Provider>
}

function LargeStageDialog({ request, done }: { request: Request; done: () => void }) {
  const { t, i18n } = useTranslation()
  const { pkg } = request
  const details = pkg.stage_review!
  const sent = useRef(false)
  const [decision, setDecision] = useState<boolean>()
  const busy = decision !== undefined
  async function choose(allow: boolean) {
    if (sent.current) return
    sent.current = true
    setDecision(allow)
    try {
      if (allow) {
        request.resolve(await api.confirmLargeStage(pkg.id, pkg.digest))
      } else {
        await api.dismissLargeStage(pkg.id, pkg.digest)
        request.resolve(null)
      }
    } catch (e) {
      request.reject(e)
    } finally {
      done()
    }
  }
  const decline = () => void choose(false)
  return <Dialog open title={t('download.largeTitle')} onClose={decline} required={busy}
    actions={<>
      <button type="button" className="btn-secondary large-stage-keep" disabled={busy} onClick={decline}>
        {t('download.keep')}
      </button>
      <button type="button" className="btn-primary large-stage-approve" disabled={busy} onClick={() => void choose(true)}>
        {t(decision ? 'download.staging' : 'download.stageOnce')}
      </button>
    </>}>
    <div className="large-stage" aria-busy={busy}>
      <strong><FolderArchive size={18} aria-hidden />{pkg.filename}</strong>
      <p>{t('download.largeFiles', { count: details.large_count })}</p>
      <dl>
        <div><dt>{t('download.largest')}</dt><dd>{stageSize(details.largest_bytes, i18n.language)}</dd></div>
        <div><dt>{t('download.stageSpace')}</dt><dd>{stageSize(details.total_bytes, i18n.language)}</dd></div>
      </dl>
      <bdi className="path">{details.largest_path}</bdi>
      <p>{t('download.largeHelp')}</p>
    </div>
  </Dialog>
}
