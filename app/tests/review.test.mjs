import assert from 'node:assert/strict'
import test from 'node:test'
import {projectReview,packageChange,sourceNeedsReview} from '../src/review.ts'
import {releaseState,availableVersions,releaseLabel} from '../src/releases.ts'
import {matchingDependencyWarnings} from '../src/details.ts'
import {portableVersion} from '../src/portable.ts'
import {matchesAsset,releaseSteps} from '../src/library.ts'
const sha='a'.repeat(64),old='b'.repeat(64),url='https://github.com/demo/remove'
const release={version:'release',released:'2026-12-21',asset:{url:url+'/releases/download/release/remove.dll',size:500,sha256:sha}}
const mod={key:'demo',entry:{homepage:url,versions:[release]}}
const file={link:{url},name:'remove.dll',path:'{mods}/remove.dll',enabled:true,sha256:sha,candidates:[],installed_version:'release'}
const base={mod,rows:[file],ready:true,installed:'release',saved:[]}
const run=(patch={})=>projectReview({...base,...patch})
const unknown={...file,sha256:old}
const decision=(review,action,extra={})=>({project:review.project,issue:'version',action,stamp:review.fileKey,files:review.binding,version:'release',release:review.ref,at:'test',...extra})
const book=(...decisions)=>({reviews:{decisions,revision:1}})
const pkg={key:'demo',id:'a',version:'release',digest:old,payloads:{'mods/remove.dll':old},size:500,url:release.asset.url,status:'staged'}

test('release review verifies nested scripts at the active loader path',()=>{
 const path='{exe}/custom/scripts/lib/helper.luau'
 const support={path,sha256:sha,enabled:true,role:'support'}
 const saved=[{...pkg,payloads:{'mods/remove.dll':sha,'scripts/lib/helper.luau':sha}}]
 const review=(...files)=>run({saved,inventory:{
   files,warnings:[],conflicts:[],roots:{script_token:'{exe}/custom/scripts'},
 }})
 assert.equal(review(support).files.find(f=>f.path===path).state,'verified')
 assert.equal(review({...support,sha256:old}).files.find(f=>f.path===path).state,'modified')
 assert.equal(review({...support,enabled:false}).files.find(f=>f.path===path).state,'missing')
 assert.equal(review({...support,path:'{exe}/scripts/lib/helper.luau'}).files.find(f=>f.path===path).state,'missing')
})

