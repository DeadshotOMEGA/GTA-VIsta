// Mock only the desktop bridge. These projects, files, notes and reports are fictional.
export const detailsPages = {
  'Details-Overview': '1280,820',
  'Details-Guide': '1920,1080',
  'Details-Notes': '1280,820',
  'Details-Older': '1280,820',
  'Details-Type': '1280,820',
  'Details-Warning': '1280,820',
  'Details-Dependencies': '1280,820',
  'Details-Tracking': '1920,1080',
  'Details-Review': '960,620',
  'Details-Narrow-NL': '960,620',
  'Details-Finish': '1280,820',
  'Details-Installation': '1280,820',
}

export function detailsFixture({ page, result, examples, stages, files, component, find, all, bridge }) {
  const mod = examples[3],
    entry = mod.entry
  const warning = page === 'Details-Warning'
  const missing = page === 'Details-Dependencies'
  const record = 'v1.0.5'
  const latest = entry.versions[0]
  const pkg = stages[2]
  const notes =
    'New outfit filters and quick access to saved looks.\n\n• Group outfits by occasion.\n• Preview accessories before saving.\n• Keep your favourites when changing outfits.\n• Browse the new summer collection.\n• New shortcuts for hats and shoes.'
  latest.changelog = { en: notes }
  entry.name = 'Wardrobe Studio'
  if (warning) {
    // Never attribute a synthetic withdrawal to a real author in an example screenshot.
    entry.name = pkg.name = 'Example project'
    entry.author = 'example'
    entry.homepage = pkg.project = 'https://github.com/example/fixture'
    pkg.filename = 'Example.zip'
    latest.asset.url = pkg.url = entry.homepage + '/releases/download/' + latest.version + '/' + pkg.filename
  }
  entry.versions.push(
    ...['v1.0.7', 'v1.0.4'].map((version) => ({
      ...latest,
      version,
      asset: { ...latest.asset, url: latest.asset.url.replace(latest.version, version) },
      changelog: { en: 'Improved outfit previews.' },
    })),
  )
  const prior = { ...pkg, id: 'old-asset', version: 'v1.0.4', url: entry.versions[2].asset.url }
  stages.push(prior)
  entry.requires = []
  const path = '{exe}/plugins/WardrobeStudio.asi'
  const link = { url: entry.homepage, version: record, method: 'bat' }
  files.push({ ...files[0], path, name: 'WardrobeStudio.asi', installed_version: record, link })
  const rules = {
    frameworks: [{ id: 'uikit', name: 'UiKit', files: ['UiKit.dll'] }],
    mods: [
      {
        project: entry.homepage,
        files: ['WardrobeStudio.asi'],
        name: entry.name,
        requires: [{ any_of: ['uikit'], min: '1.1.0' }],
      },
    ],
  }
  const ui = { ...component, id: 'uikit', name: 'UiKit', version: '1.1.4', path: '{mods}/UiKit.dll' }
  const file = {
    path,
    project: entry.homepage,
    name: entry.name,
    version: record,
    status: 'detected',
    dependencies: [],
    evidence: [],
  }
  const panel = {
    binding_revision: 'fixture', fingerprint: 'fixture',
    install_id: 'example',
    runner: 'VODKA',
    components: missing ? [component] : [component, ui],
    issues: [],
    rules_origin: 'bundled',
    mods: [
      file,
      {
        ...file,
        path: '{mods}/Tools.asi',
        project: 'https://github.com/example/tools',
        name: 'Outfit Tools',
        dependencies: [{ id: 'uikit', status: 'satisfied' }],
      },
    ],
  }
  const guide = {
    parts: [
      { task: 'install', label: 'Linux', text: 'Linux steps' },
      {
        task: 'install',
        label: 'Windows · VODKA',
        text: '1. Close the game.\n2. Extract the archive.\n3. Run Install.bat.',
      },
      { task: 'update', label: 'Updating from 1.0.3 or older?', text: 'Remove the old layout.' },
      {
        task: 'update',
        label: 'Updating from 1.0.5?',
        text: 'Back up your settings.\n1. Close the game.\n2. Extract the archive into a new folder.\n3. Follow the prompts in Install.bat.\n4. Check the in-game menu.',
      },
    ],
  }
  if (page === 'Details-Installation') {
    panel.inventory = {
      managed: files,
      files: ['WardrobeStudio.asi', 'WardrobeStudioArchives.dll'].map((name) => ({
        name,
        project: entry.homepage,
        path: '{exe}/plugins/' + name,
        location: 'D:/VODKA/plugins/' + name,
        eligible: true,
        enabled: true,
        loader: 'vise',
        role: 'plugin',
        version: record,
        sha256: 'fixture',
        evidence: [],
      })),
      conflicts: [],
      warnings: [],
      installation: { findings: [], warnings: [], history: [] },
    }
  }
  const repo = {
    parts: [{ task: 'update', label: 'Updating', text: 'Read the release guide before updating.' }],
    warning: warning ? 'This release has been withdrawn. Do not run the installer.' : null,
  }
  const pack = {
    documents: [['README-players.md', guide]],
    components: [{ file: 'mods/UiKit.dll', version: '1.1.2', digest: 'test', managed: true }],
    folders: ['mods', 'setup'],
    incomplete: false,
  }
  const send = (value) => ({ value: structuredClone(value) })
  const check = (ok, message) => {
    if (!ok) throw Error(message)
  }
  const wait = () => new Promise((resolve) => setTimeout(resolve, 125))
  const click = async (selector) => {
    const el = typeof selector === 'string' ? find(selector) : selector
    check(el?.getClientRects().length && !el.disabled, 'Missing control ' + selector)
    el.click()
    await wait()
  }
  const select = async (selector, value) => {
    const el = find(selector)
    el.value = value
    el.dispatchEvent(new Event('change', { bubbles: true }))
    await wait()
  }
  const card = '.card[data-key="' + mod.key + '"]'
  const step = '.project-drawer [data-step=install]'
  const nav = '.pd-nav button'
  const jump = async (i) => {
    await click(all(nav)[i])
    const el = all('.pd [data-jump]')[i]
    check(document.activeElement === el, 'Jump did not move focus ' + i)
    check(all(nav)[i].ariaCurrent === 'location', 'Wrong active section ' + i)
    check(el.getBoundingClientRect().top >= find('.pd-nav').getBoundingClientRect().bottom - 3, 'Target obscured ' + i)
  }
  const pages = [],
    changes = []
  let scans = 0
  let bindingAttempts = 0
  result.tracking = []
  return {
    invoke(cmd, args) {
      if (cmd === 'scan_key_bindings') return send({
        revision:'fixture', fingerprint:'fixture', install_id:'example', actions:[], groups:[], unresolved:0,
        complete:true,warnings:{}, workspace:{stamp:'known', owners:[{id:entry.homepage,label:'Wardrobe Studio',active:true,version:record}],data:{entries:[],backups:[],history:[],preferred:{}},missing:[]}
      })
      if (cmd === 'scan_staged_bindings') {
        check(args.revision === 'fixture' && args.installId === 'example', 'Stage checked against the wrong game')
        if (page !== 'Details-Guide') return send({ complete: true, warnings: [] })
        check(args.packageId === pkg.id, 'Wrong package checked for key conflicts')
        if (bindingAttempts++ === 0) return { value: Promise.reject(new Error('Stage unavailable')) }
        return send({
          complete: true,
          warnings: [{
            kind: 'conflict',
            staged: {
              chord: 'F6', project: pkg.project, provider: 'Wardrobe Studio',
              action: 'open_wardrobe', path: 'plugins/WardrobeStudio.ini',
            },
            installed: {
              chord: 'F6', project: 'https://github.com/example/tools', provider: 'Outfit Tools',
              action: 'open_selector', path: '{mods}/Tools.ini',
            },
          }],
        })
      }
      if (cmd === 'framework_rules') return send(rules)
      if (cmd === 'framework_scan') {
        scans++
        return send(panel)
      }
      if (cmd === 'package_guidance')
        return send([
          args.id ? pack : null,
          { parts: [{ task: 'update', label: 'Release', text: 'Keep your old configuration.' }] },
        ])
      if (cmd === 'author_requirements')
        return send({
          project: args.url,
          install_checked: true,
          guide: repo,
          hints: [],
          checked_at: '2026-12-22T12:00:00Z',
        })
      if (cmd === 'release_notes_page') {
        if (args.page === 1) return send({ more: true, stale: false, entries: [] })
        pages.push(args.page)
        return send({
          more: false,
          stale: false,
          entries: [
            { version: 'v1.0.6', body: 'Better search.' },
            { version: record, body: 'Older version.' },
          ],
        })
      }
      if (cmd === 'set_package_method') {
        changes.push(args)
        pkg.inspection.override_method = args.method
        return send(null)
      }
    },
    async run() {
      const opener = find(card + (warning ? ' [data-step=install]' : ' .card-open'))
      opener.focus({ preventScroll: true })
      await click(opener)
      check(all(nav).length === 4 && all('.pd-badges span').length === 2, 'Navigation or badges missing')
      if (!warning) check(all(nav)[0].ariaCurrent === 'location', 'Wrong active tab on open')
      check(
        !find('.drawer-versions,.destination-list') && all('.download-folders button').length === 2,
        'Old versions or folder links',
      )
      check(
        all('.pd-title button').every((b) => b.title && b.ariaLabel),
        'Unlabelled icon',
      )
      check(find('.drawer-history').open && !find('.pd-saved').open && !find('.source-panel').open, 'Section defaults')
      check(!pages.length, 'Fetched older releases on open')
      check(find('.pd-notes').open && find('.pd-notes .pd-limit button'), 'Missing bounded release notes')
      check(all('.pd .dep-details').length === 1, 'Repeated requirements')
      check(find('.pd-part[data-match=true]')?.textContent.includes('1.0.5'), 'Migration condition missing')
      check(
        find('.guide-author .pd-stack small').textContent.includes('README-players.md') &&
          all('.pd-compare').length === 2,
        'Local document or comparisons missing',
      )
      if (warning) {
        check(find('.pd-safety')?.innerText.includes('withdrawn'), 'Author warning missing')
        check(
          find('.pd-safety').getBoundingClientRect().top >= find('.pd-nav').getBoundingClientRect().bottom - 3,
          'Warning under sticky navigation',
        )
        await click('.pd-track .track-start')
        check(find('.install-begin').disabled && find('.pd-ack'), 'Missing acknowledgement')
        await select('#install-installer', 'Install.bat')
        check(find('.install-begin').disabled, 'Installer selection bypassed warning')
        await click('.pd-ack')
        check(!find('.install-begin').disabled, 'Acknowledgement did not enable start')
        await select('#install-installer', 'setup/setup.py')
        check(!find('.pd-ack').checked && find('.install-begin').disabled, 'Acknowledgement followed another installer')
        return
      }
      if (page === 'Details-Overview') {
        check(find(step).innerText === 'Update', 'Wrong update button')
        await jump(3)
        check(find('.source-panel').open, 'Source did not open')
        await jump(2)
        await jump(1)
        await jump(0)
        await click('.drawer-close')
        check(document.activeElement === opener, 'Lost original card focus')
        await click(opener)
        return
      }
      if (page === 'Details-Installation') {
        await jump(2)
        check(
          !find('.pd-files').open && find('.pd-files summary').textContent.includes('(2)'),
          'Missing collapsed files',
        )
        check(find('.drawer-history').innerText.includes('Batch file'), 'Current method missing')
        await click('.pd-files summary')
        check(all('.project-inventory-file').length === 2, 'Missing installation files')
        check(find('.drawer-history .kb-project').innerText.includes('Search README'), 'Missing project search')
        await click('.drawer-history .kb-project button')
        check(find('.kb-tools select')?.value === entry.homepage, 'Observation owner prefill')
        return
      }
      if (page === 'Details-Notes') {
        await click('.pd-older')
        check(pages.join() === '2' && !find('.pd-older'), 'Pagination did not stop')
        check(
          all('.pd-notes details summary')
            .map((s) => s.innerText)
            .join() === 'v1.0.7,v1.0.6',
          'Wrong history window',
        )
        const toggle = '.pd-notes .pd-limit button'
        await click(toggle)
        check(find(toggle).ariaExpanded === 'true', 'Did not expand')
        await click(toggle)
        check(find(toggle).ariaExpanded === 'false', 'Did not collapse')
        find('.pd .download-actions').scrollIntoView()
        return
      }
      await jump(1)
      if (page === 'Details-Older') {
        await select('.version-pick select', 'v1.0.4')
        check(
          find(step).innerText === 'Downgrade' && find('.track-start').innerText === 'Track Downgrade',
          'Wrong downgrade action',
        )
        check(
          !find('.pd-notes').open && find('.pd-caution').innerText.includes('Downgrade'),
          'Missing downgrade guidance',
        )
        check(
          all('.pd-badges span').length === 3 && find(card + ' [data-step=stage]').title.includes('v1.0.8'),
          'Target leaked to card',
        )
        await click('.download-folders button:last-child')
        check(result.opened?.id === prior.id, 'Opened wrong package')
        await select('.version-pick select', 'v1.0.7')
        check(!find('.download-folders') && !find('.pd-change') && find(step).disabled, 'Used another staged release')
        return
      }
      if (page === 'Details-Type') {
        await click('.pd-change')
        await select('.install-guide .pd-stack select', 'manual')
        await click('.pd-save')
        check(
          changes.length === 1 && changes[0].digest === pkg.digest && !changes[0].future && changes[0].id === pkg.id,
          'Incorrect override scope',
        )
        await click('.track-start')
        check(
          find('#install-method').value === 'manual' && !find('#install-installer'),
          'Correction not used for tracking',
        )
        return
      }
      if (missing) {
        check(
          find('.dep-details').open && find('.pd-supply')?.innerText.includes('Installer managed'),
          'Missing supplier evidence',
        )
        check(!find('.track-start').disabled, 'Verified managed supplier still blocked')
        find('.dep-details').scrollIntoView()
        return
      }
      check(
        !find('.dep-details').open && find('.pd-caution')?.innerText.includes('Outfit Tools'),
        'Missing affected shared users',
      )
      if (page === 'Details-Guide') {
        check(find('.guide-binding-unavailable')?.innerText.includes('Couldn?t check'), 'Missing staged scan failure')
        check(!find('.track-start').disabled, 'Staged scan failure blocked tracking')
        await click('.guide-binding-unavailable button')
        check(!!find('.guide-binding-check'), 'No staged overlap after retry')
        await click('.guide-binding-check summary')
        const evidence = find('.guide-binding-check').innerText
        check(
          evidence.includes('F6') && evidence.includes('open wardrobe') && evidence.includes('open selector') &&
          evidence.includes('plugins/WardrobeStudio.ini') && evidence.includes('Outfit Tools'),
          'Missing staged overlap evidence',
        )
        check(!find('.track-start').disabled, 'Advisory overlap blocked tracking')
      }
      if (page === 'Details-Guide' || page.endsWith('-NL')) {
        await click('.pd-tabs button')
        check(find('.pd-scope')?.value === 'Windows · VODKA', 'Wrong runner branch')
        await select('.pd-scope', 'Linux')
        check(find('.guide-excerpt').innerText.includes('Linux steps'), 'Lost alternate platform')
        await click('.pd-tabs button:nth-child(2)')
        await jump(1)
        return
      }
      await click('.track-start')
      check(!find('.pd-ack') && find('.install-begin').disabled, 'Wrong warning or automatic installer')
      await select('#install-installer', 'Install.bat')
      await click('.install-begin')
      await click('dialog:has(.install-ready) .btn-primary')
      bridge.progress()
      await wait()
      check(
        find('.pd-watch-install')?.innerText.includes('8') && find('.install-watch') && !find('.pd-track .track-start'),
        'Tracking controls or count missing',
      )
      check(find('.version-pick select').disabled, 'Target changed during tracking')
      if (page === 'Details-Finish') {
        const before = scans
        await click('.pd-finish')
        check(
          scans > before && find('.install-review .dep-details') && find('.install-review .install-file'),
          'Missing rescan, review or files',
        )
        check(!result.tracking.some((s) => s.cmd === 'tracking_save'), 'Saved without consent')
      }
      if (page === 'Details-Review') {
        await click('.pd-watch-install .btn-ghost')
        await click('.install-discard-confirm')
        check(
          !find('.pd-watch-install') && !result.tracking.some((s) => s.cmd === 'tracking_save'),
          'Cancelled track saved history',
        )
      }
    },
  }
}
