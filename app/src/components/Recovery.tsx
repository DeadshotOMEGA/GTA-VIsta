import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { invoke } from '@tauri-apps/api/core'
import { ArrowRight, Copy, FolderSync } from 'lucide-react'
import { api, toUiError, type Boot } from '../api'
import type { Component, FrameworkReport } from '../frameworks'
import { groupStatus, type RecoveryGroup } from '../preview22'
import { keys, useCatalog, useGameScan } from '../hooks/data'
import { ErrorBox } from './ErrorBox'
import { Dialog } from './Dialog'

export function CopyPath({ path }: { path: string }) {
  const nl = useTranslation().i18n.language === 'nl'
  const [copied, setCopied] = useState(false)
  const title = copied ? (nl ? 'Gekopieerd' : 'Copied') : (nl ? 'Pad kopiëren' : 'Copy path')
  return <button type="button" className="btn-icon copy-path" title={title} aria-label={title}
    onClick={() => void navigator.clipboard.writeText(path).then(() => { setCopied(true); setTimeout(() => setCopied(false), 1400) }).catch(() => setCopied(false))}>
    {copied ? '✓' : <Copy size={15} />}</button>
}

export function Repairs({ project }: { project?: string | null }) {
  const nl = useTranslation().i18n.language === 'nl'
  const scan = useGameScan()
  const client = useQueryClient()
  const [skip, setSkip] = useState<string[]>([])
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>()
  const rows = scan.data?.repairs?.filter(r => (!project || project.toLowerCase() === r.project.toLowerCase()) && !skip.includes(scan.data?.scanned_at + r.id))
  if (!rows?.length || scan.isError) return null
  async function repair(token: string) {
    setBusy(true); setError(null)
    try {
      await invoke('repair_link', { installId: scan.data!.install_id, token })
      await Promise.all([keys.frameworks, keys.manage, ['comparison']].map(queryKey => client.invalidateQueries({ queryKey })))
    } catch (e) { setError(e) } finally { setBusy(false) }
  }
  return <div className="repair-list">
    {rows.map(r => <section className="recovery-box" key={r.id}>
      <strong>{r.project.split('/').pop()} · {r.loader.toUpperCase()} {r.version}</strong>
      <span className="path">{r.old} → {r.new}</span>
      <span>{nl ? 'Eén actief bestand met dezelfde SHA-256 en een passende laadmap. Alleen de koppeling verandert.' : 'One active file matches the saved SHA-256 and loader layout. Only the project link changes.'}</span>
      <div className="recovery-actions">
        <button type="button" className="btn-primary small repair-link" disabled={busy || scan.isFetching} onClick={() => void repair(r.id)}>{nl ? 'Projectkoppeling herstellen' : 'Repair project link'}</button>
        <button type="button" className="btn-link small" disabled={busy} onClick={() => setSkip([...skip, scan.data?.scanned_at + r.id])}>{nl ? 'Ongewijzigd laten' : 'Leave unchanged'}</button>
      </div>
    </section>)}
    {!!error && <ErrorBox error={toUiError(error)} compact />}
  </div>
}

export function Distribution({ item, report }: { item: Component; report: FrameworkReport }) {
  const nl = useTranslation().i18n.language === 'nl'
  const hits = report.distributions?.filter(h => h.component === item.id && h.path === item.path) ?? []
  const users = [...report.mods, ...report.components].flatMap(m => m.dependencies.filter(d => (d.provider ?? d.id) === item.id)
    .map(d => m.name + ' · ' + (d.optional ? (nl ? 'optioneel' : 'optional') : (nl ? 'vereist' : 'required'))))
  if (!hits.length && !users.length) return null
  return <section className="bundle-info recovery-box">
    {!!hits.length && <>
      <strong>{nl ? 'Komt overeen met meegeleverde runtime' : 'Matches bundled runtime'}</strong>
      <span>{item.name} · {item.version ?? '?'} · ABI {item.abi ?? '?'}</span>
      {hits.map((h, i) => <div key={i}>
        <button type="button" className="btn-link small" onClick={() => void api.openLink(h.project)}>{h.project.split('/').pop()} · {h.release}</button>
        <span className="path">{h.entry}</span></div>)}
      <span>{nl ? 'Controleer updates bij de leverancier. Gelijke bestanden bewijzen niet wie ze installeerde.' : 'Check the supplying project for updates. Identical bytes cannot identify the installer.'}</span>
    </>}
    {!!users.length && <><strong>{nl ? 'Gebruikt door' : 'Used by'}</strong><span>{[...new Set(users)].join(' / ')}</span></>}
  </section>
}