test('PR31 exact primary establishes current, even with a generic tag',()=>{
 const r=run()
 assert.equal(r.method,'exact')
 assert.equal(r.current,true)
 assert.equal(r.verified,1)
 assert.equal(releaseState({review:r,installed:'release',version:'release'},'works',false,false),'current')
 assert.equal(releaseSteps({review:r,installed:'release',version:'release'},'works',true).final,'reinstall')
 assert.match(releaseLabel('release',release),/Release · Dec 21, 2026/)
 const absent=run({installed:undefined,rows:[],saved:[pkg]})
 assert.equal(absent.current,false)
 assert.equal(absent.installed,undefined)
 assert.equal(run({rows:[{...file,path:'{mods}/UiKit.dll'}]}).current,false)
})
test('PR31 explicit confirmation is reversible, file specific and independent of alias',()=>{
 const r=run({rows:[unknown]})
 assert.equal(r.outstanding[0].code,'compare')
 const d=decision(r,'confirm')
 const history=book(d)
 assert(run({history,rows:[unknown],mod:{...mod,entry:{...mod.entry,name:'Custom'}}}).current)
 assert.equal(run({history:book(decision(r,'revoke'),d),rows:[unknown]}).current,false)
 const changed=run({history,rows:[{...unknown,sha256:'f'.repeat(64)}]})
 assert.equal(changed.outstanding[0].code,'modified')
 assert.equal(run({history:book(decision(changed,'modified')),rows:[{...unknown,sha256:'f'.repeat(64)}]}).method,'modified')
 assert(!run({history,rows:[],ready:false}).outstanding.length)
})
test('PR31 identical tag replacement keeps previous receipts and alerts on ambiguous metadata',()=>{
 const r=run({rows:[unknown],saved:[pkg]})
 assert(r.replacement)
 assert.equal(r.outstanding[0].code,'replacement')
 assert(!matchesAsset(pkg,'demo',release))
 assert.equal(packageChange(pkg,release),'replaced')
 const sameSize={...release,asset:{...release.asset,sha256:''},identity:{asset_id:3}}
 const prev={...pkg,identity:{asset_id:2}}
 assert.equal(packageChange(prev,sameSize),'uncertain')
 assert(!matchesAsset(prev,'demo',sameSize))
 assert(matchesAsset({...prev,identity:{asset_id:3}},'demo',sameSize))
})
test('PR31 designation and chronology beat arbitrary text sorting',()=>{
 const rows=[{version:'zzz',released:'2023'},{version:'aaa',released:'2026'}]
 assert.equal(availableVersions({versions:rows})[0].version,'aaa')
 rows[0].identity={designated:true}
 assert.equal(availableVersions({versions:rows})[0].version,'zzz')
 assert.equal(availableVersions({versions:[{version:'v1.4'},{version:'1.4.0-rc1'}]})[0].version,'v1.4')
})
test('PR31 separate completeness, version, inspection and acceptance',()=>{
 const files=[{...file,change:'verified'},{path:'{mods}/helper.dll',change:'missing',sha256:null}]
 const history={checks:[{project:url,files,source:'manifest'}]}
 const r=run({history})
 assert(r.missing&&r.current)
 const issue=r.outstanding[0]
 assert.equal(issue.code,'missing')
 history.reviews=book(decision(r,'review',{issue:'missing',stamp:issue.stamp})).reviews
 const accepted=run({history})
 assert(!accepted.outstanding.length&&accepted.missing)
 files[1].change='unreadable'
 assert(run({history}).incomplete&&!run({history}).missing)
 assert(!run({rows:[unknown]}).known)
})
test('PR31 zip payload comparisons, shared dependencies and mixed versions',()=>{
 const zip={...release,asset:{...release.asset,url:url+'/demo.zip'}}
 const archive={...pkg,url:zip.asset.url,digest:sha,payloads:{'mods/remove.dll':sha,'optional/plugins/demo.asi':sha,'mods/UiKit.dll':old}}
 const r=run({mod:{...mod,entry:{...mod.entry,versions:[zip]}},saved:[archive]})
 assert.equal(r.method,'package')
 assert.equal(r.files.length,1)
 const helper={...file,installed_version:'2',path:'{mods}/Helper.dll'}
 assert(run({rows:[file,helper]}).mixed)
 assert(!run({rows:[file,{...helper,path:'{mods}/UiKit.dll'}]}).mixed)
 assert(!run({rows:[file,{...helper,installed_version:'1'}],installed:'1'}).current)
})
test('PR31 outstanding source threshold, urgency and reviewed warnings',()=>{
 assert(!sourceNeedsReview({review:{problem:'server',failures:2}}))
 assert(sourceNeedsReview({review:{problem:'server',failures:3}}))
 assert(sourceNeedsReview({review:{problem:'missing_release',failures:0}}))
 const args={fit:{fit:'broken'},blocked:true,warning:'Withdrawn',status:{review:{problem:'server',failures:3}}}
 const r=run(args)
 assert.deepEqual(r.outstanding.map(i=>i.severity),[0,0,1,3])
 const reviewed=run({...args,history:book(decision(r,'review',{issue:'safety',stamp:r.issues[0].stamp}))})
 assert.equal(reviewed.issues.length,4)
 assert.equal(reviewed.outstanding.length,3)
 assert.equal(releaseState({review:reviewed,installed:'release',version:'release'},'broken',false,false),'incompatible')
})
test('PR31 portable app evidence remains independent of game plugin observations',()=>{
 const app={project:'https://github.com/Matotoru/LootGoblinTracker',method:'portable_plugins',active:{},current_hash:old,games:{game:true},bundle:{'auto_tracker.luau':sha,'auto_tracker.asi':sha,'scripthookvi.dll':sha}}
 const inventory={warnings:[],conflicts:[],roots:{},files:[{name:'auto_tracker.luau',sha256:sha,eligible:true},{name:'auto_tracker.asi',sha256:old,loader:'shvi',eligible:true}]}
 const r=run({inventory,game:'game',app})
 assert.equal(r.files.length,0)
 assert.deepEqual(r.plugin.map(p=>p.state),['match','different','missing'])
 assert.equal(r.outstanding[0].code,'plugins')
})

