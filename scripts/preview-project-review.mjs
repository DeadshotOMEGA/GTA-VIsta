// Synthetic responses only. The fixture is serialized into the isolated browser.
export const reviewPages={
 'Review-Library':'1920,1080','Review-RemoveStore':'1280,820','Review-Installation':'1280,820',
 'Review-Confirm':'1280,820','Review-Reopen':'1280,820','Review-Dismiss':'1280,820',
 'Review-Narrow-NL':'960,620','Review-Mixed':'1280,820','Review-Replacement':'1280,820',
 'Review-Offline':'1280,820','Review-Incompatible':'1280,820','Review-Modified':'1280,820','Review-VISE':'1280,820'
}
export function reviewFixture({page,result,examples,files,component,find,all,sources,mod,stages}){
 const send=value=>({value:structuredClone(value)})
 const assert=(v,message)=>{if(!v)throw Error(message)}
 const wait=()=>new Promise(resolve=>setTimeout(resolve,130))
 const click=async selector=>{
   const el=typeof selector==='string'?find(selector):selector
   assert(el&&!el.disabled,'Unavailable '+selector+' '+document.body.innerText.slice(0,430))
   el.click();await wait()
 }
 const hash='3'.repeat(64)
 const path='{mods}/RemoveStore.dll'
 const exact=mod('RemoveStore','https://github.com/Parkeriscoo/RemoveStore','remove','Parkeriscoo','release')
 const latest=exact.entry.versions[0]
 latest.released='2026-12-21'
 latest.asset={url:exact.entry.homepage+'/releases/download/release/RemoveStore.dll',sha256:hash,size:84224}
 exact.entry.summary={en:'Hide the in-game store.',nl:'Verberg de winkel in het spel.'}
 const rows=[exact,...examples.slice(0,5)]
 rows.forEach(m=>{m.entry.requires=[]})
 const file=(m,name,v,h=hash)=>({path:'{mods}/'+name,name,enabled:true,changed:false,sha256:h,evidence:'recorded',
   installed_version:v,candidates:[],link:{url:m.entry.homepage,method:'manual',version:v}})
 const installed=file(exact,'RemoveStore.dll','release')
 const wardrobe=examples[3]
 wardrobe.entry.name='Wardrobe Studio'
 const outfit=file(wardrobe,'WardrobeStudio.asi','1.0.8')
 const unknown=files[0]
 unknown.installed_version=unknown.link.version=null
 const managed=[installed,outfit,...files]
 const check={project:wardrobe.entry.homepage,version:'1.0.8',source:'Installer manifest',files:
   ['WardrobeStudio.asi','0-WardrobeStudioRow.asi','UiKit.dll','WardrobeStudioArchives.dll'].map((name,i)=>({
      path:'{mods}/'+name,sha256:i===3?null:hash,change:i===3?'missing':'verified',shared:i===2,selected:true
   }))}
 const book={revision:0,decisions:[]}
 const report={history:[],findings:[],checks:[check],reviews:book,warnings:[]}
 const panel={install_id:'example',fingerprint:'fingerprint',runner:'VODKA',build:'vodka',components:[component],issues:[],mods:[],rules_origin:'bundled',
   inventory:{files:[],managed,installation:report,conflicts:[],warnings:[],roots:{}}}
 if(page==='Review-VISE'){
   const vise=mod('VISE','https://github.com/letilav0/VISE','vise','Letilav','1.2.6')
   vise.entry.requires=[]
   rows.push(vise)
   managed.push(file(vise,'vise_core.dll','1.2.2'))
   report.checks.push({
     project:vise.entry.homepage,version:'1.2.2',verified_version:true,source:'.vise-install-manifest.json',
     files:[
       {path:'{mods}/vise_core.dll',sha256:hash,previous_sha256:hash,change:'verified'},
       {path:'{exe}/plugins/.disabled/vise-mnk.asi',sha256:hash,previous_sha256:hash,change:'disabled'},
     ],
   })
   book.decisions.push({project:vise.entry.homepage.toLowerCase(),issue:'version',action:'version',version:'1.2.0',stamp:'old',files:{},at:'2026-12-27'})
 }
 const selected=[stages[2]]
 if(page==='Review-Mixed')managed.push(file(examples[0],'Other.dll','0.3.0'))
 if(page==='Review-Incompatible')exact.fit={vodka:{fit:'broken'}}
 if(page==='Review-Modified'){installed.changed=true;installed.sha256='e'.repeat(64)}
 if(page==='Review-Replacement'){
   const old='2'.repeat(64)
   installed.sha256=old
   selected.push({...stages[0],id:'older',version:'release',key:exact.key,project:exact.entry.homepage,size:84224,url:latest.asset.url,
     filename:'RemoveStore.dll',payloads:{'RemoveStore.dll':old},digest:old})
 }
 const now=Math.floor(Date.now()/1000)
 const statuses=rows.map(m=>({source_id:m.source_id,checked_at:now-80,next_due_at:now+3600,stale:page==='Review-Offline'}))
 const problems=[]
 if(['Review-Library','Review-Dismiss'].includes(page)){
  for(const [i,problem] of ['server','no_releases'].entries()){
   const id='example'+i, name=['Example/VehicleTools','Example/CustomOutfits'][i],url='https://github.com/'+name
   sources.push({id,name,enabled:true,project:url,kind:'github',detail:url,removable:true})
   statuses.push({source_id:id,stale:true,checked_at:now-60,next_due_at:now+3000,review:{problem,failures:i===0?3:0,occurrence:1}})
   problems.push({source_id:id,source_name:name,detail:'',kind:problem,network:null})
  }
 }
 return {
  invoke(cmd,args){
    if(cmd==='catalog'){result.modes.push([args.mode,args.sourceId??null]);return send({builds:[{id:'vodka',name:'VODKA'}],mods:rows,offline:false,source_status:statuses,problems})}
    if(cmd==='framework_scan')return send(panel)
    if(cmd==='installation_report')return send(report)
    if(cmd==='packages')return send(selected)
    if(cmd==='project_decision'){
      assert(args.request.revision===book.revision&&args.request.fingerprint==='fingerprint','Wrong scan')
      book.revision++;book.decisions.unshift({...args.request.decision,at:new Date().toISOString()});return send(null)
    }
    if(cmd==='source_decision'){
      const r=statuses.find(s=>s.source_id===args.id).review
      r.dismissed=args.action==='dismiss'?new Date().toISOString():null;return send(null)
    }
  },
  async run(){
   for(let i=0;i<5 && !find('[data-filter=review]');i++)await wait()
   const card=id=>find('[data-key="'+id+'/'+id+'"]')
   const text=()=>find('.project-review')?.innerText||''
   if(page==='Review-VISE'){
     await click(card('vise').querySelector('.review-count'))
     assert(text().includes('Installed VISE 1.2.2'),'Missing installed scope')
     assert(text().includes('Your saved version is 1.2.0. Installed files identify 1.2.2.'),'Missing stale version explanation')
     assert(text().includes('vise-mnk.asi')&&text().includes('Disabled · verified'),'Disabled plugin is unclear')
     assert(!text().includes('Required files are missing')&&!text().includes('Installed files differ'),'False file issues remain')
     if(location.search.includes('still'))return
     await click(all('.review-finding button').find(el=>el.textContent==='Use 1.2.2'))
     assert(book.decisions[0].version==='1.2.2'&&!card('vise').querySelector('.review-count'),'Verified version was not saved')
     book.decisions.unshift({project:'https://github.com/letilav0/vise',issue:'version',action:'version',version:'1.2.0',stamp:'old',files:{},at:'2026-12-27'})
     await click('.review-brief button')
     await click(all('.project-review button').find(el=>el.textContent==='Rescan files'))
     await click(all('.review-finding button').find(el=>el.textContent==='Clear saved version'))
     assert(book.decisions[0].action==='revoke'&&!card('vise').querySelector('.review-count'),'Saved version was not cleared')
     return
   }
   if(page==='Review-Dismiss'){
     await click('.dismiss-note')
     assert(all('.dismiss-note').length===1,'Individual dismissal failed')
     await click('.dismiss-note')
     assert(!find('.source-problems'),'Banner remained')
     await click(all('.nav-item').find(e=>e.textContent.includes('Settings')))
     await click('.dismissed summary')
     assert(all('.dismissed .review-row').length===2,'Missing history')
     await click('.dismissed button')
     assert(all('.dismissed .review-row').length===1,'Restore failed')
     find('.dismissed').scrollIntoView({block:'center'});return
   }
   if(page==='Review-Library'||page==='Review-Incompatible'){
     if(page==='Review-Library')await click('.clear-notes')
     else assert(!card('remove'),'Unavailable initially visible')
     await click('[data-filter=review]')
     assert(card('mod3')&&card('mod1'),'Incomplete and unknown projects missing')
     if(page==='Review-Library')assert(find('.source-review')&&!find('.source-problems')&&find('.review-totals').innerText.includes('2 projects'),'Source review independent of banner')
     else assert(card('remove')&&all('article.card')[0]===card('remove'),'Incompatible project not first')
     return
   }
   if(page==='Review-Mixed'){
     assert(card('mod0').querySelector('[data-status=mixed]'),'Mixed claim ignored')
     await click(card('mod0').querySelector('.review-count'));return
   }
   if(page==='Review-Installation'||page==='Review-Narrow-NL'){
     await click(card('mod3').querySelector('.review-count'))
     await click('.review-finding button')
     assert(text().includes('WardrobeStudioArchives.dll')&&all('.review-file[data-state=verified]').length===3,'Missing companion check')
     assert(card('mod3').querySelector('[data-status=current]'),'Lost current release')
     find('.project-review').scrollIntoView({block:'center'});return
   }
   if(page==='Review-Confirm'||page==='Review-Reopen'){
     await click(card('mod1').querySelector('.review-count'))
     if(page==='Review-Reopen'){
       await click('.review-finding .review-actions button:last-child')
       assert(!card('mod1').querySelector('.review-count')&&text().includes('Reopen'),'Review not saved')
       await click('.review-finding .review-actions button:last-child')
       assert(card('mod1').querySelector('.review-count'),'Reopen failed')
     }else{
       await click('.review-finding button')
       await click('.project-review .btn-secondary')
       assert(card('mod1').querySelector('[data-status=current]')&&text().includes('Confirmed by you'),'Manual confirmation lost')
     }
     return
   }
   await click(card('remove').querySelector('.link-title'))
   if(page==='Review-Replacement'){
     assert(card('remove').querySelector('[data-status=replacement]')&&!card('remove').querySelector('[data-step=download]').disabled,'Stale package used')
     assert(find('.mod-page').textContent.includes('Previous release'),'Prior copy hidden');return
   }
   await click('.review-brief button')
   if(page==='Review-Modified'){
     assert(text().includes('Confirm modified installation'),'No modified option')
     await click('.project-review .btn-secondary')
     assert(text().includes('Modified · Confirmed by you'),'Modified confirmation lost');return
   }
   if(page==='Review-Offline')assert(find('.project-review .btn-secondary').disabled,'Offline confirmation allowed')
   assert(card('remove').querySelector('[data-status=current]')&&text().includes('Exact file match')&&text().includes('1 of 1 matched')&&text().includes(path),'Missing exact evidence')
   find('.project-review').scrollIntoView({block:'center'})
  }
 }
}
