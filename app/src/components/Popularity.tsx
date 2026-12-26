import { useTranslation } from 'react-i18next'
import { Download, GitFork, Star } from 'lucide-react'
import type { ModEntry } from '../api'
import { popularity } from '../hooks/data'

const compact = (n: number, lang: string) =>
  new Intl.NumberFormat(lang, { notation: 'compact', maximumFractionDigits: 1 }).format(n)

/** Keep the ranking on the details page. Cards show the underlying numbers. */
export function PopularityLine({ entry }: { entry: ModEntry }) {
  const { t, i18n } = useTranslation()
  const p = popularity(entry)
  const lang = i18n.language
  return (
    <span className="popularity" title={t('pop.explain')}>
      {p.stars != null && p.stars > 0 && (
        <span className="pop-num" aria-label={t('pop.stars', { n: p.stars })}>
          <Star size={12} />
          {compact(p.stars, lang)}
        </span>
      )}
      {p.downloads != null ? (
        <span className="pop-num" aria-label={t('pop.downloads', { n: p.downloads })}>
          <Download size={12} />
          {compact(p.downloads, lang)}
        </span>
      ) : p.external?.downloads != null ? (
        <span className="pop-num" title={t('pop.externalHelp', { site: p.external.site, date: p.external.checked })}>
          <Download size={12} />
          {compact(p.external.downloads, lang)} · {p.external.site}
        </span>
      ) : null}
    </span>
  )
}

/** The popularity rows in the facts list of a mod page. */
export function PopularityFacts({ entry }: { entry: ModEntry }) {
  const { t, i18n } = useTranslation()
  const p = popularity(entry)
  const lang = i18n.language
  const ext = p.external
  return (
    <>
      <li>
        <span>{t('pop.title')}</span>
        <span title={t('pop.explain')}>{t(`pop.${p.tier}`)}</span>
      </li>
      {p.stars != null && (
        <li>
          <span>
            <Star size={13} /> {t('pop.starsLabel')}
          </span>
          <span>{p.stars.toLocaleString(lang)}</span>
        </li>
      )}
      {p.forks != null && p.forks > 0 && (
        <li>
          <span>
            <GitFork size={13} /> {t('pop.forksLabel')}
          </span>
          <span>{p.forks.toLocaleString(lang)}</span>
        </li>
      )}
      {p.downloads != null && (
        <li>
          <span>
            <Download size={13} /> {t('mod.factDownloads')}
          </span>
          <span>{p.downloads.toLocaleString(lang)}</span>
        </li>
      )}
      {ext && (ext.downloads != null || ext.likes != null) && (
        <li>
          <span>{t('pop.onSite', { site: ext.site })}</span>
          <span title={t('pop.externalHelp', { site: ext.site, date: ext.checked })}>
            {[
              ext.downloads != null ? t('pop.downloads', { n: compact(ext.downloads, lang) }) : null,
              ext.likes != null ? t('pop.likes', { n: compact(ext.likes, lang) }) : null,
            ]
              .filter(Boolean)
              .join(' · ')}
          </span>
        </li>
      )}
    </>
  )
}
