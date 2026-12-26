import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import type { UiError } from '../api'
import { networkMessage, showApiUsage } from '../network'
import { useDeadline } from '../hooks/deadline'
import { ErrorIcon } from './Visuals'

/** What went wrong in one sentence, one button that fixes it, technical details behind a toggle. */
export function ErrorBox({
  error,
  action,
  actionLabel,
  compact = false,
}: {
  error: UiError
  action?: () => void
  actionLabel?: string
  compact?: boolean
}) {
  const { t, i18n } = useTranslation()
  const [details, setDetails] = useState(false)
  const retry = error.network?.retry_at ?? 0
  const now = useDeadline([retry])
  const network = networkMessage(t, error, i18n.language)
  // "the game is running: vodka-launcher.exe, vodka.exe": name the programs, since a launcher left
  // open in the tray counts too and is easy to miss.
  const running = error.kind === 'game_running' ? error.detail.split('running: ')[1]?.trim() : undefined
  const message = network ?? (running
    ? t('errors.game_running_named', { names: running })
    : t(`errors.${error.kind}`, { defaultValue: t('errors.other') }))
  return (
    <div className={compact ? 'error-box compact' : 'error-box'} role="alert">
      {!compact && <ErrorIcon />}
      <p className="error-message">{message}</p>
      <div className="row">
        {action && (
          <button type="button" className="btn-primary" disabled={retry > now} onClick={action}>
            {actionLabel ?? t('common.tryAgain')}
          </button>
        )}
        {network
          ? <button type="button" className="btn-link" onClick={showApiUsage}>{t('usage.view')}</button>
          : <button type="button" className="btn-link" onClick={() => setDetails((d) => !d)} aria-expanded={details}>
              {details ? t('common.hideDetails') : t('common.showDetails')}
            </button>}
      </div>
      {details && !network && <pre className="error-details">{error.detail}</pre>}
    </div>
  )
}
