import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { ClipboardPaste, Maximize, Pencil, RotateCcw, Scan, ZoomIn } from 'lucide-react'
import type { CatalogMod } from '../api'
import { useAppearance } from '../hooks/appearance'
import { Dialog } from './Dialog'
import {
  centered, decode, frame, HEIGHT, paint, pan, pastedImage, readClipboardImage, WIDTH,
  type ClipboardImage, type Position,
} from './modCrop'
import './ModAppearance.css'

type Props = { mod: CatalogMod }
type Close = { onClose: () => void }

function useCommit() {
  const { t } = useTranslation()
  const [busy, setBusy] = useState(false)
  const [failed, setFailed] = useState(false)
  async function commit(action: () => Promise<void>, done?: () => void) {
    if (busy) return
    setBusy(true)
    setFailed(false)
    try {
      await action()
      done?.()
    } catch {
      setFailed(true)
    } finally {
      setBusy(false)
    }
  }
  const error = failed && <span role="alert" className="danger small">{t('appearance.saveFailed')}</span>
  return { busy, error, commit }
}

export function RenameButton({ mod, compact = true }: Props & { compact?: boolean }) {
  const { t } = useTranslation()
  const { name, ready } = useAppearance(mod)
  const [open, setOpen] = useState(false)
  const label = t('appearance.renameFor', { name })
  return <>
    <button type="button" className={compact ? 'rename-button btn-icon' : 'rename-button btn-secondary small'}
      title={label} aria-label={compact ? label : undefined} disabled={!ready} onClick={() => setOpen(true)}>
      <Pencil size={14} />{!compact && t('appearance.rename')}
    </button>
    {open && <RenameDialog key={mod.key} mod={mod} onClose={() => setOpen(false)} />}
  </>
}

function RenameDialog({ mod, onClose }: Props & Close) {
  const { t } = useTranslation()
  const { name, alias, save } = useAppearance(mod)
  const [draft, setDraft] = useState(name)
  const { busy, error, commit } = useCommit()
  const value = draft.trim()
  const count = [...value].length
  const valid = count > 0 && count <= 100 && !/[\p{Cc}\p{Bidi_Control}\p{Zl}\p{Zp}]/u.test(value)
  const changed = valid && value !== name
  const rename = (next: string | null) => void commit(() => save({ name: next }), onClose)
  const apply = () => changed && rename(value === mod.entry.name ? null : value)
  return <Dialog open title={t('appearance.renameMod')} required={busy} onClose={onClose} actions={<>
    {alias && <button type="button" className="btn-link reset-name" disabled={busy} onClick={() => rename(null)}>
      <RotateCcw size={14} />{t('appearance.resetName')}
    </button>}
    <button type="button" className="btn-ghost" disabled={busy} onClick={onClose}>{t('common.cancel')}</button>
    <button type="button" className="btn-primary" disabled={!changed || busy} onClick={apply}>{t('appearance.saveName')}</button>
  </>}>
    <div className="appearance-name">
      <p>{t('appearance.local')}</p>
      <label>
        <span>{t('appearance.displayName')}<span aria-hidden="true" className="muted small">{count}/100</span></span>
        <input type="text" className="select" value={draft} disabled={busy} aria-invalid={!valid} maxLength={200}
          onFocus={event => event.target.select()} onChange={event => setDraft(event.target.value)}
          onKeyDown={event => { if (event.key === 'Enter' && !event.nativeEvent.isComposing) apply() }} />
      </label>
      {!valid && <span role="alert" className="danger small">{t('appearance.invalidName')}</span>}
      <span className="muted small">{t('appearance.original')} · <bdi>{mod.entry.name}</bdi></span>
      {error}
    </div>
  </Dialog>
}

export function AppearanceEditor({ mod }: Props) {
  const { t } = useTranslation()
  const { ready, hasImage, save } = useAppearance(mod)
  const { busy, error, commit } = useCommit()
  const [source, setSource] = useState<Promise<ClipboardImage>>()
  return <div className="appearance-tools">
    <RenameButton mod={mod} />
    <button type="button" className="btn-icon" title={t('appearance.pasteImage')} aria-label={t('appearance.pasteImage')} disabled={busy || !ready} onClick={() => setSource(readClipboardImage())}>
      <ClipboardPaste size={15} />
    </button>
    {hasImage && <button type="button" className="btn-icon" title={t('appearance.resetImage')} aria-label={t('appearance.resetImage')} disabled={busy}
      onClick={() => void commit(() => save({ image: null }))}>
      <RotateCcw size={14} />
    </button>}
    {error}
    {source && <ImageDialog mod={mod} source={source} onClose={() => setSource(undefined)} />}
  </div>
}

