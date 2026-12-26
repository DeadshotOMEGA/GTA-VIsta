import { useEffect, useLayoutEffect, useRef } from 'react'
import { Maximize2, Minimize2, X } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import type { Downloads } from '../hooks/downloads'
import { ModPage } from '../screens/ModPage'

export type Section = 'guide' | 'conflicts' | 'requirements' | 'review'
export type Selection = { key: string; section?: Section }

/** Only the overlay traps keyboard focus. Keep the active tab mounted in both modes. */
export function ProjectDrawer({ selection, downloads, overlay, wide, onResize, onClose, onFramework }: {
  selection: Selection; downloads: Downloads; overlay: boolean; wide: boolean
  onResize: () => void; onClose: () => void; onFramework: (id?: string) => void
}) {
  const { t } = useTranslation()
  return <DrawerFrame title={t('preview.details')} selection={selection} overlay={overlay} wide={wide} onResize={onResize} onClose={onClose}>
    <ModPage key={selection.key} selection={selection} onFramework={onFramework} downloads={downloads} />
  </DrawerFrame>
}

export function DrawerFrame({ title, selection, overlay, wide, onResize, onClose, children }: {
  title: string; selection: Selection; overlay: boolean; wide: boolean
  onResize: () => void; onClose: () => void; children: React.ReactNode
}) {
  const { t } = useTranslation()
  const ref = useRef<HTMLDialogElement>(null)
  useLayoutEffect(() => {
    const d = ref.current!
    const top = d.scrollTop
    if (overlay) d.showModal()
    else d.show()
    d.scrollTop = top
    return () => d.close()
  }, [overlay])
  useLayoutEffect(() => {
    const d = ref.current!
    d.scrollTop = 0
    d.querySelector<HTMLElement>('.drawer-close')?.focus({ preventScroll: true })
  }, [selection])
  useEffect(() => {
    if (overlay) return
    const escape = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !e.defaultPrevented && !document.querySelector('dialog:modal, :popover-open')) onClose()
    }
    window.addEventListener('keydown', escape)
    return () => window.removeEventListener('keydown', escape)
  }, [overlay, onClose])
  return <dialog className={'project-drawer' + (wide ? ' expanded' : '')} ref={ref} aria-label={title}
    onCancel={e => { e.preventDefault(); onClose() }}>
    <div className="drawer-toolbar">
      <strong>{title}</strong>
      <button className="btn-icon drawer-expand" type="button" aria-label={t(wide ? 'preview.shrink' : 'preview.enlarge')}
        title={t(wide ? 'preview.shrink' : 'preview.enlarge')} onClick={onResize}>
        {wide ? <Minimize2 size={17} /> : <Maximize2 size={17} />}
      </button>
      <button className="btn-icon drawer-close" type="button" onClick={onClose} aria-label={t('common.close')}><X size={19} /></button>
    </div>
    {children}
  </dialog>
}
