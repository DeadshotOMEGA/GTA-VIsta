// Isolated Edge fixtures. Only the desktop command boundary is replaced.
export const recoveryPages = ['Recovery-Relocation','Recovery-Locations','Recovery-Launcher-NL','Recovery-Compare','Recovery-Restore','Recovery-Bundles','Recovery-Repair','Recovery-Review','Recovery-PortWatch','Recovery-Preview','Recovery-Link']
export function recoveryFixture({page, result, examples, component, boot, find, all, enterText}) {
  const nl = page.endsWith('-NL')
  const runner = 'D:\\Runners\\vodka'
  const previous = 'D:\\AmericasLauncher\\sources\\vodka\\target\\release\\vodka.exe'
  const current = runner + '\\vodka.exe'
  Object.assign(boot, {preview_22:true,sidebar_collapsed:nl})
  boot.installs[0].exe=current
  boot.installs.push({...boot.installs[0],id:'legacy',label:'VODKA (legacy)',exe:previous})
  if(page==='Recovery-Relocation'){
    boot.vodka_release={exe:runner+'-new\\vodka.exe',label:'VODKA release',build_id:'vodka',version:'v0.8.1'}
  }
  const project = examples[2].entry.homepage
  const old = '{exe}/plugins/auto_tracker.asi', next = '{mods}/shvi/plugins/auto_tracker.asi'
  const script = '{exe}/scripts/auto_tracker.luau'
  const retailer = examples[1].entry.homepage
  const entry = {id:'extendedshops',project:retailer,repository:retailer,existing:true,name:'Extended Shops',url:'https://portwatch-vi.xyz/mods/#extendedshops',
    author:'iMex',summary:'More styles for Jason and Lucia in the shops of Leonida.',body:'<b>Text only</b>',release:'v1.2.1',verified:true,
    instructions:'Close the game and review the included setup guide.',likes:17,reports:[['VODKA',11,12]],gallery:[],icon:'',banner:'',stale:true}
  let linked=page==='Recovery-PortWatch', repaired=false, opened=false, restored=false, saved=false
  const launcher='D:\\Launchers\\AmericasLauncher.exe'
  const values={launcher,working:'D:\\Launchers',game:'D:\\Games\\Grand Theft Auto VI\\game',saves:null,mods:runner+'\\mods',plugins:runner+'\\plugins',scripts:runner+'\\scripts'}
  const overrides=nl?{launcher}:{}
  const rows=[{project:'https://github.com/letilav0/VISE',tier:0,files:[{old:'{exe}/vise_core.dll',state:'missing',version:'0.9.5'}],packages:[]},
    {tier:1,files:[{old:'{mods}/ScriptHookVI.dll',state:'present',new:'{mods}/ScriptHookVI.dll'}],packages:[]},
    {project,tier:2,files:[{old,new:next,state:restored?'present':'link',restore:true,version:'1.6.3'},{old:script,new:script,state:'present'}],review:'matching',packages:[[examples[2].key,'1.6.3','staged']]}]
  const check = (test,msg) => {if (!test) throw Error(msg)}
  const wait=()=>new Promise(resolve=>setTimeout(resolve,155))
  const click=async selector=>{
    const btn=typeof selector==='string'?find(selector):selector
    check(btn?.getClientRects().length&&!btn.disabled,'No enabled control '+selector)
    btn.click()
    await wait()
  }
  const scroll=selector=>find(selector)?.scrollIntoView({block:'center',behavior:'instant'})
  return {
    invoke(cmd,args){
      const send=value=>({value:structuredClone(value)})
      switch(cmd){
        case 'portwatch_view':return send({entries:linked?[entry]:[],links:linked?{[retailer.toLowerCase()]:entry.id}:{},preview:args.url?entry:null})
        case 'portwatch_link':
          check(args.project===retailer && args.url===entry.url && args.import,'Wrong repository or import mode')
          linked=true;return send(null)
        case 'game_locations': return send({values,overrides,runner,missing:[],fingerprint:'location',save_profiles:['D:\\Profiles\\larp\\7952987A','D:\\Profiles\\vodka\\7952987A']})
        case 'save_location':
          check(args.installId==='example'&&args.fingerprint==='location'&&args.path===launcher,'Stale launcher location')
          overrides.launcher=launcher;return send(boot)
        case 'select_release':
          check(args.installId==='example'&&args.exe===boot.vodka_release.exe,'Wrong new runner selected')
          boot.installs[0].exe=args.exe
          return send(boot)
        case 'open_launcher':
          check(args.installId==='example'&&args.fingerprint==='location','Wrong launcher profile')
          opened=true;return send(null)
        case 'play':result.errors.push('Open Launcher invoked Play');break
        case 'storage':return send({library_bytes:0,downloads:'D:\\VIsta\\Downloads',staging:'D:\\VIsta\\Staging',applications:'D:\\VIsta\\Applications'})
        case 'compare_installations':
          check(args.old==='legacy' && args.installId==='example','Wrong comparison targets')
          return send({previous,current,groups:rows,shared_game:true,wardrobe:[true,true]})
        case 'restore_links':
          check(args.token==='matching'&&args.paths.length===1&&args.paths[0]===next,'Wrong restoration choice')
          restored=true;rows[2].review=null;rows[2].files[0].state='present';return send(null)
        case 'repair_link':check(args.token==='repair','Wrong link repair');repaired=true;return send(null)
        case 'tracking_state':if (page==='Recovery-Review'&&!saved) return send({phase:'review',events:2,review_token:'manual-review',
          conflicts:[{id:'duplicate',original:next,extra:old,first_loader:'shvi',second_loader:'vise',change:'added'}],
          record:{id:'record',name:'LootGoblinTracker',source:'Tracked installation',method:'bat',version:'1.6.3',project,confidence:'detected',warnings:[],
            files:[{path:old,change:'added',size:123,selected:false,linkable:false},{path:script,change:'modified',size:512,selected:true,linkable:true}]}})
          break
        case 'tracking_save':check(args.reviewed==='manual-review','Missing duplicate acknowledgement');saved=true;return send({record:{id:'record',name:'LootGoblinTracker'},retention:{removed_versions:[],reclaimed_bytes:0,warnings:[]}})
        case 'framework_scan':
          return send({install_id:'example',runner:'VODKA',runner_dir:runner,fingerprint:'location',scanned_at:new Date().toISOString(),rules_origin:'bundled',
            components:[{...component,version:'0.9.5'},{...component,id:'shvi',path:'{mods}/ScriptHookVI.dll',version:null,abi:'1.0',project:null,name:'ScriptHookVI'}],
            mods:[{path:next,name:'auto_tracker.asi',project,status:'detected',dependencies:[{id:'shvi',status:'satisfied',optional:false}],evidence:[]}],issues:[],
            repairs:repaired?[]:[{id:'repair',project,old,new:next,version:'1.6.3',loader:'shvi',reason:'tracker'}],
            distributions:['1.6.1','1.6.2','1.6.3'].map(release=>({component:'shvi',project,path:'{mods}/ScriptHookVI.dll',entry:'plugin/build/ScriptHookVI.dll',release}))})
      }
    },
    async run(){
      if(page==='Recovery-Relocation'){
        check(find('.banner.warn')?.innerText.includes('VODKA'),'Missing relocation notice')
        await click('.sidebar-footer .nav-item')
        await click('.use-release')
        check(!find('.use-release')&&find('.compare-now'),'Runner was not switched on request')
      }else if(page==='Recovery-Launcher-NL'){
        await click('.sidebar button[popovertarget="game-switcher"]')
        await click('.open-launcher')
        check(opened,'Launcher not invoked in collapsed sidebar')
      }else if(page==='Recovery-Locations'){
        await click('.open-launcher')
        check(!opened&&all('.location-row').length===8,'Missing locations or implicit opening')
        await click('[data-location=launcher] .btn-primary')
        check(find('.settings').innerText.includes('Applications'),'Missing storage folder')
        await click('.open-launcher')
        check(opened,'Confirmed launcher not available')
        scroll('#game-locations')
      }else if(page==='Recovery-Compare'||page==='Recovery-Restore'){
        await click('.sidebar-footer .nav-item')
        await click('.compare-now')
        check(all('.recovery-group').length===3&&!restored,'Comparison modified the profile')
        await click(all('.recovery-group summary')[2])
        scroll('.compare-panel')
        if(page==='Recovery-Restore'){
          await click('.review-links')
          check(all('dialog:modal input:checked').length===1,'Wrong link selection')
          await click('.restore-links')
          check(restored&&!find('.review-links'),'Link was not restored')
        }
      }else if(page==='Recovery-Bundles'||page==='Recovery-Repair'){
        await click(all('.sidebar ul .nav-item')[1])
        check(find('.repair-link')&&!repaired,'Missing repair review')
        if(page==='Recovery-Repair'){
          await click('.repair-link')
          check(repaired&&!find('.repair-link'),'Repair failed')
        }else{
          const section=all('.bundle-info').find(e=>e.textContent.includes('1.6.3'))
          check(section?.textContent.includes('1.6.1')&&section.textContent.includes('required'),'Missing dependency context')
          await click(section.closest('details').querySelector('summary'))
          section.closest('.fw-card')?.scrollIntoView({block:'center',behavior:'instant'})
        }
      }else if(page==='Recovery-Review'){
        await click('.install-resume')
        check(find('.install-save').disabled&&find('.install-link').disabled,'Conflict failed to block a save action')
        await click('.review-duplicates input')
        check(!find('.install-save').disabled&&!find('.install-link').disabled,'Review not acknowledged')
        scroll('.review-duplicates')
      }else if(page==='Recovery-PortWatch'){
        const target=find('.card[data-key="'+examples[1].key+'"]')
        check(target.innerText.includes(entry.name),'Missing PortWatch name')
        await click(target.querySelector('.detail-trigger')||target.querySelector('button'))
        check(find('.watch-box')?.textContent.includes('11/12')&&!find('.watch-box b'),'Reports missing or untrusted HTML rendered')
        scroll('.watch-box')
      }else{
        await click(find('.discover-page .lucide-rss')?.closest('button') || all('.discover-page button').find(b=>b.textContent.includes('Add Source')))
        enterText('.add-source input',entry.url)
        await wait()
        await click('.watch-preview')
        check(!linked&&find('.watch-confirm')&&find('.watch-box').innerText.includes('iMex6K/ExtendedShops'),'Preview linked prematurely')
        if(page==='Recovery-Link'){
          await click('.watch-confirm')
          check(linked&&!find('.source-dialog'),'Link did not update the library')
        }
      }
    }
  }
}
