import type {CatalogMod, ManagedItem, ModVersion, PackageInfo, RepositoryLinks, Fit} from './api'
import type {Inventory} from './frameworks'
import type {InstallationReport} from './installation'
import type {SourceStatus} from './network'
import type {AppRecord} from './portable'
import {canonicalProject, projectVersion} from './manage.ts'
import {compareReleases, latestVersion} from './releases.ts'
import {matchesAsset} from './library.ts'
import {pluginChecks} from './portable.ts'
import {pathKey} from './diagnostics.ts'

export type IssueCode='safety'|'incompatible'|'dependency'|'duplicate'|'missing'|'modified'|'staleVersion'|'unknown'|'ahead'|'mixed'|'compare'|'replacement'|'source'|'plugins'|'different'
export type Action='confirm'|'version'|'identify'|'modified'|'review'|'reopen'|'revoke'
export type ReviewDecision={project:string;issue:string;action:Action;at:string;version?:string|null;stamp:string;release?:string|null;files:Record<string,string|null>}
export type ReviewIssue={code:IssueCode;stamp:string;severity:number;reviewed?:string|null;files?:FileCheck[]}
export type FileCheck={path:string;state:string;sha256:string|null;version?:string|null;shared?:boolean;expected?:string|null}
export type VersionEvidence='exact'|'package'|'manual'|'number'|'unknown'|'confirm'|'modified'|'identify'|'mixed'
type Input={
 mod:CatalogMod;rows:ManagedItem[];history?:InstallationReport;inventory?:Inventory;links?:RepositoryLinks[]
 saved:readonly PackageInfo[];portableApplication?:boolean;installed?:string|null;status?:SourceStatus;fit?:Fit;blocked?:boolean;pinned?:boolean
 compatible?:{path:string;version:string}[];app?:AppRecord;game?:string;ready:boolean;dependencies?:string;warning?:string
}
export function sourceNeedsReview(s?:SourceStatus){
 const r=s?.review
 return !!r?.problem && (r.problem==='missing_release'||r.failures>=3&&!['network','rate_limited','timeout','no_releases','unsupported_download'].includes(r.problem))
}
const base=(s:string)=>s.split('/').pop()!.toLowerCase()
const helper=(s:string)=>/^(uikit\.dll|0-wardrobestudiorow\.asi|wardrobestudioarchives\.dll|xinput1_4\.dll|scripthookvi\.dll|vicehook\.dll)$/i.test(base(s))
const same=(a?:string|null,b?:string|null)=>!!a&&!!b&&(a===b||compareReleases(a,b)===0)
const validHash=(s?:string|null)=>!!s&&/^[a-f\d]{64}$/i.test(s)
// This short key is for grouping UI acknowledgements. File decisions compare every full hash too.
function stamp(input:unknown){
 const s=JSON.stringify(input)
 let a=2166136261,b=5381
 for(let i=0;i<s.length;i++){a=Math.imul(a^s.charCodeAt(i),16777619);b=Math.imul(b,33)^s.charCodeAt(i)}
 return a.toString(36)+'.'+b.toString(36)
}
export function releaseKey(v?:ModVersion){
 return v && JSON.stringify([v.version,v.asset.sha256?.toLowerCase()||[v.identity?.asset_id,v.identity?.uploaded,v.asset.size,v.asset.url.split('?')[0]]])
}
export function packageChange(p:PackageInfo,v:ModVersion){
 if(!same(p.version,v.version))return
 if(validHash(v.asset.sha256)) return p.digest.toLowerCase()===v.asset.sha256.toLowerCase()?'same':'replaced'
 if(p.identity&&v.identity&&(p.identity.asset_id!==v.identity.asset_id||p.identity.uploaded!==v.identity.uploaded))return 'uncertain'
 if(v.asset.size && p.size && v.asset.size!==p.size)return 'uncertain'
}

