import {useState} from 'react'
import {useTranslation} from 'react-i18next'
import {invoke} from '@tauri-apps/api/core'
import {toUiError,type CatalogMod,type SourceView} from '../api'
import {useBoot,useCatalog,useGameScan,useRefresh} from '../hooks/data'
import {useSourceRefresh} from '../hooks/sourceRefresh'
import {useInstallation} from '../hooks/useInstallation'
import {useWords} from '../hooks/projectText'
import {availableVersions,releaseLabel} from '../releases'
import {releaseKey,type Action,type ProjectReview,type ReviewIssue,type IssueCode} from '../review'
import type {DownloadState} from '../hooks/downloads'
import type {ReleaseView} from '../screens/DiscoverVersions'
import {SourceRow} from './SourceReview'
import '../styles/projectReview.css'

const labels:Record<IssueCode,[string,string]>={
  safety:['Author safety warning. Read the notice before continuing.','Waarschuwing van de maker. Lees deze vóór installatie.'],
  incompatible:['Incompatible game build. Check the supported builds.','Incompatibele spelversie. Controleer de ondersteunde versies.'],
  dependency:['Required dependency missing or conflicting.','Vereiste afhankelijkheid ontbreekt of conflicteert.'],
  duplicate:['Multiple loaders can load the same plugin.','Meerdere laders kunnen dezelfde plug-in laden.'],
  missing:['Required files are missing.','Vereiste bestanden ontbreken.'],
  staleVersion:['Saved version differs from the verified installation.','De opgeslagen versie wijkt af van de geverifieerde installatie.'],
  modified:['Installed files differ from the earlier record.','Geïnstalleerde bestanden wijken af van de eerdere gegevens.'],
  unknown:['The installed version is unknown.','De geïnstalleerde versie is onbekend.'],
  ahead:['Installed version is ahead of the published release.','De geïnstalleerde versie is nieuwer dan de gepubliceerde versie.'],
  mixed:['Mixed versions. Check which release the files belong to.','Verschillende versies. Controleer bij welke uitgave de bestanden horen.'],
  compare:['These release labels cannot establish which is newer.','Deze labels geven niet aan welke uitgave nieuwer is.'],
  replacement:['The author replaced a download under the same tag.','De maker verving een download onder dezelfde tag.'],
  source:['The source needs attention. Release details may be outdated.','De bron vereist aandacht. Uitgavegegevens zijn mogelijk verouderd.'],
  plugins:['The application and its game plugins need separate checks.','Controleer de toepassing en de spelplug-ins afzonderlijk.'],
  different:['Release or file evidence changed. Check the download.','Uitgave- of bestandsgegevens gewijzigd. Controleer de download.']
}
const levels:[string,string][]=[['Critical','Kritiek'],['High','Hoog'],['Medium','Gemiddeld'],['Low','Laag']]
export function IssueButton({review:r,onClick}:{review:ProjectReview;onClick:()=>void}){
 const w=useWords(),n=r.outstanding.length
 if(!n)return null
 const severity=r.outstanding[0].severity
 return <button type="button" className="review-count" data-level={severity} onClick={onClick}
 title={w(...levels[severity])+' · '+w(...labels[r.outstanding[0].code])}>
 {n} {n===1?w('issue','probleem'):w('issues','problemen')}</button>
}

export function ReviewHistory({entries,sources,refresh,onOpen}:{
 entries:{mod:CatalogMod;name:string;release:ReleaseView}[];sources:SourceView[];refresh:ReturnType<typeof useSourceRefresh>
 onOpen:(id:string,section:'review')=>void
}){
 const w=useWords()
 if(!entries.length&&!sources.length)return null
 return <details className="review-box review-history"><summary>{w('Reviewed issues','Beoordeelde problemen')}</summary>
 {entries.map(e=>e.release.download.review?.issues.filter(i=>i.reviewed).map(i=>
  <div key={e.mod.key+i.code} className="review-row">
   <div><b>{e.name}</b> · {w(...labels[i.code])}<div className="muted small">{w('Marked reviewed','Beoordeeld')} · {new Date(i.reviewed!).toLocaleString()}</div></div>
   <button className="btn-link" onClick={()=>onOpen(e.mod.key,'review')}>{w('Review or reopen','Bekijken of heropenen')}</button>
  </div>))}
 {sources.map(s=><SourceRow key={s.id} source={s} refresh={refresh}/>)}
 </details>
}

