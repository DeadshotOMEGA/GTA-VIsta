import {useState} from 'react'
import {useTranslation} from 'react-i18next'
import {api,sourceDisplay,type SourceView} from '../api'
import {useBoot,useManagedFiles,useRefresh} from '../hooks/data'
import {useWords} from '../hooks/projectText'
import type {useSourceRefresh} from '../hooks/sourceRefresh'
import {MatchDialog} from './MatchDialog'

type Refresh=ReturnType<typeof useSourceRefresh>
export function SourceHistory({sources,refresh}:{sources:SourceView[];refresh:Refresh}){
 const w=useWords()
 const hidden=sources.filter(s=>refresh.status(s.id).review?.dismissed)
 if(!hidden.length)return null
 return <details className="review-box dismissed"><summary>{w('Dismissed notifications','Verborgen meldingen')} · {hidden.length}</summary>
 {hidden.map(s=>{
   const r=refresh.status(s.id)
   return <div className="review-row" key={s.id}>
     <div><b>{sourceDisplay(s.name)}</b> · {r.message}<div className="muted small">{new Date(r.review!.dismissed!).toLocaleString()}</div></div>
     <button className="btn-link" disabled={!!refresh.busy} onClick={()=>void refresh.decide([s.id],'restore')}>{w('Restore','Herstellen')}</button>
   </div>
 })}
 </details>
}

export function LinkSource({source}:{source:SourceView}){
 const w=useWords()
 const game=useBoot().data?.active
 const available=useManagedFiles().data?.filter(f=>!f.link&&!f.project_link&&f.sha256&&!f.changed&&f.evidence!=='vista')??[]
 const [paths,setPaths]=useState<string[]>([])
 const [open,setOpen]=useState(false)
 const refresh=useRefresh()
 const files=available.filter(f=>paths.includes(f.path)).map(f=>({path:f.path,sha256:f.sha256!}))
 if(!game||!source.project)return null
 return <details className="source-link">
  <summary>{w('Link installed files','Geïnstalleerde bestanden koppelen')}</summary>
  {!available.length&&<p>{w('No unlinked files found.','Geen ongekoppelde bestanden gevonden.')}</p>}
  {available.map(f=><label className="review-row" key={f.path}><input type="checkbox" checked={paths.includes(f.path)}
   onChange={e=>setPaths(e.target.checked?[...paths,f.path]:paths.filter(p=>p!==f.path))}/>{f.path}</label>)}
  <button className="btn-secondary" disabled={!files.length} onClick={()=>setOpen(true)}>{w('Review link','Koppeling beoordelen')}</button>
  {open&&<MatchDialog group={{files,name:source.name,url:source.project,version:null,installerUrl:null,method:'manual',saved:false,changed:false}}
   onClose={()=>setOpen(false)} onChecked={()=>{}} onSave={async link=>{
    await api.saveProjectMatch(game,source.project!,files,link);setPaths([]);setOpen(false);refresh()
   }}/>}
 </details>
}

export function SourceRow({source,refresh}:{source:SourceView;refresh:Refresh}){
 const {t}=useTranslation()
 const w=useWords()
 const {id,project}=source
 const s=refresh.status(id)
 const accepted=s.review?.reviewed
 return <section className="review-box source-review" data-level="3">
   <div className="review-row">
    <div><strong>{sourceDisplay(source.name)}</strong> · <b style={{color:'var(--priority)'}}>{w('Low','Laag')}</b> · {s.message}
     <div className="small muted">{s.review?.last_release} {s.info}</div>
     {accepted&&<small>{w('Reviewed','Beoordeeld')} · {new Date(accepted).toLocaleString()}</small>}
    </div>
    <div className="review-actions">
     {project&&<button className="btn-link" onClick={()=>void api.openLink(project)}>{w('Open repository','Repository openen')}</button>}
     <button className="btn-link" disabled={!!refresh.busy} onClick={()=>void refresh.decide([id],accepted?'reopen':'review')}>{accepted?w('Reopen','Heropenen'):w('Mark reviewed','Markeren als beoordeeld')}</button>
     <button className="btn-secondary" disabled={s.blocked||!!refresh.busy} onClick={()=>void refresh.retry(id)}>{t('common.tryAgain')}</button>
    </div>
   </div>
   <LinkSource source={source}/>
 </section>
}