type Comparison = { previous: string; current: string; incomplete: boolean; shared_game: boolean; wardrobe: boolean[]; groups: RecoveryGroup[] }
type Action = (key: string) => void
export function Compare({ boot, onOpen, frameworks }: { boot: Boot; onOpen: Action; frameworks: () => void }) {
  const nl = useTranslation().i18n.language === 'nl'
  const installId = boot.active
  const active = boot.installs.find(i => i.id === installId)
  const others = boot.installs.filter(i => i.id !== installId && i.build_id === active?.build_id)
  const [choice, setOld] = useState<string>()
  const old = others.find(o => o.id === choice)?.id ?? others[0]?.id
  const [show, setShow] = useState(false)
  const [checked, setChecked] = useState<string[]>([])
  const [selected, setSelected] = useState<RecoveryGroup>()
  const [error, setError] = useState<unknown>()
  const [busy, setBusy] = useState(false)
  const client = useQueryClient()
  const catalog = useCatalog()
  const comparison = useQuery({ queryKey: ['comparison', installId, old], enabled: !!old && show,
    queryFn: () => invoke<Comparison>('compare_installations', { installId, old }), retry: false, refetchOnWindowFocus: false })
  const data = comparison.data
  if (!others.length) return null
  const labels: Record<string, string> = nl
    ? { missing: 'Ontbreekt', link: 'Koppeling beschikbaar', inactive: 'Inactief', review: 'Controleren', ambiguous: 'Meerdere kopieën', partial: 'Gedeeltelijk', different: 'Gewijzigd', present: 'Aanwezig' }
    : { missing: 'Missing', link: 'Link available', inactive: 'Inactive', review: 'Check manually', ambiguous: 'Multiple copies', partial: 'Partial', different: 'Different file', present: 'Present' }
  const tiers = nl ? ['Laders', 'Afhankelijkheden', 'Mods en bestanden', 'Optioneel'] : ['Loaders', 'Dependencies', 'Mods and files', 'Optional']
  async function restore() {
    setBusy(true); setError(null)
    try {
      await invoke('restore_links', { installId, old, token: selected?.review, paths: checked })
      setSelected(undefined)
      await Promise.all([keys.frameworks, keys.manage, ['comparison']].map(queryKey => client.invalidateQueries({ queryKey })))
    } catch (e) { setError(e) } finally { setBusy(false) }
  }
  return <section className="panel compare-panel">
    <h2><FolderSync size={19} /> {nl ? 'Installaties vergelijken' : 'Compare installations'}</h2>
    <p className="muted">{nl ? 'Kies de vorige runner. Herstel eerst de laders en controleer daarna de mods. VIsta verplaatst niets.' : 'Select the previous runner. Set up loaders first, then check each mod. VIsta never moves files here.'}</p>
    <div className="recovery-actions">
      <select aria-label={nl ? 'Vorige runner' : 'Previous runner'} value={old} onChange={e => { setOld(e.target.value); setShow(false) }}>
        {others.map(p => <option key={p.id} value={p.id}>{p.exe}</option>)}
      </select>
      <button type="button" className="btn-secondary small compare-now" disabled={comparison.isFetching} onClick={() => show ? void comparison.refetch() : setShow(true)}>
        {comparison.isFetching ? '…' : show ? (nl ? 'Opnieuw scannen' : 'Rescan') : nl ? 'Vergelijken' : 'Compare'}</button>
    </div>
    {show && comparison.isError && <ErrorBox error={toUiError(comparison.error)} compact />}
    {show && data && !comparison.isError && <div className="comparison-result" inert={comparison.isFetching}>
      <span className="path">→ {data.current}</span>
      {data.incomplete && <p className="warn-text">{nl ? 'Onvolledige scan. Controleer opgeslagen gegevens handmatig.' : 'Incomplete scan. Check saved references manually. Link restoration is disabled.'}</p>}
      <div className="recovery-actions">
        <button type="button" className="btn-link small" onClick={frameworks}>Frameworks <ArrowRight size={14} /></button>
        {data.wardrobe.some(Boolean) && <span>Wardrobe · pack/wardrobe000 · {data.shared_game ? (nl ? 'Gedeelde spelmap' : 'Shared game folder') : data.wardrobe[1] ? labels.present : labels.missing}</span>}
      </div>
      {tiers.map((title, index) => {
        const groups = data.groups.filter(g => g.tier === index)
        return groups.length > 0 && <div key={title}><h3>{title} · {groups.length}</h3>{groups.map((g, i) => {
          const status = groupStatus(g)
          const name = g.project?.split('/').pop() ?? g.files[0].old.split('/').pop()
          const key = catalog.data?.mods.find(m => m.entry.homepage?.toLowerCase() === g.project?.toLowerCase() && g.project)?.key ?? g.packages[0]?.[0]
          return <details key={i} className="recovery-group">
            <summary><strong>{name}</strong> · {g.files.length} <span data-status={status}>{labels[status]}</span></summary>
            {g.files.map(f => <span key={f.old} className="path">{f.old} {f.version} → {f.new || '—'} · {labels[f.state]}</span>)}
            {g.packages.map(([k, v, s], j) => <span className="path" key={k + j}>{v} · {s === 'staged' ? (nl ? 'Klaargezet' : 'Staged') : (nl ? 'Gedownload' : 'Downloaded')}</span>)}
            <div className="recovery-actions">
              {key && <button type="button" className="btn-link small" onClick={() => onOpen(key)}>{nl ? 'Installatiegids' : 'Installation guide'}</button>}
              {g.review && <button type="button" className="btn-secondary small review-links" onClick={() => { setError(null); setSelected(g); setChecked(g.files.filter(f => f.restore).map(f => f.new!)) }}>
                {nl ? 'Koppelingen controleren' : 'Review links'}</button>}
            </div>
          </details>
        })}</div>
      })}
    </div>}
    <Dialog open={!!selected} title={nl ? 'Koppelingen herstellen' : 'Restore project links'} required={busy} onClose={() => setSelected(undefined)}
      actions={<button type="button" className="btn-primary restore-links" disabled={busy || !checked.length} onClick={() => void restore()}>{nl ? 'Koppelingen herstellen' : 'Restore links'}</button>}>
      <strong>{selected?.project}</strong>
      <p>{nl ? 'Alleen de geselecteerde koppelingen worden toegevoegd. Bestanden en geschiedenis blijven behouden.' : 'Add only the selected exact matches. Files, ownership and installation history stay unchanged.'}</p>
      {selected?.files.filter(f => f.restore).map(f => <label className="path" key={f.old}>
        <input type="checkbox" checked={checked.includes(f.new!)} onChange={e => setChecked(e.target.checked ? [...checked, f.new!] : checked.filter(k => k !== f.new))} /> {f.old} → {f.new}</label>)}
      {!!error && <ErrorBox error={toUiError(error)} compact />}
    </Dialog>
  </section>
}