export function ReviewPanel({download,mod,reveal,rescan}:{download:DownloadState;mod:CatalogMod;reveal:(section:string)=>void;rescan:()=>void}){
 const w=useWords(),{t,i18n}=useTranslation()
 const catalog=useCatalog(),game=useBoot().data?.active,scan=useGameScan(),tracker=useInstallation()
 const refresh=useRefresh(),source=useSourceRefresh(catalog.data)
 const [editor,setEditor]=useState(false),[manual,setManual]=useState(''),[selected,setSelected]=useState('')
 const [later,setLater]=useState(false),[busy,setBusy]=useState(false),[error,setError]=useState('')
 const r=download.review
 const showVersionReview=!download.portableApplication
 if(!r||(!r.issues.length&&(!showVersionReview||r.installed===undefined&&!r.decisions.length)))return null
 const {outstanding,issues,files,latest,decision}=r
 const sourceId=r.status?.source_id??mod.source_id
 const reviewed=issues.filter(i=>!!i.reviewed)
 const canWrite=game&&!busy&&!tracker.locked&&scan.data?.fingerprint&&r.ready&&!r.incomplete
 const choices=availableVersions(mod.entry)
 const version=choices.find(v=>v.version===selected)??latest
 const eligible=!!latest&&!r.warning&&!download.stale&&!r.mixed&&!r.replacement&&!r.missing
 const modified=r.issues.some(i=>['modified','different'].includes(i.code))
 const matched=files.filter(f=>f.state==='verified'||f.state==='disabled').length
 const disabled=files.filter(f=>f.state==='disabled')
 const method={
 exact:w('Exact file match','Exacte bestandsovereenkomst'),package:w('Verified package','Geverifieerd pakket'),
 manual:w('Set by you','Zelf ingesteld'),number:w('Version comparison','Versievergelijking'),unknown:w('Unverified version','Versie onbekend'),
 confirm:w('Confirmed by you','Door jou bevestigd'),modified:w('Modified · Confirmed by you','Gewijzigd · Door jou bevestigd'),
 identify:w('Identified by you','Door jou geïdentificeerd'),mixed:t('release.mixed')
 }[r.method]
 const stateLabels:Record<string,string>={disabled:w('Disabled · verified','Uitgeschakeld · geverifieerd'),compatible:w('Compatible','Compatibel'),verified:w('Verified','Geverifieerd'),missing:w('Missing','Ontbreekt'),unreadable:w('Unreadable','Onleesbaar'),modified:w('Modified','Gewijzigd'),present:w('Present','Aanwezig')}
 async function save(action:Action,issue?:ReviewIssue,versionOverride?:string){
  if(!game||!r||busy)return
  if(issue?.code==='source'){await source.decide([sourceId],action==='reopen'?'reopen':'review');return}
  setBusy(true);setError('')
  try{
   const target=action==='identify'?version:latest
   const v=action==='version'?versionOverride??manual.trim():action==='modified'?r.installed??target?.version:action==='revoke'?null:target?.version
   await invoke('project_decision',{installId:game,request:{
     revision:tracker.records?.reviews?.revision??0,fingerprint:scan.data?.fingerprint,
     catalog_key:mod.source_id?mod.key:null,latest:latest??null,
     decision:{project:r.project,issue:issue?.code??'version',action,at:'',stamp:issue?.stamp??r.fileKey,
       release:action==='version'?null:releaseKey(target)??null,version:v??null,files:r.binding,application:r.application??null}
   }})
   setEditor(false);setLater(false);refresh()
  }catch(e){setError(toUiError(e).detail)}finally{setBusy(false)}
 }
 function issueRow(i:ReviewIssue){
  const code=i.code
  const guide=code==='safety'||code==='plugins'
  const req=code==='dependency'||code==='incompatible'
  const src=code==='source'
  const duplicate=code==='duplicate'
  if(code==='staleVersion'&&r?.staleVersion){
   const {saved,detected}=r.staleVersion
   return <div className="review-finding" data-level={i.severity}>
    <div><strong>{w(...levels[i.severity])}</strong> · {w(
      `Your saved version is ${saved}. Installed files identify ${detected}.`,
      `Je opgeslagen versie is ${saved}. De geïnstalleerde bestanden komen overeen met ${detected}.`,
    )}</div>
    <div className="review-actions">
     <button className="btn-link" disabled={!canWrite} onClick={()=>void save('version',undefined,detected)}>
      {w(`Use ${detected}`,`${detected} gebruiken`)}
     </button>
     <button className="btn-link" disabled={!canWrite} onClick={()=>void save('revoke')}>
      {w('Clear saved version','Opgeslagen versie wissen')}
     </button>
    </div>
   </div>
  }
  return <div className="review-finding" key={code} data-level={i.severity}>
    <div><strong>{w(...levels[i.severity])}</strong> · {w(...labels[code])}</div>
    {!!i.files?.length&&<ul className="review-affected">
      {i.files.map(f=><li key={f.path}><code>{f.path}</code></li>)}
    </ul>}
    {code==='safety'&&<small>{r?.warning}</small>}
    {src&&<small>{source.status(sourceId).message}</small>}
    <div className="review-actions">
    {i.reviewed?<span>{w('Marked reviewed','Beoordeeld')} · {new Date(i.reviewed).toLocaleString()}</span>:
     src?<button className="btn-link" disabled={source.status(sourceId).blocked} onClick={()=>void source.retry(sourceId)}>{t('common.tryAgain')}</button>:
     <button className="btn-link" onClick={()=>req?reveal('requirements'):duplicate?reveal('conflicts'):guide?reveal('guide'):setEditor(true)}>
     {req?w('Check requirements','Vereisten bekijken'):duplicate?w('Review conflicts','Conflicten bekijken'):guide?w('Open guide','Gids openen'):code==='modified'?w('Review differences','Verschillen bekijken'):w('Review installation','Installatie beoordelen')}</button>}
    <button className="btn-link" disabled={src?!!source.busy:!canWrite} onClick={()=>void save(i.reviewed?'reopen':'review',i)}>
      {i.reviewed?w('Reopen','Heropenen'):w('Mark reviewed','Markeren als beoordeeld')}</button>
    </div>
  </div>
 }
 const installedLabel=showVersionReview&&r.installed?w(
  `Installed ${mod.entry.name} ${r.installed}`,
  `Geïnstalleerd: ${mod.entry.name} ${r.installed}`,
 ):null
 return <section className="project-review" data-detail="review" tabIndex={-1}>
  {installedLabel&&<strong>{installedLabel}</strong>}
  {outstanding.length>0&&!later&&<div className="review-box outstanding">
   <strong>{t('release.review')} · {outstanding.length}</strong>
   {outstanding.map(issueRow)}
  </div>}
  {later&&<button className="btn-link" onClick={()=>setLater(false)}>{t('release.review')} · {outstanding.length}</button>}
  {reviewed.length>0&&<details open={!outstanding.length} className="review-box"><summary>{w('Reviewed issues','Beoordeelde problemen')} · {reviewed.length}</summary>{reviewed.map(issueRow)}</details>}
  {showVersionReview&&!!disabled.length&&<div className="review-disabled">
   {disabled.map(f=><div className="review-file" key={f.path} data-state="disabled">
    <code>{f.path}</code><b>{stateLabels.disabled}</b>
   </div>)}
  </div>}
  {showVersionReview&&r.installed!==undefined&&<>
    <div className="review-row review-brief">
     <span>{r.current?t('release.current')+' · ':''}{method}</span>
     <button className="btn-link" onClick={()=>setEditor(!editor)}>{editor?t('common.close'):w('Review installation','Installatie beoordelen')}</button>
    </div>
    <details className="review-evidence" open={editor||undefined}>
     <summary>{w('Version evidence','Versiebewijs')} {r.known&&files.length>0?' · '+matched+' '+w('of','van')+' '+files.length+' '+w('matched','gelijk'):''}</summary>
     <div className="review-body">
      <b>{t('discover.installed')} · {r.installed??t('manage.unknown')}</b>
      <span>{t(download.stale?'release.lastKnown':'release.latest')} · {latest?releaseLabel(latest.version,latest,i18n.language):r.status?.review?.last_release??'—'} {latest&&'('+latest.version+')'}</span>
      <span>{method} {decision&&' · '+new Date(decision.at).toLocaleString()}</span>
      <span>{r.source??mod.source_name} · {r.status?.checked_at?t('usage.checked',{time:new Date(r.status.checked_at*1000).toLocaleString()}):t('usage.unchecked')}</span>
      {latest?.asset.sha256&&<code>SHA-256 · {latest.asset.sha256}</code>}
      <strong>{r.incomplete?w('Check incomplete','Controle onvolledig'):r.missing?w('Incomplete installation','Installatie onvolledig'):!r.known?w('Completeness unknown','Volledigheid onbekend'):w('Installation files','Installatiebestanden')}</strong>
      {files.map(f=><div className="review-file" key={f.path} data-state={f.state}><span title={f.sha256??''}>{f.path} {f.version&&' · '+f.version}</span><b>{stateLabels[f.state]??f.state}</b></div>)}
      {r.plugin.map(p=><div key={p.name} className="review-file"><span>{p.name}</span><b>{p.state==='match'?w('Matches bundle','Komt overeen'):p.state==='missing'?stateLabels.missing:t('release.review')}</b></div>)}
      <div className="review-actions">
       {download.openStaging&&<button className="btn-link" onClick={download.openStaging}>{t('download.openStaging')}</button>}
       <button className="btn-link" onClick={()=>reveal('guide')}>{w('Open installation guide','Installatiegids openen')}</button>
       <button className="btn-link" onClick={rescan}>{w('Rescan files','Bestanden opnieuw scannen')}</button>
      </div>
      {r.decisions.some(d=>d.issue==='version')&&<details><summary>{w('Confirmation history','Bevestigingsgeschiedenis')}</summary>
       {r.decisions.filter(d=>d.issue==='version').map((d,i)=><div key={i}>{new Date(d.at).toLocaleString()} · {d.version} · {d.action==='revoke'?w('Revoked','Ingetrokken'):d.action==='modified'?stateLabels.modified:d.action==='version'?w('Manually set','Handmatig ingesteld'):w('Confirmed by you','Door jou bevestigd')}</div>)}
      </details>}
     </div>
    </details>
    {editor&&<div className="review-box review-body">
     <div className="review-actions">
      {modified?<button disabled={!canWrite||r.missing} className="btn-secondary" onClick={()=>void save('modified')}>{w('Confirm modified installation','Gewijzigde installatie bevestigen')}</button>:
       <button className="btn-secondary" disabled={!canWrite||!eligible} onClick={()=>void save('confirm')}>{w('Confirm up to date','Actueel bevestigen')}</button>}
      {r.previous&&<button className="btn-link" disabled={!canWrite} onClick={()=>void save('revoke')}>{w('Revoke confirmation','Bevestiging intrekken')}</button>}
     </div>
     {download.stale&&<small>{w('Refresh the source before confirming the latest release.','Vernieuw de bron voordat je de nieuwste versie bevestigt.')}</small>}
     <div className="review-actions"><input className="search" maxLength={100} value={manual} aria-label={t('discover.installed')} placeholder={r.installed??'1.0.0'} onChange={e=>setManual(e.target.value)}/>
       <button className="btn-link" disabled={!canWrite||!manual.trim()} onClick={()=>void save('version')}>{w('Set installed version','Geïnstalleerde versie instellen')}</button></div>
     {version&&<div className="review-actions"><select className="select" value={version.version} aria-label={w('Installed release','Geïnstalleerde uitgave')} onChange={e=>setSelected(e.target.value)}>
       {choices.map(c=><option key={c.version}>{c.version}</option>)}</select>
       <button className="btn-link" disabled={!canWrite||download.stale||r.mixed||modified} onClick={()=>void save('identify')}>{w('Identify installed release','Geïnstalleerde uitgave aanwijzen')}</button></div>}
     <div className="review-actions">
      {!download.current&&latest&&download.version===latest.version&&!download.stale&&<button className="btn-link" onClick={download.download}>{w('Download latest release','Nieuwste uitgave downloaden')}</button>}
      <button className="btn-link" onClick={()=>{setLater(true);setEditor(false)}}>{w('Investigate later','Later onderzoeken')}</button>
     </div>
    </div>}
  </>}
  {(error||source.error)&&<p role="alert">{error||source.error?.detail}</p>}
 </section>
}
