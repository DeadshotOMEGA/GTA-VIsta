// Synthetic desktop boundary. Exercise the production view, query cache and navigation offline.
export const keyPages = [
  'Overview',
  'Expanded',
  'Linked',
  'Drawer',
  'Reviewed',
  'Partial',
  'Partial-Legacy',
  'Ignore',
  'Narrow-NL',
  'Filters',
  'Switch',
  'NoGame',
  'Error',
  'Stale',
  'Storage',
  'Missing',
  'Tracking',
  'Edit',
  'Observe',
  'Inspect',
  'Hints',
  'README',
  'Export',
  'Discrepancy',
  'Changed',
  'Capture',
  'Edit-NL',
  'Backup',
  'Small',
  'Small-NL',
  'Medium',
  'Medium-NL',
  'Large',
  'Large-NL',
  'NoActions',
  'ExportScopes',
].map((s) => 'Keys-' + s)

export function keyFixture({ page, examples, find, all, enterText, boot }) {
  const check = (ok, name) => {
    if (!ok) throw new Error(name)
  }
  const wait = (ms = 120) => new Promise((resolve) => setTimeout(resolve, ms))
  const click = async (button) => {
    check(button && !button.disabled, 'Missing action ' + button?.textContent)
    button.focus()
    button.click()
    await wait()
  }
  const label = (text) => all('button').find((b) => b.textContent.trim() === text)
  const nl = page.endsWith('-NL')
  const nav = () => find('.sidebar [aria-label="' + (nl ? 'Toetsenbindingen' : 'Key Bindings') + '"]')
  const key = (n) => find('.kb-keys [aria-label^="F' + n + ' ·"]')
  const rows = () => all('button.kb-row')
  const badge = () => nav()?.querySelector('[role=status]')?.textContent
  const send = (value) => ({ value: structuredClone(value) })
  const actions = []
  const add = (key, provider, name, source, path, opts = {}) => {
    actions.push({
      id: String(actions.length),
      provider,
      name,
      key,
      chord: 'F' + key,
      loader: 'vise',
      active: true,
      system: false,
      context: 'global',
      configurable: source === 'setting',
      confidence: source === 'builtin' ? 'default' : source === 'setting' ? 'configured' : 'declared',
      evidence: [
        {
          source,
          path,
          value: 'F' + key,
          selector: source === 'builtin' ? 'keys-1' : source === 'script' ? 'L142' : 'toggle_key',
          version: provider === 'VODKA' ? '0.8.1' : provider.startsWith('VISE') ? '0.9.7' : null,
          reason: name === 'snapshot' ? 'gated' : source,
        },
      ],
      ...opts,
    })
  }
  add(2, 'Harbor Radio', 'Next station', 'setting', '{plugins}/radio.ini', {
    project: 'https://github.com/example/Harbor Radio',
  })
  add(3, 'Weather', 'Developer panel', 'setting', '{mods}/weather.ini', { active: false })
  add(4, 'VISE Menu', 'viseMenu', 'setting', '{plugins}/vise-menu-settings.json', {
    system: true,
    default: 'Insert / F4',
  })
  add(5, 'Wardrobe Studio', 'Open wardrobe', 'setting', '{plugins}/wardrobe.ini')
  add(6, 'Street Camera', 'Toggle viewfinder', 'setting', '{mods}/camera.ini')
  add(6, 'Photo Tools', 'Toggle grid', 'script', '{scripts}/grid.luau')
  for (const [k, n] of [
    [7, 'camera'],
    [8, 'centre'],
    [9, 'performance'],
    [10, 'settings'],
  ]) {
    add(k, 'VODKA', n, 'builtin', '{runner}', { system: true, loader: 'runner' })
  }
  add(10, 'VISE', 'hub', 'builtin', '{runner}/vise_core.dll', { system: true, context: 'unknown' })
  add(10, 'auto_tracker.luau', 'snapshot', 'script', '{scripts}/auto_tracker.luau', {
    project: examples[1].entry.homepage,
    context: 'unknown',
  })
  add(12, 'Status HUD', 'hudMenu', 'script', '{scripts}/status-hud.luau', { confidence: 'default', configurable: true })
  if (page === 'Keys-Linked' || page === 'Keys-Expanded') {
    add(334, 'LootGoblin Tracker', 'lootMenu', 'setting', '{LootGoblin}/server/config.json', {
      chord: 'N', loader: 'application', configurable: true,
      project: 'https://github.com/Matotoru/LootGoblinTracker',
      evidence: [{ source: 'setting', path: '{LootGoblin}/server/config.json', value: 'N',
        selector: 'menuKey', reason: 'application', version: '1.7.0' }],
    })
  }
  const groups = [6, 10].map((key) => ({
    id: String(key),
    key,
    participants: actions.filter((a) => a.key === key).map((a) => a.id),
    kind: key === 6 ? 'conflict' : 'possible',
    reason: key === 6 ? 'matching' : 'uncertain',
    reviewed: false,
  }))
  let revision = 0
  const project = 'https://github.com/example/save-helper'
  const editable = actions.find((a) => a.key === 4)
  Object.assign(editable, {
    stable: 'vise-action',
    edit: { key: 'F4', path: '{plugins}/vise-menu-settings.json', modifiers: false, reset: null },
    project,
  })
  const item = {
    id: 'record',
    label: 'Save Helper',
    owner: project,
    name: 'Show menu',
    context: 'gameplay',
    notes: 'At the marina',
    chord: 'F3',
    date: '2026-12-20T12:00:00Z',
  }
  const workspace = {
    stamp: 'valid',
    owners: [{ id: project, label: 'Save Helper', active: true, version: '4.1.1' }],
    data: { entries: [], preferred: {}, backups: [], history: [] },
    missing: [],
  }
  const prior = {
    id: 'copy',
    stable: 'vise-action',
    label: 'VISE Menu',
    name: 'viseMenu',
    path: editable.edit.path,
    date: item.date,
    version: '0.9.7',
    before: 'F3',
    after: 'F4',
  }
  if (page === 'Keys-Discrepancy') {
    editable.issue = 'discrepancy'
    editable.alternate = 'F3'
    editable.records = ['record']
    workspace.data.entries.push(item)
  }
  if (page === 'Keys-Changed') {
    editable.issue = 'external'
    workspace.data.preferred['vise-action'] = { ...prior, after: 'F3' }
  }
  if (page === 'Keys-Backup') {
    workspace.data.backups.push(prior)
    workspace.data.history.push(prior)
  }
  if (page === 'Keys-NoActions') editable.project = null
  let scans = 0
  let partialAttempt = 0
  const ignored = new Set()
  let last
  const report = (id, rev) => {
    const second = id !== 'example'
    const paths = page === 'Keys-Ignore'
      ? ['invalid.ini', 'other.ini'].filter(path => !ignored.has('{scripts}/' + path))
      : partialAttempt === 2
        ? ['menu.ini', 'keys.json', 'overlay.toml', 'new.cfg']
        : ['menu.ini', 'keys.json', 'overlay.toml', 'controls.cfg']
    const partial = page === 'Keys-Partial-Legacy' || (page === 'Keys-Partial' && partialAttempt < 3)
      || page === 'Keys-Ignore' && paths.length > 0
    return {
      workspace,
      install_id: id,
      revision: rev,
      fingerprint: id,
      scanned_at: page === 'Keys-Ignore' ? new Date().toISOString() : '2026-12-21T18:42:31Z',
      complete: !partial,
      warnings: partial ? { syntax: paths.length } : {},
      ignored_files: [...ignored],
      scan_issues: page === 'Keys-Partial-Legacy' ? undefined : partial
        ? paths.map((path) => ({ reason: 'syntax', scope: 'file', source: '{scripts}', path, count: 1 }))
        : [],
      skipped: partial ? paths.length : 0,
      visited: 316,
      checked: 52,
      bytes: 329458,
      reused: 0,
      unknown: ['{plugins}/map.asi'],
      hints: page === 'Keys-Hints' ? [{ owner: project, file: 'map.asi', chord: 'Home', kind: 'query' }] : [],
      uncertain: ['{scripts}/dynamic.luau'],
      actions: second ? [actions[0]] : page === 'Keys-Missing' && scans > 1 ? [] : actions,
      groups: second ? [] : groups,
      unresolved: second ? 0 : groups.filter((g) => !g.reviewed).length,
    }
  }
  if (nl) boot.sidebar_collapsed = true
  if (page === 'Keys-NoGame') {
    boot.active = null
    boot.installs = []
  }
  if (page === 'Keys-Switch') boot.installs.push({ ...boot.installs[0], id: 'second', label: 'Game B' })
  return {
    invoke(cmd, args) {
      if (cmd === 'mod_appearances')
        return send({ [examples[1].key]: { name: 'LootGoblin Tracker', image_revision: null } })
      if (args?.installId === 'second' && cmd === 'tracking_state')
        return send({ phase: 'idle', record: null, events: 0 })
      if (args?.installId === 'second' && cmd === 'installation_report')
        return send({ findings: [], history: [], warnings: [] })
      if (cmd === 'set_active') {
        boot.active = args.id
        return send(boot)
      }
      if (cmd === 'framework_scan')
        return send({
          install_id: args.installId,
          binding_revision: String(++revision),
          fingerprint: args.installId,
          runner: 'VODKA',
          components: [],
          mods: [],
          issues: [],
          scanned_at: new Date().toISOString(),
          rules_origin: 'bundled',
        })
      if (cmd === 'ignore_binding_scan_file' && page === 'Keys-Ignore') {
        check(args.installId === 'example' && args.revision === String(revision), 'Wrong scan identity')
        if (args.ignore) ignored.add(args.file)
        else ignored.delete(args.file)
        return send(report(args.installId, args.revision))
      }
      if (cmd === 'scan_key_bindings') {
        scans++
        if (page === 'Keys-Error' && scans === 1) throw { kind: 'other', detail: 'Interrupted' }
        const r = report(args.installId, args.revision)
        if (page === 'Keys-Switch' && args.installId === 'example' && scans === 2)
          return { value: wait(900).then(() => r) }
        return send(r)
      }
      if (cmd === 'inspect_binding_config') {
        check(args.installId === 'example' && args.revision === String(revision), 'wrong file inspection scope')
        return send({ file: 'Demo.ini', owner: null, rows: [['Shortcuts.Map', 'Shift+F6'], ['Open', 'Home']] })
      }
      if (cmd === 'binding_readme') {
        check(args.clue === '#controls--hotkeys' && args.project === project, 'wrong clue')
        return send({
          project,
          token: 'known',
          checked: item.date,
          reference: 'v4.1.1',
          alternatives: ['F6 and Insert are alternative menu keys.'],
          warnings: ['F2 may overlap with another runner.'],
          findings: [
            { id: 'toggle', name: 'Open menu', chord: 'F2', url: project, heading: 'Controls & Hotkeys' },
            { id: 'auto', name: 'Toggle autosave', chord: 'F8', url: project, heading: 'Controls & Hotkeys' },
          ],
          sections: [
            {
              heading: 'Configuration',
              lines: ['SaveHelper.ini', '[hotkeys]', 'toggle = F2', 'autosave = F8'],
              url: project,
            },
          ],
        })
      }
      if (cmd === 'change_binding' || cmd === 'binding_export') {
        last = args.request
        check(args.stamp === 'valid' && args.installId === boot.active, 'wrong identity')
        if (cmd === 'binding_export') return send(page !== 'Keys-ExportScopes')
        if (last.op === 'edit' && !last.commit)
          return send({
            path: editable.edit.path,
            token: 'review',
            before: 'F4',
            after: 'F3',
            from: '115',
            to: '114',
            conflicts: [],
            shared: [],
            differences: last.kind === 'recover' ? ['3  "toggle_vk": 115 → "toggle_vk": 114', '4  "width": 720 → "width": 640'] : [],
          })
        if (last.commit === 'review')
          Object.assign(editable, { id: 'moved', key: 3, chord: 'F3', edit: { ...editable.edit, key: 'F3' } })
        if (last.op === 'confirm') {
          editable.issue = null
          editable.alternate = null
        }
        return send(null)
      }
      if (cmd === 'review_key_binding') {
        check(args.installId === boot.active && args.revision === String(revision), 'Wrong review identity')
        const error = { 'Keys-Stale': 'stale', 'Keys-Storage': 'storage', 'Keys-Tracking': 'tracking' }[page]
        if (error) throw { kind: 'other', detail: 'keyBindings.' + error }
        groups.find((g) => g.id === args.groupId).reviewed = args.decision === 'keep'
        return send(report(args.installId, args.revision))
      }
      if (['play', 'launch', 'download_mod', 'save_project_match'].includes(cmd))
        throw Error('Unexpected command ' + cmd)
    },
    async run() {
      await click(nav())
      const select = async (el, value) => {
        el.value = value
        el.dispatchEvent(new Event('change', { bubbles: true }))
        await wait()
      }
      if (/^Keys-(Small|Medium|Large)/.test(page)) {
        await click(key(4))
        await click(rows()[0])
        check(find('.kb-picker'), 'Editor unavailable')
        check(document.activeElement.matches('.drawer-close'), 'No initial focus')
        for (const el of all('.kb-tools,.kb-picker,.kb-grid,.kb-line,.kb-detail,.kb-page')) {
          check(
            el.scrollWidth <= el.clientWidth + 2,
            'Overflow ' + el.className + ' ' + el.scrollWidth + '/' + el.clientWidth,
          )
        }
        await click(find('.drawer-close'))
        check(document.activeElement === rows()[0], 'Return focus')
        return
      }
      if (page === 'Keys-NoActions') {
        await click(label('Find shortcuts'))
        await select(find('.kb-page-tools select'), project)
        await click(label('Search README'))
        enterText('.kb-clue input', '#controls--hotkeys')
        await wait()
        await click(find('.kb-clue button'))
        check(all('.kb-result').length === 2, 'No findings for installed project')
        await click(all('.drawer-close').at(-1))
        check(!last && badge() === '2', 'Cancel saved documentation')
        return
      }
      if (page === 'Keys-ExportScopes') {
        await click(label('Available'))
        await click(label('Export bindings'))
        const choose = () => find('dialog[open] select')
        await select(choose(), 'csv')
        await click(label('Save as…'))
        check(last.current && last.available.length === 3 && !last.ids.length && choose(), 'CSV scope or cancellation')
        await select(all('dialog[open] select')[1], 'false')
        await click(label('Save as…'))
        check(!last.current, 'scope override')
        await select(choose(), 'json')
        check(all('dialog[open] select').length === 1, 'JSON scope override')
        return
      }
      if (page === 'Keys-Backup') {
        await click(find('.sidebar [aria-label="Settings"]'))
        await wait(500)
        const section = find('.kb-project')
        check(section, 'No backup section')
        await click(section.querySelector('summary'))
        await click(section.querySelector(':scope > details > summary'))
        check(label('Compare backup')?.getClientRects().length, 'Compare backup should be visible')
        await click(label('Compare backup'))
        check(find('dialog[open] input[type=checkbox]'), 'Recovery should require approval')
        return
      }
      if (page === 'Keys-Export') {
        await click(label('Export bindings'))
        check(find('dialog[open] select').value === 'html', 'format')
        if (location.search.includes('still')) return
        await click(label('Save as…'))
        check(last.format === 'html' && !last.current, 'wrong scope')
        return
      }
      if (page === 'Keys-Inspect' || page === 'Keys-Hints') {
        const hint = page === 'Keys-Hints'
        await click(label(hint ? 'Plugin hints · 1' : 'Inspect config'))
        if (!hint) {
          enterText('input[aria-label="Filter results"]', 'Shift')
          await wait()
        }
        check(all('.kb-discovery button').length === 1, 'expected one choice')
        await click(find('.kb-discovery button'))
        const chord = hint ? 'Home' : 'Shift+F6'
        check(!last && find('.kb-picker kbd').textContent === chord, 'inspect should prefill only')
        if (hint) enterText('.kb-tools input[placeholder="Open menu"]', 'Map')
        await wait()
        await click(label('Save binding'))
        check(last.op === 'observe' && last.name === 'Map' && last.chord === chord, 'save verified observation')
        check(hint ? last.owner === project : last.label === 'Demo' && last.notes.includes('Shortcuts.Map'), 'preserve source')
        return
      }
      if (page === 'Keys-Observe') {
        await click(key(8))
        await click(label('Add Binding · F8'))
        check(find('.kb-picker kbd').textContent === 'F8', 'missing prefill')
        enterText('.kb-tools input[placeholder="Open menu"]', 'Radar')
        await wait()
        if (location.search.includes('still')) return
        await click(label('Save binding'))
        check(last.op === 'observe' && last.chord === 'F8' && last.name === 'Radar', 'save observation')
        return
      }
      if (
        ['Keys-Edit', 'Keys-Edit-NL', 'Keys-README', 'Keys-Discrepancy', 'Keys-Changed', 'Keys-Capture'].includes(page)
      ) {
        await click(key(4))
        await click(rows()[0])
        if (page === 'Keys-README') {
          await click(label('Search README'))
          enterText('.kb-clue input', '#controls--hotkeys')
          await wait()
          await click(find('.kb-clue button'))
          check(all('.kb-result').length === 2, 'Search results')
          await click(find('.kb-result input'))
          if (location.search.includes('still')) return
          await click(all('button').find((b) => b.textContent.includes('Add selected bindings')))
          check(last.selected.join(',') === 'toggle', 'selection')
          return
        }
        if (page === 'Keys-Discrepancy') {
          check(label('Confirm F3') && label('Confirm F4') && label('Investigate later'), 'no discrepancy')
          check(
            !all('.kb-suggestions button').some((b) => /^F[34]$/.test(b.textContent.trim())),
            'disputed keys suggested',
          )
          if (location.search.includes('still')) return
          await click(label('Confirm F3'))
          check(last.choice === 'F3', 'confirmation')
          return
        }
        if (page === 'Keys-Changed') {
          await click(label('Reapply'))
          check(label('Save changes'), 'no reapply preview')
          return
        }
        if (page === 'Keys-Capture') {
          await click(label('Press a key'))
          window.dispatchEvent(
            new KeyboardEvent('keydown', { key: 'F7', repeat: true, bubbles: true, cancelable: true }),
          )
          await wait()
          check(find('.kb-picker kbd').textContent === 'F4', 'Repeat was accepted')
          window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
          await wait()
          check(label('Press a key') && find('.kb-detail'), 'capture escaped drawer')
          await click(label('Press a key'))
          find('.kb-grid button').focus()
          await wait()
          check(
            label('Press a key') && window.dispatchEvent(new KeyboardEvent('keydown', { key: 'F1', cancelable: true })),
            'Blur failed',
          )
          await click(label('Press a key'))
          window.dispatchEvent(new KeyboardEvent('keydown', { key: 'F9', bubbles: true, cancelable: true }))
          await wait()
          check(find('.kb-picker kbd').textContent === 'F9' && !last, 'capture wrote directly')
          return
        }
        await click(find('.kb-grid button:nth-child(3)'))
        if (nl) return
        await click(label('Preview change'))
        check(label('Save changes') && last.key === 'F3' && !last.commit, 'Preview bypassed')
        if (location.search.includes('still')) return
        await click(label('Save changes'))
        await wait(400)
        check(
          last.commit === 'review' && find('.kb-picker kbd')?.textContent === 'F3',
          'lost selection after rebinding',
        )
        return
      }
      if (page === 'Keys-NoGame') {
        check(!badge() && !scans, 'Unselected game was scanned')
        await click(find('main .empty button'))
        check(!find('.kb-page') && !find('.sidebar'), 'Wizard did not open')
        return
      }
      if (page === 'Keys-Error') {
        check(find('.kb-page [role=alert]') && !badge(), 'Error hidden')
        await click(label('Retry'))
      }
      check(all('.kb-keys button').length === 12 && badge() === '2', 'Missing keyboard or wrong key count')
      check(!find('.kb-page button[aria-pressed=true]:disabled'), 'Unexpected filter')
      if (page === 'Keys-Linked') {
        await click(rows().find(row => row.innerText.includes('LootGoblin Tracker') && row.innerText.includes('menu')))
        check(document.body.innerText.includes('Settings, Native, Keyboard'), 'Missing linked configuration instructions')
        return
      }
      if (page === 'Keys-Expanded') {
        const groups = all('.kb-key-groups button')
        check(groups.length === 5, 'Missing keyboard groups')
        for (const index of [1, 3, 4, 2]) {
          await click(groups[index])
          check(groups[index].getAttribute('aria-pressed') === 'true', 'Group selection lost')
          check(all('.kb-keys button').length > 0, 'Empty keyboard group')
        }
        check(all('.kb-keys button').length >= 36, 'Missing letters or digits')
        return
      }
      if (page === 'Keys-Error') {
        check(scans === 2, 'Retry count')
        return
      }
      if (page === 'Keys-Ignore') {
        const choice = action => find('dialog[open] button[aria-label="' + action + '"]')
        await click(find('.kb-scan-banner button'))
        await click(choice('Ignore {scripts}/invalid.ini'))
        check(label('Available').disabled && find('.kb-scan-banner').innerText.includes("1 file couldn't be checked"), 'Ignoring one file unlocked an incomplete scan')
        await click(choice('Ignore {scripts}/other.ini'))
        check(!label('Available').disabled && !find('.kb-scan-banner'), 'Ignoring all skipped files did not complete the scan')
        check(find('dialog[open]').innerText.includes('Ignored files (2)'), 'Ignored files are not visible after completion')
        await click(label('Close'))
        await click(label('Rescan'))
        check(!label('Available').disabled, 'Rescan forgot the ignored files')
        await click(label('Scan details'))
        await click(choice('Stop ignoring {scripts}/invalid.ini'))
        check(label('Available').disabled && choice('Ignore {scripts}/invalid.ini'), 'Restored file was not scanned')
        return
      }
      if (page === 'Keys-Partial-Legacy') {
        const banner = find('.kb-scan-banner')
        check(banner?.innerText.includes('Scan incomplete'), 'Missing fallback headline')
        await click(banner.querySelector('button'))
        check(find('dialog[open]')?.innerText.includes('Unsupported text or invalid format (4)'), 'Missing aggregate issues')
        return
      }
      if (page === 'Keys-Partial') {
        const banner = () => find('.kb-scan-banner')
        check(
          label('Available').disabled && banner()?.innerText.includes("4 files couldn't be checked")
            && key(1).dataset.tone === 'incomplete' && rows().length > 0,
          'Partial scan should show bindings and withhold suggestions',
        )
        const opener = banner().querySelector('button')
        await click(opener)
        const details = find('dialog[open]')
        check(details?.innerText.includes('{scripts}/controls.cfg'), 'Missing skipped file')
        check(details.innerText.includes('Needs verification') && details.innerText.includes('{scripts}/dynamic.luau'), 'Missing dynamic input section')
        check(details.contains(document.activeElement), 'Scan issues did not receive keyboard focus')
        await click(label('Close'))
        check(document.activeElement === opener, 'Scan issues did not restore focus')
        if (location.search.includes('still')) return
        await click(label('Export bindings'))
        check(find('dialog[open] select'), 'Export is unavailable during a partial scan')
        await click(label('Save as…'))
        check(last?.format === 'html', 'Export failed during partial scan')
        await click(key(4))
        await click(rows()[0])
        check(label('Preview change')?.disabled, 'Configuration edit is available during partial scan')
        check(find('.kb-detail').innerText.includes('before it can change this binding'), 'Missing edit explanation')
        await click(find('.kb-detail .kb-scan-help button'))
        check(find('dialog[open] .kb-scan-details'), 'Editor could not open scan issues')
        await click(label('Close'))
        await click(find('.drawer-close'))
        await click(key(10))
        await click(rows()[0])
        check(find('.kb-review button')?.disabled, 'Conflict review is available during partial scan')
        check(find('.kb-detail').innerText.includes('before it can save a conflict review'), 'Missing review explanation')
        await click(all('.kb-detail button').find((button) => button.textContent === 'Show scan issues'))
        check(find('dialog[open] .kb-scan-details'), 'Review could not open scan issues')
        await click(label('Close'))
        await click(find('.drawer-close'))
        await click(key(8))
        await click(label('Add Binding · F8'))
        enterText('.kb-tools input[placeholder="Open menu"]', 'Radar')
        await wait()
        await click(label('Save binding'))
        check(last.op === 'observe' && last.chord === 'F8', 'Observation blocked during partial scan')
        partialAttempt++
        await click(label('Scan again'))
        check(banner()?.innerText.includes('The same 4 files are still skipped'), 'Repeated issues were not identified')
        partialAttempt++
        await click(label('Scan again'))
        check(banner()?.innerText.includes("4 files couldn't be checked"), 'Different files were called the same')
        partialAttempt++
        await click(label('Scan again'))
        check(!banner() && !label('Available').disabled, 'Complete scan did not restore suggestions')
        return
      }
      if (page === 'Keys-Overview') {
        await click(find('.sidebar [aria-label="Mod Library"]'))
        await click(nav())
        check(
          scans === 1 && rows().length === 12 && key(10).dataset.tone === 'possible',
          'Duplicate scan or wrong projection',
        )
        return
      }
      if (page === 'Keys-Filters') {
        for (const [name, n] of [
          ['Conflicts', 5],
          ['Editable', 1],
          ['Configure in mod', 4],
          ['Read-only', 7],
          ['Reviewed', 0],
        ]) {
          await click(label(name))
          check(rows().length === n, 'Filter ' + name + ' got ' + rows().length)
        }
        await click(label('Available'))
        check(all('.kb-free kbd').length === 3, 'Available')
        await click(label('Clear filters'))
        await click(find('.kb-filters input'))
        check(rows().length === 13, 'Disabled')
        await click(key(10))
        enterText('input.search', 'auto_tracker')
        await wait()
        check(rows().length === 1, 'Search/filter combination')
        const opener = rows()[0]
        await click(opener)
        check(document.activeElement.matches('.drawer-close'), 'Close did not receive focus')
        window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
        await wait()
        check(
          rows().length === 1 && document.activeElement === opener && !find('dialog[open]'),
          'Focus or filters lost',
        )
        await click(label('Clear filters'))
        await click(key(6))
        await click(rows()[0])
        await click(label('Keep both'))
        check(badge() === '1', 'Wrong reviewed count')
        await click(label('Reopen'))
        check(badge() === '2', 'Reopen')
        return
      }
      await click(key(10))
      check(
        rows().length === 3 && rows()[0].textContent.includes('LootGoblin Tracker'),
        'F10 participants or custom name',
      )
      await click(rows()[0])
      check(
        all('.kb-peer').length === 3 && find('.kb-evidence code').textContent.includes('auto_tracker'),
        'Evidence missing',
      )
      if (nl) {
        check(find('dialog:modal') && find('.app.collapsed') && label('Alle behouden'), 'Narrow light drawer')
        await click(find('.drawer-close'))
        check(rows().length === 3, 'Modal close lost filter')
        return
      }
      check(!find('dialog:modal'), 'Expected docked drawer')
      if (page === 'Keys-Switch' || page === 'Keys-Missing') {
        await click(label('Rescan'))
        if (page === 'Keys-Missing') {
          check(!find('.kb-detail') && document.body.innerText.includes('disappeared'), 'Missing action kept')
          return
        }
        const select = find('#game-switcher select')
        select.value = 'second'
        select.dispatchEvent(new Event('change', { bubbles: true }))
        await wait(1200)
        check(
          !find('.kb-detail') && !badge() && rows().length === 1 && rows()[0].textContent.includes('Harbor Radio'),
          'Old results leaked',
        )
        return
      }
      if (page === 'Keys-Drawer') return
      await click(label('Keep all'))
      if (page === 'Keys-Reviewed') {
        check(badge() === '1' && label('Reopen') && key(10).dataset.tone === 'reviewed', 'Review not synced')
        await click(label('Reviewed'))
        check(rows().length === 3, 'Reviewed filter')
      } else check(badge() === '2' && find('.kb-detail [role=alert]') && !label('Reopen'), 'False success after error')
    },
  }
}
