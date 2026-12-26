import { invoke } from '@tauri-apps/api/core'
import { useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { ExternalLink, Link2 } from 'lucide-react'
import { keys } from '../hooks/data'
import { usePortWatch, useWatchImage } from '../hooks/portwatch'
import { api, toUiError } from '../api'
import { repositoryRoot } from '../manage'
import { lookup, type WatchEntry, type WatchView } from '../preview22'
import { ErrorBox } from './ErrorBox'

function Artwork({ url }: { url: string }) {
  const image = useWatchImage(url)
  return image ? <img loading="lazy" alt="" src={image} /> : null
}

export function PortWatch({ project, source, done }: { project?: string | null; source?: string; done?: () => void }) {
  const nl = useTranslation().i18n.language === 'nl'
  const client = useQueryClient()
  const data = usePortWatch()
  const [value, setValue] = useState('')
  const url = (source ?? value).trim()
  const [result, setResult] = useState<WatchEntry>()
  const [error, setError] = useState<unknown>()
  const [busy, setBusy] = useState(false)
  const current = lookup(data, project)
  const repo = repositoryRoot(project ?? '')
  const linked = current || data?.links[repo?.toLowerCase() ?? '']
  const mismatch = project && result && ![result.project.toLowerCase(), result.repository.toLowerCase()].includes(repo?.toLowerCase() ?? '')
  async function act(action: 'preview' | 'link' | 'unlink') {
    setError(null)
    setBusy(true)
    try {
      if (action === 'preview') {
        setResult((await invoke<WatchView>('portwatch_view', { url, refresh: true })).preview)
        return
      }
      await invoke('portwatch_link', { project: current?.project ?? result?.project ?? repo, url: action === 'link' ? result?.url : null, import: !!source })
      await Promise.all([['portwatch'], keys.sources, keys.catalog, keys.frameworks].map(queryKey => client.invalidateQueries({ queryKey })))
      setResult(undefined)
      setValue('')
      done?.()
    } catch (e) { setError(e) } finally { setBusy(false) }
  }
  if (!source && !repo) return null
  const entry = current ?? result
  return <section className="watch-box recovery-box">
    <div className="recovery-actions"><strong>PortWatch</strong>
      {entry && <button type="button" className="btn-link small" onClick={() => void api.openLink(entry.url)}>{entry.id}<ExternalLink size={13} /></button>}
      {linked && <button type="button" className="btn-link small" disabled={busy} onClick={() => void act('unlink')}>{nl ? 'Ontkoppelen' : 'Unlink'}</button>}
    </div>
    {!linked && <>
      {!source && <input className="search" aria-label="PortWatch URL" placeholder="https://portwatch-vi.xyz/mods/#…" value={value} disabled={busy}
        onChange={e => { setValue(e.target.value); setResult(undefined) }} />}
      {!result && <button type="button" className="btn-secondary small watch-preview" disabled={!url || busy}
        onClick={() => void act('preview')}>{busy ? '…' : nl ? 'Voorbeeld bekijken' : 'Preview PortWatch'}</button>}
    </>}
    {!!error && <ErrorBox error={toUiError(error)} compact />}
    {linked && !current && <p>{nl ? 'Vermelding niet beschikbaar. Controleer de bron.' : 'Listing unavailable or changed. Review the repository.'}</p>}
    {entry && <>
      <strong>{entry.name} {entry.author && ' · ' + entry.author}</strong>
      <span className="path">{entry.repository}</span>
      {entry.project.toLowerCase() !== entry.repository.toLowerCase() && <span className="path">→ {entry.project}</span>}
      {entry.stale && <span className="warn-text">{nl ? 'Opgeslagen of onvolledige gegevens' : 'Cached or incomplete data'} {entry.updated ? ' · ' + new Date(entry.updated * 1000).toLocaleString() : ''}</span>}
      <p>{entry.summary}</p>
      <span>{entry.verified && (nl ? 'Auteur geverifieerd · ' : 'Verified author · ')}{entry.likes != null && entry.likes + ' likes'} {entry.release && ' · ' + entry.release}</span>
      {entry.reports.length > 0 && <div>{nl ? 'Ervaringen van spelers' : 'Community observations'}
        {entry.reports.map(([name, yes, total]) => <div key={name}>{name} · {yes}/{total} {nl ? 'werkt' : 'reported working'}</div>)}</div>}
      {!!entry.instructions && <details><summary>{nl ? 'Installatie' : 'Installation excerpt'}</summary><p className="pre">{entry.instructions}</p></details>}
      {!!entry.body && <details><summary>{nl ? 'Volledige beschrijving' : 'Full description'}</summary><p className="pre">{entry.body}</p></details>}
      {current ? <div className="watch-images">{[entry.icon, ...entry.gallery].filter(Boolean).map((u, i) => <Artwork key={i} url={u} />)}</div>
        : <small>{[entry.banner && 'Banner', entry.icon && 'Icon', entry.gallery.length > 0 && entry.gallery.length + ' screenshots'].filter(Boolean).join(' · ')}</small>}
      {mismatch ? <p className="warn-text">{nl ? 'Andere repository. Controleer de koppeling.' : 'Repository mismatch. Review this link.'}</p>
        : !linked && <button type="button" className="btn-primary small watch-confirm" disabled={busy} onClick={() => void act('link')}>
          <Link2 size={15} />{source && !entry.existing ? (nl ? 'Bron toevoegen en koppelen' : 'Add source and link') : (nl ? 'PortWatch koppelen' : 'Link PortWatch')}</button>}
    </>}
  </section>
}