/** Keep paste events scoped to the open dialog and release decoded pixels on cancel or save. */
function useClipboardImage(source: Promise<ClipboardImage>) {
  const [preview, setPreview] = useState<Awaited<ReturnType<typeof decode>>>()
  useEffect(() => {
    let revision = 0
    let bitmap: ImageBitmap | undefined
    async function load(pending: Promise<ClipboardImage>) {
      const current = ++revision
      const data = await pending
      if (current !== revision) return
      const result = await decode(data)
      if (current !== revision) {
        if (typeof result !== 'string') result.close()
        return
      }
      if (typeof result !== 'string') bitmap = result
      setPreview(result)
    }
    function onPaste(event: ClipboardEvent) {
      if (bitmap) return
      event.preventDefault()
      void load(Promise.resolve(pastedImage(event)))
    }
    void load(source)
    document.addEventListener('paste', onPaste)
    return () => {
      revision++
      document.removeEventListener('paste', onPaste)
      bitmap?.close()
    }
  }, [source])
  return preview
}

function ImageDialog({ mod, onClose, source }: Props & Close & { source: Promise<ClipboardImage> }) {
  const { t } = useTranslation()
  const { save } = useAppearance(mod)
  const { busy, error, commit } = useCommit()
  const preview = useClipboardImage(source)
  const image = typeof preview === 'string' ? undefined : preview
  const [fit, setFit] = useState(false)
  const [zoom, setZoom] = useState(100)
  const [position, setPosition] = useState(centered)
  const canvas = useRef<HTMLCanvasElement>(null)
  const drag = useRef<{ x: number; y: number; start: Position } | null>(null)
  useLayoutEffect(() => {
    if (image && canvas.current) paint(canvas.current, image, zoom, fit, position)
  }, [image, zoom, fit, position])

  function move(event: PointerEvent<HTMLCanvasElement>) {
    const el = event.currentTarget
    if (busy || fit || !image || !drag.current || !el.hasPointerCapture(event.pointerId)) return
    const { x, y, start } = drag.current
    const scale = WIDTH / el.getBoundingClientRect().width
    setPosition(pan(frame(image, zoom, false), start, (event.clientX - x) * scale, (event.clientY - y) * scale))
  }
  function nudge(event: KeyboardEvent<HTMLCanvasElement>) {
    if (busy || fit || !image) return
    const dx = Number(event.key === 'ArrowRight') - Number(event.key === 'ArrowLeft')
    const dy = Number(event.key === 'ArrowDown') - Number(event.key === 'ArrowUp')
    if (!dx && !dy) return
    event.preventDefault()
    setPosition(pan(frame(image, zoom, false), position, dx * 20, dy * 20))
  }

  const apply = () => void commit(() => save({ image: canvas.current!.toDataURL('image/jpeg', 0.9) }), onClose)
  return <Dialog open title={t('appearance.discoverImage')} required={busy} onClose={onClose} actions={<>
    <button type="button" className="btn-ghost" disabled={busy} onClick={onClose}>{t('common.cancel')}</button>
    {image && <button type="button" className="btn-primary" disabled={busy} onClick={apply}>{t('appearance.saveImage')}</button>}
  </>}>
    <div className="appearance-crop">
      {image ? <>
        <canvas width={WIDTH} height={HEIGHT} ref={canvas} tabIndex={fit ? -1 : 0} aria-label={t('appearance.position')}
          onPointerDown={event => {
            if (busy || fit || event.button !== 0 || !event.isPrimary) return
            event.currentTarget.setPointerCapture(event.pointerId)
            drag.current = { x: event.clientX, y: event.clientY, start: position }
          }} onPointerMove={move} onLostPointerCapture={() => { drag.current = null }} onKeyDown={nudge} />
        <div className="crop-controls">
          <div className="crop-modes">
            <button type="button" disabled={busy} aria-pressed={!fit} onClick={() => setFit(false)}>
              <Scan size={15} />{t('appearance.fill')}
            </button>
            <button type="button" disabled={busy} aria-pressed={fit} onClick={() => setFit(true)}>
              <Maximize size={15} />{t('appearance.fit')}
            </button>
          </div>
          <label className="crop-zoom">
            <ZoomIn size={16} />
            <input type="range" min={100} max={300} disabled={fit || busy} value={fit ? 100 : zoom}
              aria-label={t('appearance.zoom')} aria-valuetext={(fit ? 100 : zoom) + '%'}
              onChange={event => setZoom(event.target.valueAsNumber)} />
            <span>{fit ? 100 : zoom}%</span>
          </label>
        </div>
        <p className="small">{fit ? t('appearance.fitHint') : t('appearance.moveHint')}</p>
      </> : <div className="crop-placeholder" role="status">
        <ClipboardPaste size={28} />
        <strong>{preview ? t('appearance.' + preview) : t('appearance.reading')}</strong>
        <p>{t('appearance.pasteHint')}</p>
      </div>}
      {error}
    </div>
  </Dialog>
}