test('PR31 identified older releases survive refreshing and keep an ordinary update',()=>{
 const older={...release,version:'1.0'},newer={...release,version:'1.1'}
 const input={rows:[unknown],installed:null,mod:{...mod,entry:{...mod.entry,versions:[older,newer]}}}
 const result=run(input)
 const history=book(decision(result,'identify',{version:'1.0',release:JSON.stringify(['1.0',sha])}))
 const r=run({...input,history})
 assert.equal(r.method,'identify')
 assert.equal(r.installed,'1.0')
 assert.equal(r.outstanding.length,0)
 assert.equal(releaseState({review:r,installed:r.installed,version:'1.1'},'works',false,false),'update')
})
test('PR31 prior confirmed content detects replacement without a surviving stage',()=>{
 const original=run({rows:[unknown]})
 const history=book(decision(original,'confirm',{release:JSON.stringify(['release',old])}))
 const updated=run({rows:[unknown],history})
 assert(updated.replacement)
 assert.equal(updated.outstanding[0].code,'replacement')
 const metadata=run({rows:[unknown],history:book(decision(original,'confirm')),mod:{...mod,entry:{...mod.entry,versions:[{...release,changelog:{en:'new notes'}}]}}})
 assert(metadata.current)
})
test('PR31 compatible shared file does not change the project or invalidate its review',()=>{
 const path='{mods}/UiKit.dll'
 const history={checks:[{project:url,source:'installer',files:[{...file,change:'verified'},{path,sha256:old,change:'modified',shared:true}]}]}
 const r=run({history,compatible:[{path,version:'1.1.2'}]})
 assert.equal(r.files[1].version,'1.1.2')
 assert.equal(r.files[1].state,'compatible')
 assert(!r.binding[path])
 assert.equal(r.outstanding.length,0)
 assert(r.current)
})
test('PR31 low confidence locations, outages and reviewed conflicts stay out of counts',()=>{
 assert(!sourceNeedsReview({review:{problem:'rate_limited',failures:3}}))
 const pkg2={...pkg,payloads:{'mods/remove.dll':sha,'plugins/choice.asi':old}}
 const inventory={warnings:[],files:[],conflicts:[{id:'one',a:file.path,b:'x',reviewed:true}]}
 assert(!run({saved:[pkg2],inventory}).missing)
 assert.equal(run({inventory}).outstanding.length,0)
 inventory.conflicts[0].reviewed=false
 const r=run({inventory})
 assert.equal(r.outstanding[0].code,'duplicate')
 assert(!run({rows:[unknown],installed:null,pinned:true,inventory:{...inventory,conflicts:[]}}).outstanding.length)
})

test('VISE shows verified disabled evidence and explains an older manual version',()=>{
 const homepage='https://github.com/letilav0/VISE'
 const version='1.2.2'
 const latest={version:'1.2.6',asset:{url:homepage+'/bundle.zip',size:99}}
 const path='{exe}/plugins/.disabled/vise-mnk.asi'
 const choice={project:homepage.toLowerCase(),issue:'version',action:'version',at:'test',version:'v1.2.0',stamp:'old',files:{}}
 const checks=[{project:homepage,version,verified_version:true,source:'.vise-install-manifest.json',files:[
   {path,sha256:sha,previous_sha256:sha,change:'disabled'},
 ]}]
 const input={...base,mod:{key:'vise',entry:{homepage,versions:[latest]}},installed:version,rows:[]}
 const review=(...decisions)=>projectReview({...input,history:{...book(...decisions),checks}})
 const stale=review(choice)
 assert.deepEqual(stale.issues.map(i=>i.code),['staleVersion'])
 assert.deepEqual(stale.staleVersion,{saved:'v1.2.0',detected:version})
 assert.equal(stale.files[0].state,'disabled')
 assert.equal(stale.binding[path],sha)
 assert.deepEqual(review({...choice,action:'revoke'},choice).issues,[])
 assert.deepEqual(review({...choice,version,stamp:stale.fileKey,files:stale.binding},choice).issues,[])
})

test('file acknowledgments persist across catalog releases and reopen when affected evidence changes',()=>{
 const paths=['{mods}/required.dll','{mods}/changed.dll','{mods}/unrelated.dll']
 const required={path:paths[0],sha256:null,previous_sha256:sha,change:'missing'}
 const modified={path:paths[1],sha256:old,previous_sha256:sha,change:'modified'}
 const unrelated={path:paths[2],sha256:old,previous_sha256:old,change:'verified'}
 const newer={...mod,entry:{...mod.entry,versions:[{...release,version:'2.0.0'}]}}
 const review=(files,decisions=[],project=mod)=>run({
   mod:project,rows:[],installed:'1.0.0',
   history:{...book(...decisions),checks:[{project:url,files,source:'Installer manifest'}]},
 })
 const first=review([required,modified,unrelated])
 assert.deepEqual(first.issues.map(i=>[i.code,i.files.map(f=>f.path)]),[
   ['missing',[paths[0]]],['modified',[paths[1]]],
 ])
 const acknowledged=first.issues.map(i=>({
   project:first.project,issue:i.code,action:'review',stamp:i.stamp,at:'test',files:first.binding,release:first.ref,
 }))
 const unchanged=review([required,modified,{...unrelated,sha256:sha}],acknowledged,newer)
 assert.deepEqual(unchanged.outstanding,[])
 const changed=review([{...required,previous_sha256:old},{...modified,sha256:'f'.repeat(64)},unrelated],acknowledged,newer)
 assert.deepEqual(changed.outstanding.map(i=>i.code),['missing','modified'])
})

