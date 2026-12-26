// Every scenario runs against an in-memory Tauri bridge in a fresh Edge profile.
export const libraryPages = {
  'Library-Density': '1340,1220',
  'Library-Density-NL': '1340,1220',
  'Library-Drawer': '1280,820',
  'Library-Drawer-NL': '1280,820',
  'Library-Overlay': '960,620',
  'Library-Overlay-NL': '960,620',
  'Library-Wide': '1920,1080',
  'Library-Wide-NL': '1920,1080',
  'Library-Actions': '1280,820',
  'Library-Older': '1280,820',
  'Library-Auto': '1280,820',
  'Library-Sort': '1280,820',
  'Library-Links': '1280,820',
  'Library-Installation': '1280,820',
  'Library-NoGame-NL': '960,620',
  'Library-Blocked': '1280,820',
  'Library-Corrupt': '1280,820',
}

// Serialized into the test document, so keep dependencies inside this function.
export function libraryFixture({ page, examples, stages, find, all, enterText, boot, sources, bridge, mod, scanned, result }) {
  const nl = boot.language === 'nl'
  const check = (condition, message) => {
    if (!condition) throw new Error(page + ' · ' + message)
  }
  const wait = (ms = 100) => new Promise(resolve => setTimeout(resolve, ms))
  async function click(button, label) {
    const control = typeof button === 'string' ? find(button) : button
    check(control?.getClientRects().length && !control.disabled, 'Unavailable ' + (label || button))
    control.focus({ preventScroll: true })
    control.click()
    await wait()
  }
  const choose = async (selector, value) => {
    const input = find(selector)
    check(input && !input.disabled, 'Missing selector ' + selector)
    input.value = value
    input.dispatchEvent(new Event('change', { bubbles: true }))
    await wait()
    check(find(selector)?.value === value, 'Selection not retained ' + value)
  }
  const cards = () => all('.discover-page .card')
  const card = id => cards().find(c => c.dataset.key === examples[id].key)
  const control = (i, step) => card(i)?.querySelector('[data-step=' + step + ']')
  const drawer = () => find('.project-drawer[open]')
  const close = () => click('.drawer-close')
  const name = id => card(id)?.querySelector('.link-title')
  const title = () => find('.project-drawer .mod-page h1')?.textContent
  const sort = '.discover-page .catalog-title .select'
  const links = []
  const commands = []
  const preferences = []
  const layout = /Drawer|Overlay|Wide/.test(page)
  const screenshot = new URLSearchParams(location.search).has('still')
  const density = page.includes('Density')
  const add = (url, name, version) => {
    const entry = mod('' + name, 'https://github.com/' + url, 'mod' + examples.length, url.split('/')[0], version)
    examples.push(entry)
  }

  const archive = pkg => ({ ...pkg, status: 'downloaded', inspection: null, files: [], method: 'unknown' })
  const logos = stages.pop()
  if (page === 'Library-NoGame-NL') {
    boot.active = null
    boot.installs = []
    boot.sidebar_collapsed = true
  }
  if (density || layout) {
    add('sjackp/glove-compartment', 'Glove Compartment', 'v1.2.5')
    add('sjackp/Too-Much-Baggage', 'Too Much Baggage', 'v1.9.7')
    add('properrrr/VanIty', 'VanIty', 'v1.5.4')
    stages.push(archive(logos))
    if (layout && screenshot) {
      // Edge sizes its screenshot surface after initial layout. Use the
      // persisted rail state and avoid the synthetic scroll-test entries.
      boot.sidebar_collapsed = true
    } else if (layout) {
      for (let i = 1; i <= 16; i++) {
        add('riviera/Radio-' + i, 'Radio ' + i, 'v1.9.9')
        stages.push(scanned(examples.length - 1, [], ['mods/Radio' + i + '.dll']))
      }
      examples[6].entry.name = 'An unusually long translated project name which must remain legible in the drawer'
    }
  }
  if (page === 'Library-Sort') sources.push({ id: 'mod3', kind: 'github', enabled: true, added_at: '2026-10-10T11:24:00Z',
    name: 'SirReborn/wardrobe-studio', project: examples[3].entry.homepage, detail: examples[3].entry.homepage, removable: true })
  if (page === 'Library-Blocked') {
    examples[1].entry.requires = [{ id: 'unknown-provider' }]
    examples[3].fit = { vodka: { fit: 'broken' } }
  }
  if (page === 'Library-Older') {
    const item = examples[3].entry
    const latest = item.versions[0]
    item.versions.push({ ...latest, version: 'v1.0.7', asset: { ...latest.asset, url: latest.asset.url.replace('1.0.8', '1.0.7') } })
    stages[1].downloads = false
    stages[0].url += '?other=1'
  }
  if (page === 'Library-Corrupt') stages.push(archive(logos))
  if (page === 'Library-Links') {
    examples[0].key = 'homestead'
    examples[1].key = 'extendedshops'
    links.push('gtavista://list/GTAVISTA-LIST:Abc123_X', 'gtavista://mod/homestead')
  }

  let recorded
  const invoke = (cmd, args) => {
    if (cmd === 'save_package_version') {
      check(args.installId === 'example' && args.key === logos.key, 'Wrong game or project for version edit')
      recorded = args.version
      return { value: null }
    }
    if (cmd === 'take_links') return { value: links.splice(0) }
    if (cmd === 'set_prefs') preferences.push(args.prefs)
    if (cmd === 'download_mod' || cmd === 'stage_download') {
      commands.push(cmd)
      if (cmd === 'download_mod') {
        check(args.key === logos.key && args.version === logos.version && args.asset.url === logos.url, 'Wrong download request')
      } else {
        check(args.id === logos.id && !args.asset, 'Stage must use the local receipt')
        if (page === 'Library-Corrupt') throw { kind: 'download_corrupt', detail: 'Checksum mismatch' }
      }
      const pkg = cmd === 'stage_download' || boot.auto_stage_downloads ? logos : archive(logos)
      const old = stages.findIndex(p => p.id === logos.id)
      if (old >= 0) stages.splice(old, 1)
      stages.unshift(pkg)
      return { value: structuredClone(pkg) }
    }
  }

  const run = async () => {
    const labels = all('.sidebar .nav-text').map(e => e.textContent)
    const expected = nl
      ? ['Modbibliotheek', 'Frameworks', 'Installaties', 'Modbestanden', 'Toetsenbindingen', 'Instellingen']
      : ['Mod Library', 'Frameworks', 'Installations', 'Mod Files', 'Key Bindings', 'Settings']
    check(labels.join('|') === expected.join('|'), 'Unexpected navigation labels ' + labels)
    check(!/Not yet tested|Unverified|Can I trust this|Ongeverifieerd|Nog niet getest/i.test(document.body.innerText), 'Obsolete labels')
    check(!find('.hero,.card .track-start,.card .summary,.card .popularity,.card .guide-link,.card .saved-version'), 'Cluttered card')
    for (const el of cards()) {
      const row = [...el.querySelectorAll('.download-actions button')]
      check(row.map(b => b.dataset.step).join() === 'download,stage,install', 'Wrong action order')
      check(el.querySelectorAll('.release-status').length === 1, 'Status badge count')
    }
    if (density) {
      const rects = cards().map(el => el.getBoundingClientRect())
      result.density = {
        width: innerWidth, height: innerHeight, lastCardBottom: Math.ceil(rects.at(-1).bottom),
        visible: rects.filter(r => r.bottom <= innerHeight + 1 && r.top >= 0).length,
      }
      check(result.density.visible >= 9, 'Insufficient card density ' + JSON.stringify(result.density))
      return
    }
    if (layout) {
      if (screenshot) {
        await click(name(page.includes('Wide') ? 3 : 5), 'Open details')
        return
      }
      const narrow = page.includes('Overlay')
      for (const collapsed of [false, true]) {
        if (collapsed) {
          await click('.rail-toggle')
          check(find('.app.collapsed') && boot.sidebar_collapsed, 'Collapse preference not saved')
          check(all('.sidebar .nav-item').every(el => el.getAttribute('aria-label') && el.title), 'Missing tooltips')
          await click('.rail-game button')
          check(find('.game-card:popover-open select') && find('.game-card .play-alt') && find('.game-card .btn-play'), 'Game controls unavailable')
          find('.game-card').hidePopover()
        }
        await choose(sort, collapsed ? 'name_asc' : 'name_desc')
        enterText('input.search', 'radio')
        await wait()
        await click('[data-filter=staged]')
        const grid = find('.discover-page .grid')
        const main = find('main.content')
        main.scrollTop = 100
        const top = main.scrollTop
        check(top > 0, 'Expected a scrolling grid')
        const opener = cards()[1].querySelector('.link-title')
        await click(opener, 'Open details')
        check(title() === opener.textContent && drawer()?.matches(':modal') === narrow, 'Wrong drawer or docking mode')
        check(grid === find('.discover-page .grid'), 'Grid replaced')
        if (!narrow) {
          check(cards()[0].offsetTop === cards()[1].offsetTop, 'Docking left only one column')
          check(drawer().offsetWidth >= 420 && drawer().offsetWidth <= 480, 'Wrong drawer width')
        }
        drawer().scrollTop = 150
        check(drawer().scrollTop > 0 && main.scrollTop === top, 'Drawer did not scroll independently')
        await click('.drawer-expand')
        check(drawer()?.matches(':modal') && drawer().offsetWidth > 480, 'Cannot expand drawer')
        await click('.drawer-expand')
        check(drawer()?.matches(':modal') === narrow, 'Cannot restore drawer')
        if (collapsed) await close()
        else {
          if (narrow) drawer().dispatchEvent(new Event('cancel', { cancelable: true }))
          else window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
          await wait()
        }
        check(!drawer() && grid === find('.discover-page .grid') && main.scrollTop === top, 'Scroll position lost')
        check(find('input.search').value === 'radio' && find('[data-filter=staged][aria-pressed=true]') && find(sort).value === boot.library_sort,
          'Search, filter or sort lost')
        for (let n = 0; n < 10 && document.activeElement !== opener; n++) await fetch('/decode-tick', { cache: 'no-store' })
        check(document.activeElement === opener, 'Focus was not restored')
        enterText('input.search', '')
        await wait()
        await click('[data-filter=all]')
      }
      find('main.content').scrollTop = 0
      await click(name(narrow ? 5 : 0), 'Open another project')
      if (!narrow) {
        const original = drawer()
        await click(name(5), 'Switch projects')
        check(title() === name(5).textContent && drawer() === original, 'Project replacement lost the drawer')
      }
      check(!commands.length, 'Browsing started a transfer')
      return
    }
    if (page === 'Library-NoGame-NL') {
      check(find('.app.collapsed .setup-game[aria-label]'), 'Missing Add Game without selection')
      check(control(3, 'install').disabled && !control(5, 'download').disabled, 'No-game action state')
      await click(name(3), 'Open details without a selected game')
      check(drawer() && !find('.track-start:enabled'), 'Tracking allowed without a game')
      check(find('.drawer-history .kb-project')?.textContent.includes('README') && !find('.drawer-history .kb-project')?.textContent.includes('Toets toevoegen'), 'Without a game only documentation should be offered')
      return
    }
    if (page === 'Library-Links') {
      check(title() === 'Homestead', 'Startup mod link failed')
      await close()
      links.push('gtavista://list/GTAVISTA-LIST:Abc123_X')
      bridge.links()
      await wait()
      check(!find('dialog[open]') && find('.discover-page'), 'List link opened')
      links.push('gtavista://mod/extendedshops', 'gtavista://list/GTAVISTA-LIST:Abc123_X')
      bridge.links()
      await wait()
      check(title() === 'ExtendedShops' && !commands.length, 'Runtime mixed link failed')
      return
    }
    if (page === 'Library-Installation') {
      await click('.sidebar .nav-item[aria-label="Installations"]')
      const item = all('.managed-card').find(el => el.querySelector('.managed-url')?.title === examples[1].entry.homepage)
      const opener = item?.querySelector('.detail-trigger')
      await click(opener, 'Inspect linked installation')
      check(drawer() && title() === examples[1].entry.name && find('.install-guide'), 'Wrong linked project')
      check(find('.drawer-history .kb-project')?.textContent.includes('Search README'), 'Linked installation missing repository controls')
      if (screenshot) return
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
      await wait()
      for (let n = 0; n < 10 && document.activeElement !== opener; n++) await fetch('/decode-tick', { cache: 'no-store' })
      check(!drawer() && item.isConnected && document.activeElement === opener, 'Lost linked installation or focus on Escape')
      await click(opener, 'Reopen installation')
      await click('.sidebar .nav-item[aria-label="Mod Library"]')
      check(!drawer() && card(1) && !commands.length, 'Navigation left old details open')
      return
    }
    if (page === 'Library-Sort') {
      check(find(sort).value === 'name_asc' && cards()[0] === card(1), 'Bad default sorting')
      const options = [...find(sort).options]
      check(options.length === 14 && options.every(o => o.text && !o.text.includes('library.')), 'Untranslated sorts')
      for (const option of options) {
        await choose(sort, option.value)
        const key = option.value
        check(preferences.at(-1)?.library_sort === key && boot.library_sort === key, 'Sort not saved')
        if (key === 'added') check(cards()[0] === card(3), 'Missing dates not last')
        if (key === 'updates') check(cards().slice(0, 2).every(c => c.dataset.tone.startsWith('update')), 'Staged update skipped')
        if (key === 'popular') check(cards()[0] === card(5), 'Popularity sorted incorrectly')
      }
      await click('.sidebar-footer button')
      await click('.sidebar ul button')
      check(find(sort).value === boot.library_sort && !commands.length, 'Sort lost on navigation')
      return
    }
    if (page === 'Library-Older') {
      check(!control(1, 'download').disabled && control(1, 'install').disabled, 'Alternate asset accepted')
      check(!control(2, 'download').disabled && !control(2, 'install').disabled, 'Missing ZIP blocked a usable stage')
      await click(name(3), 'Select wardrobe')
      const selector = '.project-drawer .version-pick select'
      await choose(selector, 'v1.0.7')
      check(!find('.project-drawer [data-step=download]').disabled && find('.project-drawer [data-step=install]').disabled,
        'Older release inherited staged files')
      check(!control(3, 'install').disabled && control(3, 'install').title.endsWith('v1.0.8'), 'Card followed picker')
      await close()
      await click(name(3), 'Reopen')
      check(find(selector).value === 'v1.0.8', 'Picker did not reset')
      return
    }
    if (page === 'Library-Blocked') {
      check(control(1, 'install').disabled, 'Missing dependency was ignored')
      await click('.show-all button')
      check(control(3, 'install').disabled, 'Broken build was ignored')
      await click(card(1).querySelector('.card-alert[data-section=requirements]'), 'Review requirements')
      check(drawer() && title() === 'ExtendedShops' && !commands.length, 'Wrong requirements project')
      return
    }
    if (page === 'Library-Corrupt') {
      await click(control(5, 'stage'), 'Stage changed file')
      check(commands.join() === 'stage_download', 'Automatic download on error')
      await click('dialog[open] .dialog-actions .btn-secondary')
      check(commands.join() === 'stage_download,download_mod' && !control(5, 'install').disabled, 'Failed explicit download')
      return
    }
    check(control(1, 'install').textContent === 'Reinstall' && control(2, 'install').textContent === 'Update',
      'Missing reinstall or update')
    check(!control(5, 'download').disabled && control(5, 'stage').disabled && control(5, 'install').disabled, 'Initial states')
    if (page === 'Library-Actions') {
      await click('.sidebar-footer button')
      const toggle = '.auto-stage button[role=switch]'
      check(find(toggle)?.getAttribute('aria-checked') === 'true', 'Automatic staging not enabled by default')
      await click(toggle)
      check(!boot.auto_stage_downloads && find(toggle).getAttribute('aria-checked') === 'false', 'Auto stage setting')
      await click('.sidebar ul button')
    }
    await click(control(5, 'download'), 'Download')
    check(control(5, 'download').dataset.complete === 'true' && !find('.dialog[open]'), 'Download failure')
    if (!boot.auto_stage_downloads) {
      check(!control(5, 'stage').disabled && control(5, 'install').disabled, 'Download did not stop')
      await click('[data-filter=downloaded]')
      check(cards().length === 1 && card(5), 'Downloaded must exclude staged and installed projects')
      await click(control(5, 'stage'), 'Stage')
      check(!cards().length && find('[data-filter=downloaded] .filter-count').textContent === '0',
        'Staging left the project in Downloaded')
      await click('[data-filter=staged]')
      check(card(5) && !card(1) && !card(2), 'Staged must exclude installed projects and staged updates')
      await click('[data-filter=all]')
    }
    check(control(5, 'stage').dataset.complete === 'true' && !control(5, 'install').disabled, 'Stage not ready')
    await click(control(5, 'install'), 'Guide')
    check(title() === 'Real Car Logos' && find('.install-guide')?.textContent.includes('Install.cmd') && find('.track-start'),
      'Wrong installer or missing guide')
    check(commands.join() === (boot.auto_stage_downloads ? 'download_mod' : 'download_mod,stage_download'), 'Unexpected action ' + commands)
    if (page === 'Library-Actions' && !screenshot) {
      check(recorded === undefined, 'Staging set an installed version')
      await click('.project-drawer .pd-nav button:nth-child(3)')
      await click('.project-drawer .version-entry')
      enterText('#version-form input', '1.6')
      await wait()
      await click('button[form="version-form"]')
      check(recorded === '1.6' && !find('#version-form') && drawer(), 'Explicit version edit failed or closed the drawer')
    }
  }
  return { invoke, run }
}
