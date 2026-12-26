import { useEffect, useState, type ReactNode } from 'react'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { PanelLeftClose, PanelLeftOpen, Copy, Minus, Square, X } from 'lucide-react'
import { BrandMark } from './Visuals'
import { useTranslation } from 'react-i18next'

/** Our own window frame: brand, a drag area, optional centre content (search) and window buttons. */
export function TitleBar({ children, collapsed, onCollapse }: { children?: ReactNode; collapsed?: boolean; onCollapse?: () => void }) {
  const { t } = useTranslation()
  const [win] = useState(() => getCurrentWindow())
  const [maximized, setMaximized] = useState(false)

  useEffect(() => {
    let un: (() => void) | undefined
    const sync = () => void win.isMaximized().then(setMaximized).catch(() => undefined)
    sync()
    void win.onResized(sync).then((f) => (un = f))
    return () => un?.()
  }, [win])

  return (
    <header className="titlebar" data-tauri-drag-region onDoubleClick={(e) => e.target === e.currentTarget && void win.toggleMaximize()}>
      <div className="titlebar-brand">
        <BrandMark size={32} />
        <span className="titlebar-name">GTA <em>VI</em>sta</span>
      </div>
      {onCollapse && <button className="btn-icon rail-toggle" type="button" onClick={onCollapse}
        title={t(collapsed ? 'preview.expand' : 'preview.collapse')} aria-expanded={!collapsed}
        aria-label={t(collapsed ? 'preview.expand' : 'preview.collapse')}>
        {collapsed ? <PanelLeftOpen size={18} /> : <PanelLeftClose size={18} />}
      </button>}
      <div className="titlebar-drag" data-tauri-drag-region />
      {children && <div className="titlebar-search">{children}</div>}
      <div className="titlebar-drag" data-tauri-drag-region />
      <div className="window-controls">
        <button type="button" aria-label={t('window.minimize')} onClick={() => void win.minimize()}>
          <Minus size={16} />
        </button>
        <button type="button" aria-label={t(maximized ? 'window.restore' : 'window.maximize')} onClick={() => void win.toggleMaximize()}>
          {maximized ? <Copy size={13} /> : <Square size={13} />}
        </button>
        <button type="button" className="close" aria-label={t('common.close')} onClick={() => void win.close()}>
          <X size={17} />
        </button>
      </div>
    </header>
  )
}