export function projectReview(input:Input){
 const {mod,links,history,inventory,saved,status,fit,app,game,ready}=input
 const project=canonicalProject(mod.entry.homepage,links)??mod.key
 const belongs=(url?:string|null)=>!!url&&canonicalProject(url,links)===project
 const latest=latestVersion(mod.entry)
 const ref=releaseKey(latest)
 const decisions=history?.reviews?.decisions.filter(d=>d.project===project||belongs(d.project))??[]
 const last=decisions.find(d=>d.issue==='version')
 const prev=last?.action==='revoke'?undefined:last
 const portable=!!app?.active||!!input.portableApplication
 const owned=inventory?.files.filter(f=>f.owner===mod.key||belongs(f.project))??[]
 const rows=portable?[]:input.rows.filter(f=>{
   const link=f.project_link??f.link
   if(link)return belongs(link.url)
   const verified=f.candidates.filter(c=>c.reason==='hash'||c.reason==='manifest')
   return owned.some(o=>o.path===f.path)||!!verified.length&&verified.every(c=>belongs(c.url))
 })
 const check=!portable?history?.checks?.find(c=>belongs(c.project)):undefined
 const sharedPaths=new Set(check?.files.filter(f=>f.shared).map(f=>f.path.toLowerCase()))
 const candidates=rows.filter(f=>!helper(f.path)&&!sharedPaths.has(f.path.toLowerCase()))
 const ver=(f:ManagedItem)=>f.changed?null:projectVersion(f)
 const versions:string[]=[]
 for(const f of candidates){const v=ver(f);if(v&&!versions.some(n=>same(n,v)))versions.push(v)}
 const files:FileCheck[]=check?.files.map(f=>({path:f.path,state:f.change,sha256:f.sha256,shared:f.shared,expected:f.previous_sha256}))??[]
 const packageCandidates=candidates.filter(f=>f.enabled&&!!f.sha256)
 const hashesFor=(p:PackageInfo,path:string)=>{
   const payloads=Object.entries(p.payloads??{}).filter(([name])=>base(name)===base(path)).map(([,hash])=>hash)
   if(payloads.length)return payloads
   if(/\.(dll|asi|luau|rpf|pak)([?#]|$)/i.test(p.url)&&base(p.filename??p.url)===base(path))return [p.digest]
   return []
 }
 const packageMatches=(p:PackageInfo,path:string,sha256?:string|null)=>
   !!sha256&&hashesFor(p,path).some(hash=>hash.toLowerCase()===sha256.toLowerCase())
 const tied=saved.filter(p=>portable?app?.active?.receipt===p.id:
   packageCandidates.some(f=>packageMatches(p,f.path,f.sha256)))
 const compatiblePackages=tied.filter(p=>portable||packageCandidates.every(f=>{
   const hashes=hashesFor(p,f.path)
   return !hashes.length||hashes.some(hash=>hash.toLowerCase()===f.sha256?.toLowerCase())
 }))
 const distinct=compatiblePackages[0]
 const verifiedPackage=distinct&&!app?.changed
   &&compatiblePackages.every(p=>same(p.version,distinct.version))
   &&(portable||versions.every(v=>same(v,distinct.version))
     &&(!check?.verified_version||same(check.version,distinct.version)))
   ? compatiblePackages.find(p=>latest&&matchesAsset(p,mod.key,latest))??distinct : undefined
 const primary=latest?.asset.sha256?.toLowerCase()
 const direct=!!latest && validHash(primary)&&/\.(dll|asi|luau|pak|rpf)([?#]|$)/i.test(latest.asset.url)
 const exact=direct && (portable ? app?.current_hash===primary : candidates.some(f=>f.sha256?.toLowerCase()===primary)||files.some(f=>!f.shared&&f.sha256===primary))
 const archive=!!(latest&&verifiedPackage&&matchesAsset(verifiedPackage,mod.key,latest)
   &&compatiblePackages.every(p=>p.digest===verifiedPackage.digest))
 const mixed=versions.length>1&&!portable
 let installed=mixed?null:input.installed
 if(!input.portableApplication&&ready&&!mixed){
   if(exact)installed=latest!.version
   else if(verifiedPackage)installed=verifiedPackage.version
 }
 if(ready&&installed===undefined&&rows.some(f=>f.changed||f.link||f.project_link))installed=null
 const detected=exact?latest?.version:verifiedPackage?.version??(check?.verified_version?check.version:undefined)
 if(ready&&!mixed&&installed===undefined&&detected)installed=detected
 const hasInstall=installed!==undefined
 const pkg=verifiedPackage??tied.find(p=>same(p.version,installed))
 const required=Object.entries(pkg?.payloads??{}).filter(([p])=>/\.(asi|dll|luau)$/i.test(p)&&!/(^|\/)(optional|extras?|alternatives?|tools?|sdk|examples?|installer|larp|vodka)(\/|$)/i.test(p))
 const destinations=new Set(required.map(([p])=>p.match(/(?:^|\/)(mods|plugins|scripts)\//i)?.[1]?.toLowerCase()))
 const ambiguous=destinations.has('mods')&&destinations.has('plugins')&&!project.endsWith('/wardrobe-studio')
 const inferred=!!pkg&&!portable&&!ambiguous&&required.length>0&&required.every(([p])=>/(^|\/)(mods|plugins|scripts)\//i.test(p)||rows.some(f=>base(f.path)===base(p))||helper(p))&&new Set(required.map(([p])=>base(p))).size===required.length
 if(inferred&&(!check||check.source.startsWith('Package receipt'))){
   for(const [p,h] of required){
     const token=p.match(/(?:^|\/)(mods|plugins|scripts)\/(.+)$/i)
     const nestedScript=token?.[1].toLowerCase()==='scripts'&&token[2].includes('/')
     const dest=token?(token[1].toLowerCase()==='mods'?'{mods}/':nestedScript&&inventory?.roots?.script_token
       ?inventory.roots.script_token+'/':'{exe}/'+token[1].toLowerCase()+'/')+token[2]:undefined
     const matches=(f:{path:string})=>nestedScript
       ? pathKey(f.path)===pathKey(dest!)
       : base(f.path)===base(p)
     if(files.some(matches)||helper(p)&&!(/wardrobe-studio$/i.test(project)&&base(p)!=='uikit.dll'))continue
     const hit=rows.find(f=>matches(f)&&(!nestedScript||f.enabled))??inventory?.files.find(f=>matches(f)&&(!nestedScript||f.enabled))
     if(hit||dest)files.push({path:hit?.path??dest!,sha256:hit?.sha256??null,expected:h,state:!hit?ready&&inventory&&!inventory.warnings.length?'missing':'unreadable':!hit.sha256?'unreadable':h===hit.sha256?'verified':'modified'})
   }
 }
 for(const row of rows){
   const old=files.find(f=>f.path.toLowerCase()===row.path.toLowerCase())
   if(old){old.version=ver(row);continue}
   files.push({path:row.path,version:ver(row),sha256:row.sha256,state:!row.sha256?'unreadable':row.changed?'modified':exact&&row.sha256===primary?'verified':'present'})
 }
 for(const f of files){
    if(!portable&&verifiedPackage&&f.state==='modified'&&!f.shared&&packageMatches(verifiedPackage,f.path,f.sha256)){
       f.state='verified'
       f.expected=f.sha256
    }
    const dep=input.compatible?.find(c=>c.path.toLowerCase()===f.path.toLowerCase())
    if(dep && f.shared && f.sha256){
       f.version=dep.version
       if(f.state==='modified')f.state='compatible'
    }
 }
 const binding=Object.fromEntries(files.filter(f=>!f.shared&&f.state!=='unreadable').map(f=>[f.path,f.sha256]).sort(([a],[b])=>a!.localeCompare(b!)))
 const application=app?.active && app.current_hash?[app.id,app.current_hash]:undefined
 const fileKey=stamp([binding,app?.active?.root,app?.active?.exe,app?.active?.receipt,application])
 const incomplete=!!check?.incomplete||!!inventory?.warnings.length||!ready||files.some(f=>f.state==='unreadable')
 const missing=files.some(f=>f.state==='missing')
 const missingFiles=files.filter(f=>f.state==='missing')
 const changedFiles=files.filter(f=>!f.shared&&f.state==='modified')
 const staleVersion=ready&&!mixed&&detected&&prev?.action==='version'&&prev.version&&!same(prev.version,detected)
   ? { saved:prev.version, detected } : undefined
 const old=prev&&prev.stamp===fileKey&&JSON.stringify(Object.entries(prev.files).sort())===JSON.stringify(Object.entries(binding).sort())?prev:undefined
 const stillAvailable=!!old?.release&&mod.entry.versions.some(v=>v.available!==false&&releaseKey(v)===old.release)
 const decision=!staleVersion&&old&&(!old.release||old.release===ref||stillAvailable)?old:undefined
 const priorDigest=(()=>{try{const [tag,digest]=JSON.parse(old?.release??'[]');return tag===latest?.version && typeof digest==='string' && validHash(digest)?digest:null}catch{return null}})()
 if(staleVersion)installed=staleVersion.detected
 else if(!input.portableApplication&&hasInstall&&!mixed&&old?.version&&!(exact||verifiedPackage))installed=old.version
 const accepted=decision?.action==='confirm'||decision?.action==='modified'||decision?.action==='identify'&&!!decision.release
 const selected=latest?.version
 const replacement=!!latest&&!mixed&&!exact&&!archive&&same(installed,selected)&&(tied.some(p=>packageChange(p,latest)==='replaced') || !!priorDigest&&!!primary&&validHash(primary)&&primary!==priorDigest)
 const uncertainAsset=!!latest&&!exact&&!archive&&same(installed,selected)&&tied.some(p=>packageChange(p,latest)==='uncertain')
 const difference=installed&&selected?compareReleases(selected,installed):null
 const contradicted=!!prev&&!old&&!incomplete&&!staleVersion&&!exact&&!verifiedPackage
 if(contradicted){
   for(const f of files){
     const prior=prev.files[f.path]
     if(!f.shared&&f.sha256&&prior&&f.sha256!==prior&&!changedFiles.includes(f))changedFiles.push({...f,expected:prior})
   }
 }
 const changed=changedFiles.length>0||!!app?.changed
 const uncertain=!mixed&&!replacement&&hasInstall&&(!accepted&&(changed||contradicted||uncertainAsset||!!old?.release&&!stillAvailable&&old.release!==ref&&same(installed,selected)))&&!exact&&!archive
 const current=ready&&!!latest&&hasInstall&&!mixed&&!replacement&&!uncertain&&(exact||archive||difference===0||accepted&&same(installed,selected))
 const method:VersionEvidence=mixed?'mixed':exact?'exact':verifiedPackage?'package':decision?.action==='modified'?'modified':decision?.action==='identify'?'identify':decision?.action==='confirm'?'confirm':decision?'manual':difference!==null?'number':'unknown'
 const conflicts=inventory?.conflicts.filter(c=>files.some(f=>f.path===c.a||f.path===c.b))??[]
 const plugin=pluginChecks(app,inventory,game)
 const issues:ReviewIssue[]=[]
 const add=(code:IssueCode,severity:number,data:unknown,affected?:FileCheck[],legacy?:(d:ReviewDecision)=>unknown)=>{
   const key=stamp([code,data])
   const d=decisions.find(d=>d.issue===code)
   const matches=d?.stamp===key||!!d&&!!legacy&&d.stamp===stamp([code,legacy(d)])
   const reviewed=code==='source'?status?.review?.reviewed:d?.action==='review'&&matches?d.at:undefined
   issues.push({code,severity,stamp:key,reviewed,files:affected})
 }
 if(input.warning)add('safety',0,[ref,input.warning])
 if(hasInstall&&['broken','impossible'].includes(fit?.fit??''))add('incompatible',0,[game,fit,ref])
 if(hasInstall&&input.blocked)add('dependency',1,input.dependencies)
 if(conflicts.some(c=>!c.reviewed))add('duplicate',1,conflicts.map(c=>c.id))
 const fileEvidence=(affected:FileCheck[])=>affected.map(f=>[f.path,f.expected??null,f.sha256]).sort(([a],[b])=>a!.localeCompare(b!))
 if(missing&&!incomplete)add('missing',1,fileEvidence(missingFiles),missingFiles,d=>[d.release,fileKey,missingFiles.map(f=>f.path)])
 if(!input.portableApplication&&plugin.some(f=>['different','missing','inactive'].includes(f.state)))add('plugins',1,plugin.map(p=>[p.name,p.state,p.file?.sha256]))
 if(!input.portableApplication&&ready&&hasInstall){
   if(mixed)add('mixed',2,[versions,fileKey])
   else if(replacement)add('replacement',2,[fileKey,ref])
   else if(changed&&(contradicted||!accepted))
     add('modified',2,[fileEvidence(changedFiles),app?.changed?application:null],changedFiles,d=>[fileKey,d.release])
   else if(uncertain)add('different',2,fileKey,undefined,d=>[fileKey,d.release])
   else if(!staleVersion&&!current&&!input.pinned){
     if(!installed)add('unknown',2,fileKey)
     else if(latest&&difference===null)add('compare',2,[fileKey,ref,installed])
     else if(difference!==null&&difference<0)add('ahead',2,[fileKey,ref,installed])
   }
   if(staleVersion)add('staleVersion',2,staleVersion)
 }
 if(sourceNeedsReview(status))add('source',3,status?.review?.occurrence)
 const outstanding=issues.filter(i=>!i.reviewed)
 const verified=files.filter(f=>f.state==='verified').length
 return {warning:input.warning,application,project,latest,ref,installed,files,binding,fileKey,current,method,mixed,versions,uncertain,replacement,previous:prev,decision,decisions,staleVersion,issues,outstanding,plugin,missing,incomplete,verified,known:!!check&&!check.source.startsWith('Package receipt')||inferred||exact,source:check?.source,status,ready}
}
export type ProjectReview=ReturnType<typeof projectReview>
