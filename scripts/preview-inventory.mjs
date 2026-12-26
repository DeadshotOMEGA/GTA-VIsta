// Only the Tauri boundary is simulated. Exercise the shipped views together against one scan.
export const inventoryPages = [
  'Inventory-Compare', 'Inventory-Files', 'Inventory-Keep', 'Inventory-Disable',
  'Inventory-Changed', 'Inventory-Removed', 'Inventory-Renamed-NL', 'Inventory-Incomplete', 'Inventory-Guide',
]

// Serialized into each isolated test tab by test-preview-network.mjs.
export function inventoryFixture({ page, result, examples, stages, component, find, all, scanned }) {
  const loot = examples[2]
  const project = loot.entry.homepage
  const nested = '{mods}/shvi/plugins/auto_tracker.asi'
  const script = '{exe}/scripts/auto_tracker.luau'
  const runtime = '{mods}/ScriptHookVI.dll'
  const renamed = page === 'Inventory-Renamed-NL'
  const top = '{exe}/plugins/' + (renamed ? 'tracker_copy.asi' : 'auto_tracker.asi')
  const roots = {
    mods: 'D:\\VODKA\\mods', plugins: 'D:\\VODKA\\plugins', scripts: 'D:\\VODKA\\scripts',
    native: ['D:\\VODKA\\mods'], native_enabled: true, vise: true, luau: true, vicehook: true,
    shvi: true, bridge: false,
  }
  let reviewed = false
  let enabled = true
  let incomplete = page === 'Inventory-Incomplete'
  let removed = incomplete
  let changed = false
  let scans = 0
  const decisions = []
  const check = (ok, message) => { if (!ok) throw new Error(message) }
  const checkRequest = (ok, message) => {
    if (!ok) result.errors.push(message)
  }
  const staged = scanned(2, [], ['plugin/build/ScriptHookVI.dll', 'plugin/build/auto_tracker.asi', 'scripts/auto_tracker.luau'])
  staged.inspection.interfaces = { 'plugin/build/auto_tracker.asi': ['shvi'] }
  stages.splice(0, stages.length, staged)

  const entry = (path, loader, role, byte, toggle, active = true) => ({
    path, name: path.split('/').pop(), loader, role, enabled: active, eligible: active,
    location: path.replace('{mods}', roots.mods).replace('{exe}', 'D:\\VODKA').replaceAll('/', '\\') + (active ? '' : '.off'),
    sha256: byte.repeat(64), size: 4096, toggle, linkable: true, owner: null,
    project: role === 'runtime' ? null : project,
    version: role === 'runtime' ? null : '1.6.1', evidence: [path.slice(0, path.lastIndexOf('/')) + ' · ' + loader],
  })
  function snapshot() {
    const files = [entry(nested, 'shvi', 'plugin', 'a', false), entry(script, 'vise', 'script', 'b', true),
      entry(runtime, 'native', 'runtime', 'c', true)]
    if (!removed) files.push(entry(top, 'vise', 'plugin', changed ? 'd' : 'a', true, enabled))
    const managed = files.map(({ name, path, enabled, sha256, version, project }) => ({
      name, path, enabled, sha256, installed_version: version, changed: false, candidates: [],
      evidence: project ? 'recorded' : null, link: project ? { url: project, method: 'bat', version, installer_url: null } : null,
    }))
    const conflicts = !enabled || removed ? [] : [{
      id: changed ? 'new-pair' : 'pair', a: top, b: nested, reviewed,
      disable: changed || renamed ? null : top, kind: changed ? 'version' : renamed ? 'renamed' : 'duplicate',
    }]
    return { files, roots, managed, conflicts, warnings: incomplete ? ['Could not read D:\\VODKA\\plugins'] : [],
      installation: { findings: [], history: [], warnings: [] } }
  }

  const sleep = () => new Promise(resolve => setTimeout(resolve, 125))
  const click = async selector => {
    const button = typeof selector === 'string' ? find(selector) : selector
    check(button?.getClientRects().length && !button.disabled, 'Missing or disabled control ' + selector)
    button.click()
    await sleep()
  }
  const nav = index => click(all('.sidebar ul .nav-item')[index])
  const card = '.discover-page .card[data-key="' + loot.key + '"]'
  const alert = card + ' .card-alert[data-section=conflicts]'
  const row = path => '.inventory-file[data-path="' + path + '"]'
  const count = () => Number(find('.nav-count.issues')?.textContent ?? '0')
  const compare = 'dialog:modal .conflict-compare'
  const review = async () => {
    await click('.conflict-list .conflict-review')
    check(find(compare), 'Comparison did not open')
  }
  const checkReadOnly = () => {
    const file = find(row(nested))
    check(file?.textContent.includes('ScriptHookVI'), 'Nested file missing ScriptHookVI association')
    check(!file.querySelector('button[role=switch]:enabled'), 'Unsupported nested toggle is available')
    check(find(row(script)) && find(row(runtime)), 'Companion script or shared runtime disappeared')
  }

  return {
    invoke(cmd, args) {
      if (cmd === 'installed') {
        // Only the historical toggle allowlist is exposed through the older installed endpoint.
        const foreign = snapshot().files.filter(f => f.toggle)
        return { value: { build_id: 'vodka', build_name: 'VODKA', mods_dir: roots.mods,
          state: { mods: {}, pinned: [] }, can_play: false, package_versions: {}, foreign,
          repair: { problems: [], roots_missing: false } } }
      }
      if (cmd === 'framework_scan') {
        checkRequest(args.installId === 'example', 'Scan crossed game profiles')
        scans++
        const inventory = snapshot()
        const shvi = { ...component, id: 'shvi', path: runtime, project: null, name: 'ScriptHookVI', version: null }
        const mods = inventory.files.filter(f => f.project).map(f => ({ ...f,
          status: f.enabled ? 'detected' : 'disabled', dependencies: [] }))
        return { value: { install_id: 'example', runner: 'VODKA', scanned_at: new Date().toISOString(), session_at: null,
          rules_origin: 'bundled', components: [component, shvi], mods, issues: [], inventory } }
      }
      if (cmd === 'manage_scan' || cmd === 'installation_report') result.errors.push('Ignored shared inventory for ' + cmd)
      if (cmd === 'review_duplicate') {
        checkRequest(args.installId === 'example' && args.id === 'pair', 'Wrong conflict or game')
        decisions.push(args.action)
        if (args.action === 'disable') {
          checkRequest(!reviewed && enabled && !removed && !renamed, 'Attempted an unsafe disable')
          if (page === 'Inventory-Changed') {
            changed = true
            throw { kind: 'conflict', detail: 'Files or loader settings changed. Rescan and review both copies again.' }
          }
          enabled = false
        } else if (args.action === 'keep' || args.action === 'reopen') reviewed = args.action === 'keep'
        else result.errors.push('Unexpected action ' + args.action)
        return { value: null }
      }
      if (cmd === 'set_foreign_enabled') {
        checkRequest(args.installId === 'example' && !enabled && args.path === top && args.enabled, 'Only the disabled copy in the reviewed game can be restored')
        enabled = true
        decisions.push('restore')
        return { value: null }
      }
    },
    async run() {
      check(scans > 0 && find(card), 'Missing shared inventory or catalog')
      if (incomplete) {
        check(find('.inventory-warning') && !find('.card [data-status=source]'), 'Incomplete scan implied Source only')
        check(find(card + ' [data-status=updateStaged]'), 'Known local evidence lost')
        incomplete = false
        await click('.inventory-warning button')
        check(!find('.inventory-warning') && find('.card [data-status=source]'), 'Rescan did not recover')
        return
      }
      if (page === 'Inventory-Guide') {
        await click(card + ' [data-step=install]')
        const warning = find('.install-guide .pd-caution')?.textContent
        check(!find('.destination-list') && warning?.includes('auto_tracker.asi') && warning.includes(roots.plugins),
          'Missing inline warning about the second loader ' + warning)
        check(staged.inspection.payloads.every(file => find('.install-guide').textContent.includes(file)), 'Lost staged files')
        check(!result.opened && !decisions.length, 'Opening guide started another action')
        return
      }
      check(find(alert) && all('.card-alert[data-section=conflicts]').length === 1 && count() === 1,
        'Library should flag just the affected project')
      if (page === 'Inventory-Compare') {
        await click(alert)
        await click('.conflict-review')
        const text = find(compare)?.textContent
        check(text?.includes(roots.mods + '\\shvi\\plugins\\auto_tracker.asi') &&
          text.includes(roots.plugins + '\\auto_tracker.asi'), 'Comparison missing loader paths')
        check(text.includes('VISE') && text.includes('ScriptHookVI') && find('.keep-both') && find('.disable-copy'),
          'Comparison missing loader evidence or controls')
        check(!decisions.length, 'Opening the comparison modified files')
        return
      }
      await nav(1)
      check(find('.conflict-list .conflict-review'), 'Frameworks missed the conflict')
      if (page === 'Inventory-Files') {
        await nav(2)
        const group = '.managed-card[data-project="' + project + '" i]'
        check(find(group + ' .conflict-review'), 'Installations missed the conflict')
        await click(group + ' button.project-toggle')
        const paths = all(group + ' .project-file .path').map(el => el.textContent.replaceAll('\\', '/'))
        check(paths.some(p => p.includes('shvi/plugins/auto_tracker.asi')) &&
          paths.some(p => p.includes('scripts/auto_tracker.luau')), 'Nested plugin or companion lost from the project')
        await nav(3)
        checkReadOnly()
        check(find(row(top) + ' button[role=switch]:enabled'), 'Supported VISE toggle missing')
        await click(row(nested) + ' .detail-trigger')
        check(find('.project-drawer[open] .mod-page h1')?.textContent === loot.entry.name, 'Wrong project for nested plugin')
        await click('.drawer-close')
        checkReadOnly()
        check(!decisions.length, 'Inspecting a linked file changed the conflict')
        return
      }
      if (page === 'Inventory-Removed') {
        removed = true
        await nav(2)
        await click('.manage-page .page-head .row > button:last-child')
        await nav(0)
        check(!find(alert) && !count() && !decisions.length, 'Stale duplicate after external removal')
        await nav(3)
        checkReadOnly()
        check(!find(row(top)), 'Removed copy remains visible')
        return
      }
      await review()
      if (renamed) {
        check(document.body.innerText.includes('Mogelijk hernoemd duplicaat'), 'Renamed warning missing')
        check(!find('.disable-copy:enabled'), 'Renamed plugin was offered for disabling')
        return
      }
      if (page === 'Inventory-Keep') {
        await click('.keep-both')
        check(reviewed && !count(), 'Reviewed conflict still active')
        await nav(0)
        check(!find(alert), 'Reviewed warning remained on the card')
        await nav(1)
        const previous = scans
        await click('.fw-page .page-head .row > button:last-child')
        check(scans > previous && !count(), 'Review was lost on rescan')
        await click('.reviewed-conflicts summary')
        await click('.reviewed-conflicts .conflict-review')
        check(!find('.disable-copy:enabled'), 'Reviewed conflict can be disabled without reopening')
        await click('.reopen-conflict')
        await nav(0)
        check(find(alert) && count() === 1 && decisions.join(',') === 'keep,reopen', 'Could not restore the warning')
        return
      }
      await click('.disable-copy')
      check(!decisions.length && enabled, 'Disable happened without confirmation')
      if (page === 'Inventory-Disable') {
        await click('dialog:modal .dialog-actions .btn-ghost')
        check(!find(compare) && !decisions.length && enabled && count() === 1, 'Cancel did not preserve both copies')
        await review()
        await click('.disable-copy')
      }
      await click('.confirm-disable')
      if (changed) {
        check(enabled && count() === 1 && decisions.join() === 'disable', 'Changed pair was disabled')
        check(document.body.innerText.includes('changed') || document.body.innerText.includes('Possible version conflict'),
          'No feedback after stale review')
        return
      }
      check(!enabled && !count(), 'Disabled copy left a conflict')
      await nav(0)
      check(!find(alert), 'Card warning did not clear')
      await nav(3)
      checkReadOnly()
      const toggle = row(top) + ' button[role=switch]'
      check(find(toggle)?.getAttribute('aria-checked') === 'false', 'Copy was not parked')
      await click(toggle)
      check(enabled && decisions.join() === 'disable,restore' && count() === 1, 'Restore did not recheck active duplicates')
      await nav(0)
      check(find(alert), 'Restoring the second copy did not warn')
    },
  }
}