test('portable applications use observed versions and report only comparable newer releases',()=>{
 const observed=portableVersion({owner:'application',evidence:'receipt',version:'1.7.3',observed_version:'1.7.8'})
 assert.equal(observed,'1.7.8')
 assert.equal(portableVersion({owner:'application',evidence:'receipt',version:'1.7.3'}),null)
 assert.equal(portableVersion({owner:'assisted',evidence:'receipt',version:'1.7.3'}),'1.7.3')
 const d={portableApplication:true,installed:observed,version:'v1.7.8'}
 assert.equal(releaseState(d,'works',false,false),'portable')
 assert.equal(releaseState({...d,version:'nightly'},'works',false,false),'portable')
 assert.equal(releaseState({...d,version:'app-v1.7.9'},'works',false,false),'update')
 assert.equal(releaseState({...d,version:'v1.7.9'},'works',false,true),'portable')
 assert.equal(releaseState({...d,installed:null,version:'v1.7.9'},'works',false,false),'portable')
 const r=run({portableApplication:true,installed:null,rows:[file],
   app:{active:{},changed:true,owner:'application'},warning:'Author safety notice'})
 assert.deepEqual(r.issues.map(i=>i.code),['safety'])
})

test('archive identification excludes shared hashes contradicted by an installed release-specific file',()=>{
 const distinct='c'.repeat(64), shared='d'.repeat(64)
 const latest={...release,version:'2.0.0',asset:{url:url+'/new.zip',sha256:sha,size:500}}
 const earlier={...pkg,version:'1.0.0',url:url+'/old.zip',payloads:{'mods/remove.dll':old,'mods/Shared.asi':shared}}
 const newer={...pkg,version:latest.version,url:latest.asset.url,digest:sha,payloads:{'mods/remove.dll':distinct,'mods/Shared.asi':shared}}
 const project={...mod,entry:{...mod.entry,versions:[latest]}}
 const sharedFile={...file,path:'{mods}/Shared.asi',sha256:shared,installed_version:null}
 const checks=[{project:url,source:'Tracked installation',version:'0.9.0',files:[
   {...file,sha256:old,previous_sha256:'e'.repeat(64),change:'modified'},
   {...sharedFile,previous_sha256:'e'.repeat(64),change:'modified'},
 ]}]
 const matched=run({mod:project,installed:'1.0.0',saved:[earlier,newer],rows:[{...file,sha256:old,installed_version:'1.0.0'},sharedFile],history:{checks}})
 assert.equal(matched.installed,'1.0.0')
 assert.equal(matched.method,'package')
 assert(!matched.issues.length)
 assert.equal(releaseSteps({review:matched,hasGame:true,version:latest.version,installed:matched.installed,current:newer},'works',true).final,'update')

 const ambiguous=run({mod:project,installed:null,saved:[earlier,newer],rows:[sharedFile]})
 assert.equal(ambiguous.installed,null)
 assert(!ambiguous.current)
 const contradicted=run({mod:project,installed:'1.0.0',saved:[newer],rows:[{...file,sha256:old,installed_version:'1.0.0'},sharedFile]})
 assert.equal(contradicted.installed,'1.0.0')
 assert(!contradicted.current)
})

test('dependency advice applies only to a matching installed component version',()=>{
 const vise={component:'vise',version:'0.9.0',text:'Do not use VISE 0.9.0'}
 const shvi={component:'shvi',version:'0.4.0',text:'Do not use ScriptHook VI 0.4.0'}
 const report=(...components)=>({components})
 assert.deepEqual(matchingDependencyWarnings([vise,shvi],report({id:'vise',version:'1.2.2',status:'detected'})),[])
 assert.deepEqual(matchingDependencyWarnings([vise,shvi],report({id:'shvi',version:'v0.4.0',status:'loaded'})),[shvi])
 assert.deepEqual(matchingDependencyWarnings([vise],report({id:'vise',version:'0.9.0',status:'disabled'})),[])
 assert.deepEqual(matchingDependencyWarnings([vise],undefined),[])
})
