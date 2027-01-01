// Only the desktop command boundary is simulated. Use the actual release
// selector, transfer controller, receipt cache, and Download / Stage controls.
export const importPages = ['Import-Drawer', 'Import-Older', 'Import-Cancel-NL', 'Import-Stage', 'Import-Framework', 'Import-Limit', 'Import-Unreleased']

export function importFixture({ page, examples, stages, component, find, all, boot, scanned, sources }) {
  const mod = examples[1]
  const current = mod.entry.versions[0]
  const prior = structuredClone(current)
  prior.version = 'v1.1.0'
  prior.asset.url = mod.entry.homepage + '/releases/download/v1.1.0/ExtendedShops-1.1.zip'
  mod.entry.versions.push(prior)
  const selected = page === 'Import-Older' ? prior : current
  const pkg = {
    ...scanned(1, [], ['plugins/ExtendedShops.asi']),
    filename: selected.asset.url.split('/').pop(),
    version: selected.version,
    url: selected.asset.url,
    status: 'downloaded',
  }
  if (page === 'Import-Unreleased') {
    mod.entry.versions.length = 0
    const homepage = mod.entry.homepage
    if (!sources.some(s => s.id === mod.source_id)) {
      sources.push({ id: mod.source_id, name: mod.entry.name, project: homepage, kind: 'github', enabled: true, removable: true, detail: homepage })
    }
    Object.assign(pkg, { filename: 'Author preview.zip', version: 'Local ZIP', url: homepage, project: homepage, identity: null })
  }
  stages.splice(0)
  const calls = []
  const send = value => ({ value: structuredClone(value) })
  const check = (ok, message) => { if (!ok) throw Error(message) }
  const wait = () => new Promise(resolve => setTimeout(resolve, 220))
  const click = async b => {
    check(b && !b.disabled, 'Missing or disabled action')
    b.click()
    await wait()
  }
  const runner = { id: 'vise', project: component.project, version: 'v0.9.5', downloadable: true,
    import_zip: 'VISE-Runner-Bundle-0.9.5-windows-x64.zip', checked_at: new Date().toISOString() }
  boot.auto_stage_downloads = false
  return {
    invoke(cmd, args) {
      if (cmd === 'framework_releases' && !args.online) return send([runner])
      if (page === 'Import-Limit' && (cmd === 'local_release' || cmd === 'download_mod')) {
        calls.push(cmd)
        throw { kind: 'download_too_large', limit_mib: 512, detail: 'Release is too large' }
      }
      if (cmd === 'download_mod' || cmd === 'download_framework') {
        calls.push(cmd)
        throw Error('Unexpected online transfer')
      }
      if (cmd === 'local_framework') {
        check(args.id === runner.id && args.version === runner.version && args.installId === 'example', 'Wrong runner')
        calls.push(cmd)
        return send(null)
      }
      if (cmd === 'local_project_zip') {
        check(page === 'Import-Unreleased' && args.key === mod.key, 'Wrong project for unversioned ZIP')
        calls.push(cmd)
        stages.push(pkg)
        return send(pkg)
      }
      if (cmd === 'local_release') {
        check(args.key === mod.key && args.version === selected.version && args.asset.url === selected.asset.url, 'Wrong release')
        calls.push(cmd)
        if (page === 'Import-Cancel-NL') return send(null)
        stages.push(pkg)
        return send(pkg)
      }
      if (cmd === 'stage_download') {
        check(args.id === pkg.id, 'Wrong receipt')
        calls.push(cmd)
        pkg.status = 'staged'
        return send(pkg)
      }
    },
    async run() {
      if (page === 'Import-Framework') {
        await click(all('.sidebar ul .nav-item')[1])
        await click(find('.import-framework-zip'))
        check(calls.join() === 'local_framework', 'Framework import did not use the local picker')
        return
      }
      await click(find('[data-key="' + mod.key + '"] .link-title'))
      if (page === 'Import-Unreleased') {
        const button = label => all('.mod-page .project-zip-actions button').find(el => el.textContent.trim() === label)
        check(find('.mod-page').innerText.includes('Source saved.'), 'Missing source confirmation')
        check(!find('.mod-page .version-pick'), 'Local project advertised a published release')
        await click(button('Import ZIP'))
        check(find('.mod-page .project-zip-actions').innerText.includes('Author preview.zip'), 'Local ZIP is missing from its project')
        await click(button('Stage'))
        check(calls.join() === 'local_project_zip,stage_download', 'Project ZIP staging was not offline')
        check(button('Open installation guide'), 'Staged ZIP cannot open the install guide')
        return
      }
      if (page === 'Import-Older') {
        const select = find('.version-pick select')
        select.value = prior.version
        select.dispatchEvent(new Event('change', { bubbles: true }))
        await wait()
      }
      const pick = find('.import-zip button')
      check(pick && find('.import-zip').innerText.includes(pkg.filename), 'Wrong expected filename')
      pick.scrollIntoView({ block: 'center', behavior: 'instant' })
      if (page === 'Import-Drawer') return
      if (page === 'Import-Limit') {
        for (const action of [find('.mod-page [data-step="download"]'), pick]) {
          await click(action)
          const dialog = find('.dialog[open]')
          check(dialog?.querySelector('[role=alert]')?.innerText.includes('512 MiB'), 'Missing size limit')
          check(dialog.querySelectorAll('.dialog-actions button').length === 1, 'Offered a retry over the limit')
          if (action !== pick) await click(dialog.querySelector('.dialog-actions button'))
        }
        check(calls.join() === 'download_mod,local_release' && !stages.length, 'Unexpected size-limit path')
        return
      }
      await click(pick)
      check(calls.join() === 'local_release', 'Import should not fetch anything')
      if (page === 'Import-Cancel-NL') {
        check(find('.import-zip button')?.innerText.includes('ZIP importeren') && !stages.length, 'Cancel changed the package')
        return
      }
      const step = name => find('.mod-page [data-step="' + name + '"]')
      check(step('download')?.dataset.complete === 'true' && !step('stage')?.disabled, 'Stage not enabled')
      if (page === 'Import-Older') {
        check(find('[data-key="' + mod.key + '"] [data-step="download"]').dataset.complete === 'false', 'Older release changed the latest card')
        return
      }
      await click(step('stage'))
      check(calls.join() === 'local_release,stage_download' && step('stage').dataset.complete === 'true', 'Offline staging failed')
    },
  }
}
