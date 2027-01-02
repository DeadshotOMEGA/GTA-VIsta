// Offline smoke test of the built UI. The mocked desktop bridge cannot launch
// an installer or read any game, user profile, GitHub or GTA Hub data.
import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { createServer } from 'node:http'
import { basename, dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync } from 'node:fs'
import assert from 'node:assert/strict'
import { libraryFixture, libraryPages } from './preview-library.mjs'
import {reviewFixture,reviewPages} from './preview-project-review.mjs'
import { detailsFixture, detailsPages } from './preview-project-details.mjs'
import { keyFixture, keyPages } from './preview-key-bindings.mjs'
import { importFixture, importPages } from './preview-import.mjs'
import { portableFixture, portablePages } from './preview-portable.mjs'
import { recoveryFixture, recoveryPages } from './preview-recovery.mjs'
import { inventoryFixture, inventoryPages } from './preview-inventory.mjs'

const root = fileURLToPath(new URL('../', import.meta.url))
const ui = join(root, 'app/dist')
const { version } = JSON.parse(readFileSync(join(root, 'app/package.json')))
const edge = process.env.EDGE_PATH || join(process.env['ProgramFiles(x86)'], 'Microsoft/Edge/Application/msedge.exe')
const target = resolve(root, 'target')
mkdirSync(target, { recursive: true })
const writeImages = process.argv.includes('--screenshots')
const filterPages = ['Discover-Filters', 'Discover-Older-NL', 'Discover-Inventory', 'Discover-NoGame']
if (writeImages) mkdirSync(join(root, 'dist'), { recursive: true })

function groupedFixture(page) {
  const { framework_rules: rules } = JSON.parse(readFileSync(join(root, 'crates/core/data/frameworks/index.json'), 'utf8'))
  const vise = 'https://github.com/letilav0/VISE'
  const wardrobe = 'https://github.com/SirReborn/wardrobe-studio'
  const files = []
  const components = []
  const mods = []
  function add(id, path, url = null, version = null) {
    const rule = [...rules.frameworks, ...rules.mods].find(r => r.id === id)
    const name = path.split('/').pop()
    const link = url && { url, method: url === wardrobe ? 'bat' : 'manual', installer_url: null, version }
    files.push({ name, path, enabled: true, sha256: 'example-' + name, changed: false, link,
      installed_version: version, evidence: link ? 'recorded' : null,
      candidates: link ? [{ url, version, reason: 'linked', installer_url: null }] : [] })
    const row = { path, name: rule.name, project: rule.project ?? null, version, status: 'detected',
      dependencies: [], evidence: rule.parent === 'vise' ? ['SHA-256 matches the VISE installer manifest.'] : [] }
    if (rules.frameworks.includes(rule)) components.push({ ...row, id, provides: [], parent: rule.parent ?? null })
    if (!path.startsWith('{exe}/') || path.startsWith('{exe}/plugins/')) mods.push({ ...row, project: url ?? row.project })
  }
  // The installer also ships unrelated dependencies. Only the five plugins
  // belong to VISE by parentage. The bridge has an explicit link.
  for (const id of ['vise-luau', 'vise-menu', 'vise-mnk', 'vise-textures', 'vise-vfs']) add(id, '{exe}/plugins/' + id + '.asi')
  add('vise-vicehook', '{exe}/ViceHook.dll', vise, 'v0.9.1')
  files.push({ ...files[0], path: '{exe}/vise_core.dll', name: 'vise_core.dll', sha256: 'example-core' },
    { ...files[0], path: '{exe}/xinput1_4.dll', name: 'xinput1_4.dll', sha256: 'example-proxy' })
  const bundle_files = files.slice(-2).map(({ path, sha256 }) => ({ path, sha256, project: vise }))
  // Older profiles can have one saved link per file. A new profile can
  // instead recognize the same four files from the local setup record.
  const recorded = page === 'Project-Detected-NL' ? null : wardrobe
  const wardrobeFiles = []
  for (const [id, path] of [
    ['wardrobe-studio', '{exe}/plugins/WardrobeStudio.asi'],
    ['wardrobe-row', '{exe}/plugins/0-WardrobeStudioRow.asi'],
    ['wardrobe-archives', '{mods}/WardrobeStudioArchives.dll'],
    ['uikit', '{mods}/UiKit.dll'],
  ]) {
    add(id, path, recorded, recorded && 'v1.0.8')
    if (id === 'uikit') components.at(-1).version = '1.1.2'
    if (page === 'Project-Clear') {
      files.at(-1).project_link = { url: wardrobe, method: 'exe', installer_url: null, version: 'v1.0.9' }
    }
    const { sha256 } = files.at(-1)
    wardrobeFiles.push({ path, sha256 })
    const installer = id === 'wardrobe-studio' ? { method: 'bat', installer: 'install.bat', version: '1.0.8' } : {}
    bundle_files.push({ path, sha256, project: wardrobe, ...installer })
  }
  add('kerosene', '{exe}/plugins/Kerosene.asi')
  add('vanity', '{exe}/plugins/VanIty.asi')
  return { files, components, mods, rules, wardrobe, wardrobeFiles, bundle_files }
}

// Local-only tracking bridge. The page still runs the production React UI.
function installationFixture(page, groups, vise, result) {
  const idle = { phase: 'idle', record: null, events: 0 }
  const empty = { findings: [], history: [], warnings: [] }
  let state = idle
  let report = empty
  let listener
  let linkListener
  const callbacks = []
  const stamp = '2026-11-19T16:20:00Z'
  const asset = (path, options = {}) => ({
    path, sha256: 'example', previous_sha256: null, from: null, size: 1000, selected: true, shared: false,
    change: 'present', linkable: true, ...options,
  })
  const manual = [asset('{exe}/plugins/ExtendedShops.asi', { change: 'added', selected: false })]
  if (page.startsWith('Tracking-')) {
    result.tracking = []
    result.scans = 0
    const wardrobe = {
      id: 'wardrobe', name: 'Wardrobe Studio', project: groups.wardrobe, version: '1.0.8', method: 'bat',
      installer: 'Install.bat', package_id: null, previous_version: '1.0.7', started_at: null,
      installed_at: '2026-11-19T11:18:27', recorded_at: null, source: 'Wardrobe Studio setup record · SHA-256',
      confidence: 'verified', warnings: [], files: [
        ...groups.wardrobeFiles.map(({ path }) => asset(path, { shared: path.endsWith('UiKit.dll'), linkable: !path.endsWith('UiKit.dll') })),
        asset('{game}/pack/wardrobe001/wardrobe.rpf', { linkable: false }),
      ],
    }
    const loader = { ...wardrobe, name: 'VISE', project: vise, id: 'vise', version: '0.9.1', previous_version: null,
      installed_at: stamp, method: 'cmd', installer: 'Install-VISE.cmd', source: '.vise-install-manifest.json · vise-bundle.json · 2 backups',
      files: [asset('{exe}/vise_core.dll'), asset('{exe}/plugins/vise-vfs.asi'), asset('{exe}/xinput1_4.dll', { shared: true, linkable: false })] }
    const previous = { ...wardrobe, id: 'previous', current: 'superseded', previous_version: null, recorded_at: '2026-10-01T12:06:53Z',
      version: '1.0.7', installed_at: null, source: 'Tracked installation', confidence: 'manual' }
    report = { findings: [wardrobe, loader], warnings: [], history: [previous] }
    if (page === 'Tracking-History' || page === 'Tracking-Correction') {
      report.findings = [wardrobe]
      report.history.unshift({ ...loader, id: 'loader', current: 'current', recorded_at: stamp },
        { ...wardrobe, id: 'changed', current: 'changed', recorded_at: stamp })
    }
    if (page === 'Tracking-Recover') state = { phase: 'review', record: wardrobe, events: 0 }
  }
  return {
    register(fn) { return callbacks.push(fn) },
    listen(args) {
      if (args.event === 'installation-progress') listener = callbacks[args.handler - 1]
      if (args.event === 'links') linkListener = callbacks[args.handler - 1]
      return args.handler
    },
    links() { linkListener?.({ event: 'links', id: 2, payload: null }) },
    progress() {
      listener?.({ event: 'installation-progress', id: 1, payload: { install_id: 'example', events: 8 } })
      listener?.({ event: 'installation-progress', id: 1, payload: { install_id: 'elsewhere', events: 99 } })
    },
    invoke(cmd, args) {
      if (args.installId !== 'example') result.errors.push('Wrong game requested for ' + cmd)
      if (cmd === 'installation_report') {
        if (result.tracking) result.scans++
        return structuredClone(report)
      }
      if (cmd === 'tracking_state') return structuredClone(state)
      if (cmd === 'tracking_open_folder') {
        if (state.phase !== 'watching' || state.record.id !== args.id) throw Error('Unexpected folder request')
        result.folders ??= []
        result.folders.push(args.target)
        if (page === 'Tracking-Retry' && result.folders.length === 1)
          throw {kind:'other',detail:'Could not open the folder'}
        return
      }
      result.tracking.push({ cmd, ...args })
      if (cmd === 'tracking_start') {
        if (page === 'Tracking-Preparing') return new Promise(() => {})
        state = { phase: 'watching', events: 0, stage_root: args.draft.package_id ? 'Example/Staged/Wardrobe Studio' : null, inspection: null, locations: null, record: {
          ...args.draft, id: 'tracked', started_at: '2026-11-19T16:18:00Z', recorded_at: null, installed_at: null,
          previous_version: '1.0.7', source: 'Tracked installation', files: [], confidence: 'unconfirmed', warnings: [],
        } }
      } else if (cmd === 'tracking_finish') {
        const staged = state.record.package_id === 'stage-3' && page.startsWith('Tracking-')
        const files = page === 'Tracking-Empty' ? [] : staged ? [
          ...report.findings[0].files.map((file, i) => ({ ...file, change: i < 2 ? 'added' : 'modified' })),
          asset('{exe}/plugins/Other.asi', { change: 'moved', from: '{mods}/Other.asi', selected: false, linkable: false }),
        ] : manual
        state = { phase: 'review', events: 8, record: {
          ...state.record, version: staged ? '1.0.8' : state.record.version, installed_at: stamp, files,
          confidence: staged ? 'verified' : 'detected',
          source: staged ? 'Tracked installation · Wardrobe Studio setup record · SHA-256' : 'Tracked installation',
        } }
      } else if (cmd === 'tracking_review') {
        const record = [...report.findings, ...report.history].find(e => e.id === args.id)
        state = { phase: 'review', record, events: 0 }
      } else if (cmd === 'tracking_cancel') state = idle
      else if (cmd === 'tracking_save') {
        if (page === 'Tracking-Error') throw { kind: 'other', detail: 'A reviewed file changed. Discard this review and rescan.' }
        const saved = { ...state.record, ...args.draft, id: 'saved', recorded_at: stamp, current: 'current',
          files: state.record.files.filter(file => args.paths.includes(file.path)) }
        report.history.unshift(saved)
        report.findings = report.findings.filter(e => e.id !== state.record.id)
        state = idle
        return structuredClone({ record: saved, retention: { removed_versions: [], reclaimed_bytes: 0, warnings: [] } })
      } else result.errors.push('Unexpected tracking command ' + cmd)
      return structuredClone(state)
    },
  }
}

async function exerciseTracking({ page, result, bridge, groups, find, all, enterText, projectCard }) {
  const delay = (ms = 100) => new Promise(resolve => setTimeout(resolve, ms))
  const check = (ok, note) => { if (!ok) throw new Error(page + ' · ' + note) }
  const click = async selector => {
    const button = find(selector)
    check(button?.getClientRects().length && !button.disabled, 'Missing or unavailable ' + selector)
    button.click()
    await delay()
  }
  const select = async (selector, value) => {
    const input = find(selector)
    input.value = value
    input.dispatchEvent(new Event('change', { bubbles: true }))
    await delay(45)
  }
  const history = '.manage-page .install-actions .install-history'
  const steps = result.tracking
  const isStage = ['Tracking-Discover', 'Tracking-Preparing', 'Tracking-Retry', 'Tracking-Ready', 'Tracking-Review', 'Tracking-Link', 'Tracking-Error'].includes(page)
  const isExisting = ['Tracking-Detected', 'Tracking-Import'].includes(page)
  if (page === 'Tracking-Frameworks') {
    const details = all('.fw-page .install-details').find(el => el.textContent.includes('Install-VISE.cmd'))
    check(details, 'Framework not associated with loader installation')
    details.querySelector('summary').click()
    check(!steps.length, 'Viewing a framework modified history')
    return
  }
  if (isExisting || ['Tracking-History', 'Tracking-Correction'].includes(page)) {
    check(steps.length === 0 && result.scans > 0, 'Unexpected automatic action')
    if (page === 'Tracking-Import') {
      const selector = projectCard(groups.wardrobe) + ' .install-details'
      const before = result.scans
      await click('.manage-page .page-head .row > button:last-child')
      check(result.scans > before && steps.length === 0, 'Rescan did not reread evidence safely')
      await click(selector + ' summary')
      await click(selector + ' .install-import')
      check(steps[0]?.id === 'wardrobe', 'Wrong project review')
    } else {
      await click(history)
      check(all('.install-entry').length === (isExisting ? 1 : 3) && !!find('[data-current=superseded]'), 'History timeline incomplete')
      check(!find('.install-entry:has([data-current=superseded]) .install-import'), 'Editing obsolete record allowed')
      if (isExisting) await click('.install-findings')
      await click('.install-entry summary')
      check(steps.length === 0, 'Viewing records modified history')
      if (page === 'Tracking-History') return
      if (isExisting) {
        check(find('.install-entry[open]')?.textContent.includes('UiKit.dll'), 'Missing shared component')
        check(find('.install-entry[open]')?.textContent.includes('Time zone unknown'), 'Lost installer clock context')
        return
      }
      await click('.install-entry[open] .install-import')
      check(find('#install-project')?.readOnly && steps[0].id === 'loader', 'Incorrect correction target')
      enterText('#install-version', '0.9.2')
      await delay()
      check(find('.install-review .install-confidence')?.dataset.confidence === 'manual', 'Edited version still shown as verified')
    }
  } else if (page === 'Tracking-Recover') {
    await click('.install-resume')
    check(steps.length === 0, 'Reopened review changed records')
  } else {
    if (isStage) {
      const card = all('.discover-page .card').find(el => el.textContent.toLowerCase().includes('wardrobe-studio'))
      check(card, 'Missing Discover card')
      const install = card.querySelector('button[data-step=install]')
      check(install && !install.disabled, 'Staged card lacks a guide action')
      install.click()
      await delay()
      const drawer = find('.project-drawer[open]')
      check(drawer?.querySelector('.track-start'), 'Missing tracking option in the guide')
      check(drawer?.textContent.includes('Time zone unknown'), 'Missing installer date in details')
      if (page === 'Tracking-Discover') {
        check(steps.length === 0, 'Discover started tracking on its own')
        return
      }
      await click('.project-drawer[open] .track-start')
      check(find('.install-begin').disabled && !find('#install-installer').value, 'Ambiguous installer chosen automatically')
      await select('#install-installer', 'Install.bat')
      check(find('#install-method')?.value === 'bat' && find('#install-installer')?.value === 'Install.bat', 'Missing preferred installer')
      check(find('#install-version')?.value === 'v1.0.8', 'Wrong staged version')
    } else {
      await click('.track-manual')
      if (page === 'Tracking-Manual') {
        enterText('#install-name', 'ExtendedShops')
        enterText('#install-project', 'https://example.com/download')
        await delay()
        check(find('.install-begin').disabled, 'Invalid repository accepted')
        enterText('#install-project', 'https://github.com/iMex6K/ExtendedShops/releases/latest')
      } else await select('#install-sources', 'https://github.com/iMex6K/ExtendedShops')
      await select('#install-method', 'cmd')
      enterText('#install-installer', 'Setup.cmd')
      enterText('#install-version', '1.2.1')
      await delay()
    }
    check(!steps.length, 'Began tracking without permission')
    await click('.install-begin')
    if (page === 'Tracking-Preparing') {
      check(find('.install-preparing') && !result.folders, 'Snapshot did not block folder opening')
      return
    }
    check(find('.install-ready'), 'Missing ready notice')
    check(isStage ? result.folders?.length === 1 && result.folders[0].kind === 'stage' : !result.folders,
      'Installer must open only its stage, and manual tracking must open nothing')
    if (page === 'Tracking-Ready') return
    if (page === 'Tracking-Retry') {
      check(find('.install-ready-folder [role=alert]') && find('.install-ready-path code'), 'Missing error or path')
      await click('.install-ready-folder > button')
      check(result.folders.length === 2 && !find('.install-ready-folder [role=alert]'), 'Failed to retry')
      check(steps.length === 1 && find('.install-watch'), 'Retry restarted tracking')
      return
    }
    await click('dialog:has(.install-ready) .btn-primary')
    if (find('.drawer-close')) await click('.drawer-close')
    check(steps.length === 1 && steps[0]?.cmd === 'tracking_start', 'Failed to start')
    const draft = steps[0].draft
    check(isStage ? draft.package_id === 'stage-3' : draft.project === 'https://github.com/iMex6K/ExtendedShops'
      && draft.name && draft.installer === 'Setup.cmd' && draft.method === 'cmd', 'Wrong start data')
    bridge.progress()
    await delay()
    check(find('.install-watch small')?.textContent.includes('8'), 'Progress not scoped to game')
    if (page === 'Tracking-Watch') return
    if (page === 'Tracking-Discard-NL') {
      await click('.install-watch .install-discard')
      check(steps.length === 1, 'Cancelled without confirmation')
      await click('.install-discard-confirm')
      check(steps.length === 2 && steps[1].cmd === 'tracking_cancel' && !find('.install-watch'), 'Failed to discard')
      return
    }
    if (isStage) {
      await click('.install-watch .btn-link')
      check(result.opened?.id === 'stage-3' && result.opened.folder === 'staging', 'Wrong staging folder')
    }
    await click('.install-finish')
    check(steps.length === 2 && steps[1].cmd === 'tracking_finish', 'Review saved automatically')
    if (page === 'Tracking-Empty') {
      check(find('.install-save')?.disabled && find('.install-link')?.disabled, 'Empty review was saveable')
      return
    }
    if (isStage) {
      check(find('.install-expected')?.textContent.includes('v1.0.8'), 'Lost expected version')
      check(!find('[data-change=moved] input')?.checked, 'Move preselected')
      if (page === 'Tracking-Review') return
      await click('.install-file[data-shared=true] input')
    } else {
      check(find('.install-link').disabled, 'No files selected yet')
      await click('.install-file input')
      await click('.install-later')
      check(!find('dialog[open]') && find('.track-manual').disabled, 'Lost pending session')
      await click('.install-resume')
      check(find('.install-file input').checked, 'Selection lost when review was minimized')
    }
  }
  check(find('dialog[open] .install-review'), 'Review did not open')
  const link = page === 'Tracking-Link'
  const scans = result.scans
  await click(link ? '.install-link' : '.install-save')
  const last = steps.at(-1)
  check(last.cmd === 'tracking_save' && last.link === link, 'Expected explicit save choice')
  if (link) check(last.paths.length === 4 && !last.paths.some(path => /UiKit|Other/.test(path)), 'Wrong paths associated')
  if (page === 'Tracking-Correction') check(last.id === 'loader' && last.draft.version === '0.9.2', 'Correction lost')
  if (page === 'Tracking-Error') {
    check(find('dialog[open] .install-review [role=alert]') && !find('.install-save').disabled, 'Lost review on save error')
    await click('dialog[open] .install-discard')
    await click('.install-discard-confirm')
    check(steps.at(-1).cmd === 'tracking_cancel' && !find('dialog[open]'), 'Could not discard failed save')
  } else check(!!find('.install-notice') && result.scans > scans && !find('dialog[open]'), 'Saved installation was not refreshed')
}

// A square test illustration with detail near the edges, so Fill and Fit
// produce different frames. Both the image and the clipboard are synthetic.
function appearanceFixture(page, mod) {
  const original = mod.entry.name
  const project = mod.entry.homepage
  const alias = 'Real Car Logos'
  mod.entry.downloads = 84200
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = 1075
  const ctx = canvas.getContext('2d')
  const rect = (color, ...bounds) => { ctx.fillStyle = color; ctx.fillRect(...bounds) }
  const path = (color, d) => { ctx.fillStyle = color; ctx.fill(new Path2D(d)) }
  const circle = (color, x, y, r) => { ctx.beginPath(); ctx.arc(x, y, r, 0, Math.PI * 2); ctx.fillStyle = color; ctx.fill() }
  ctx.translate(0, 288)
  const sky = ctx.createLinearGradient(0, -100, 0, 354)
  const palette = ['#14174f', '#6331a1', '#f74882', '#ffb35c', '#431752']
  palette.forEach((color, i) => sky.addColorStop(i / 4, color))
  rect(sky, 0, -288, 1075, 1075)
  circle('#fff495', 724, 192, 168)
  for (let i = 0; i < 10; i++) rect(sky, 550, 127 + i * 16, 344, i + 1)
  for (let x = 0; x < 1075; x += 32) {
    const y = Math.round(229 - (1 + Math.sin(x)) * 23 - 135 * (Math.abs(x - 710) / 710) ** 2)
    rect('#471956', x, y, 36, 300 - y)
    rect('#ff5482', x, y, 2, 300 - y)
    for (let h = y + 9; h < 270; h += 11) rect('#ff8468', x + 6, h, 11, 3)
  }
  rect('#151134', 0, 279, 1075, 520)
  for (let i = 0; i < 12; i++) rect('#80316d', 0, 285 + i * i * 4, 1075, 2 + i * 0.5)
  for (let x = -4000; x < 5000; x += 280) path('#5f2965', 'M730 278L' + x + ' 790h12Z')
  path('#050d26', 'M100 403L170 352H935L994 398L702 433H244Z')
  path('#58f5e4', 'M128 360L138 304L233 286L395 212Q416 203 524 205L615 212L759 277L894 299L938 324L944 377L906 394H158Z')
  path('#102045', 'M238 286L402 218L481 214L462 281ZM491 214L606 221L739 277L478 281Z')
  path('#315379', 'M508 219L595 224L656 257Z')
  path('#16879e', 'M130 340L818 301L937 332L907 372L142 382Z')
  path('#262255', 'M131 351L330 346L393 364L766 324L944 348V390H158Z')
  path('#ff407f', 'M129 335L232 326L197 348L128 350Z')
  path('#fff5bd', 'M824 321L938 323L935 343H849Z')
  rect('#ff4993', 380, 385, 319, 6)
  for (const x of [275, 780]) {
    for (const [r, color] of [[78, '#0c102b'], [53, '#dc609e'], [48, '#332452'], [32, '#956ba4'], [28, '#151134'], [11, '#ffc583']]) {
      circle(color, x, 373, r)
    }
  }
  const png = new File([Uint8Array.from(atob(canvas.toDataURL().split(',')[1]), c => c.charCodeAt(0))], 'sample.png', { type: 'image/png' })
  let reads = 0
  Object.defineProperty(navigator, 'clipboard', { value: {
    async read() {
      reads++
      if (page === 'Appearance-Fit') throw new DOMException('Clipboard unavailable', 'NotAllowedError')
      return [new ClipboardItem({ 'image/png': png })]
    },
  } })
  const restored = page === 'Appearance-Reset' || page === 'Discover-Filters' || page.startsWith('Library-')
  let name = restored ? alias : null
  let image = null
  if (restored) {
    const crop = document.createElement('canvas')
    crop.width = 1075
    crop.height = 500
    crop.getContext('2d').drawImage(canvas, 0, -288)
    image = crop.toDataURL('image/jpeg')
  }
  const summary = () => ({ name, image_revision: image ? 'example-art' : null })
  const check = (ok, note) => { if (!ok) throw new Error(page + ' · ' + note) }
  const writes = []
  return {
    list: () => name || image ? { [mod.key]: summary() } : {},
    invoke(cmd, { key, patch }) {
      check(key === 'mod5/mod5', 'Changed project key')
      if (cmd === 'mod_image') return image
      writes.push(Object.keys(patch).join(','))
      if ('name' in patch) name = patch.name || null
      if ('image' in patch) image = patch.image || null
      return summary()
    },
    async run({ find, all, enterText }) {
      const wait = () => new Promise(resolve => setTimeout(resolve, 100))
      // Edge runs timers in virtual time, while its image decoder runs on a
      // real worker thread. Yield to that thread via our own loopback server.
      const decoded = async ready => {
        for (let i = 0; i < 20 && !ready(); i++) await fetch('/decode-tick', { cache: 'no-store' })
      }
      const click = async (element, label) => {
        check(element?.getClientRects().length && !element.disabled, 'Missing control ' + label)
        element.click()
        await wait()
      }
      const action = label => click(all('dialog[open] button,.appearance-tools button').find(b => b.textContent.trim() === label || b.getAttribute('aria-label') === label || (label === 'Rename' && b.matches('.appearance-tools .rename-button'))), label)
      const card = title => all('.discover-page .card').find(c => c.querySelector('.link-title')?.textContent === title)
      const search = async text => { enterText('input.search', text); await wait() }
      const cover = () => card(alias)?.querySelector('img.card-img')
      const checkCover = async () => {
        await decoded(() => cover()?.naturalWidth)
        const [width, height] = restored ? [1075, 500] : [1280, 720]
        check(cover()?.src === image && cover().naturalWidth === width && cover().naturalHeight === height, 'Wrong card art or size')
        check(getComputedStyle(cover()).objectFit === 'contain', 'Custom card art is clipped')
        check(card(alias).querySelector('[data-status=staged]'), 'Staged package no longer matched')
        check(all('.discover-page .card img.card-img').length === 1, 'Applied image to unrelated mods')
      }
      check(reads === 0, 'Read clipboard on load')
      if (restored) {
        await checkCover()
        await click(card(alias).querySelector('.card-open'), alias)
        await action('Rename')
        await action('Reset name')
        check(find('.mod-head h1')?.textContent === original && find('.mod-banner img')?.src === image, 'Reset name removed image')
        await action('Reset image')
        await click(find('.drawer-close'), 'Close project')
        check(card(original) && !find('.card img.card-img') && writes.join() === 'name,image' && !reads, 'Reset did not restore fallback')
        return
      }
      await click(card(original)?.querySelector('.rename-button'), 'Rename')
      enterText('dialog[open] .appearance-name input', alias)
      await wait()
      await action('Save name')
      check(name === alias && card(alias), 'Missing alias')
      for (const query of [alias.toLowerCase(), original]) {
        await search(query)
        check(card(alias) && all('.discover-page .card').length === 1, 'Search failed for ' + query)
      }
      await search('')
      await click(card(alias).querySelector('.card-open'), alias)
      check(find('.mod-head h1')?.textContent === alias && !reads, 'Unexpected details or clipboard access')
      await action('Paste image')
      if (page === 'Appearance-Fit') {
        check(!find('.appearance-crop canvas') && !image, 'Saved art despite permission failure')
        const clipboardData = new DataTransfer()
        clipboardData.items.add(png)
        document.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true }))
      }
      await decoded(() => find('.appearance-crop canvas'))
      check(find('.appearance-crop canvas') && reads === 1 && !image, 'Unexpected clipboard preview after ' + reads + ' reads · ' + find('.appearance-crop')?.innerText)
      if (page === 'Appearance-Crop') return
      if (page === 'Appearance-Fit') {
        // Only Fit includes the dark sky at the very top of the square.
        const skyRed = () => {
          const preview = find('.appearance-crop canvas')
          return preview.getContext('2d').getImageData(preview.width / 2, 0, 1, 1).data[0]
        }
        const cropTop = Math.round((canvas.height - canvas.width * 9 / 16) / 2)
        const sourceRed = y => ctx.getImageData(canvas.width / 2, y, 1, 1).data[0]
        check(Math.abs(skyRed() - sourceRed(cropTop)) < 4, 'Fill should center the 16:9 crop')
        await action('Fit')
        check(Math.abs(skyRed() - sourceRed(0)) < 4, 'Fit did not include the full image')
        await action('Save image')
        check(image && name === alias, 'Missing fitted artwork')
        await action('Reset image')
        check(!image && name === alias && find('.mod-head h1')?.textContent === alias, 'Reset image removed name')
        return
      }
      if (page === 'Appearance-Cancel') {
        await action('Cancel')
        await action('Rename')
        enterText('dialog[open] .appearance-name input', 'Discard this')
        await action('Cancel')
        check(!image && writes.join() === 'name' && find('.mod-head h1')?.textContent === alias, 'Cancel wrote changes')
        return
      }
      await action('Save image')
      check(image?.startsWith('data:image/jpeg;base64,') && writes.join() === 'name,image', 'Wrong patch or encoding')
      check(find('.mod-banner img')?.src === image, 'Banner did not change')
      await click(find('.drawer-close'), 'Close project')
      await checkCover()
      if (page === 'Appearance-Discover') return
      await click(all('.nav-item').find(b => b.textContent.trim().startsWith('Installations')), 'Installations')
      for (const query of [original, alias]) {
        await search(query)
        check(all('.managed-card').length === 1 && find('.managed-card h3')?.textContent === alias, 'Manage search failed for ' + query)
        check(find('.managed-cover img')?.src === image, 'Missing Manage image')
        check(find('.managed-url')?.title === project && mod.entry.name === original && mod.entry.homepage === project, 'Changed project link or catalog')
      }
    },
  }
}

// Check membership and counts across all releases. Installed projects can
// still need an update, even when that update is already staged.
async function exerciseFilters({ page, find, all, enterText, examples }) {
  const check = (ok, message) => { if (!ok) throw new Error(page + ' · ' + message) }
  const wait = () => new Promise(resolve => setTimeout(resolve, 110))
  const button = id => find('.discover-page button[data-filter="' + id + '"]')
  const count = id => button(id)?.querySelector('.filter-count')?.textContent.trim()
  const cards = () => all('.discover-page .card')
  const names = examples.map(m => m.entry.name)
  if (page === 'Discover-Filters') names[5] = 'Real Car Logos'
  const index = el => names.indexOf(el.querySelector('.link-title')?.textContent)
  const card = id => cards().find(el => index(el) === id)
  const status = id => card(id)?.querySelector('.release-status')?.dataset.status
  const expected = {
    all: [0, 1, 2, 3, 4, 5], downloaded: [5], staged: [3],
    portable: [], installed: [0, 1, 2], current: [1], updates: [0, 2], source: [4], review: [],
  }
  if (page === 'Discover-Older-NL') {
    expected.current = []
    expected.review=[1]
  }
  if (page === 'Discover-NoGame') {
    Object.assign(expected, { source: [0, 1, 4], staged: [2, 3], installed: [], current: [], updates: [] })
  }
  if (page === 'Discover-Inventory') {
    check(count('source') === '0', 'Failed package scan counted as absence')
    check(status(4) === 'unavailable' && status(5) === 'unavailable', 'Missing inventory status')
    check(status(0) === 'update' && status(1) === 'current', 'Lost known installed states')
    const retry = find('.inventory-warning button')
    check(retry && !retry.disabled, 'No inventory retry')
    retry.click()
    await wait()
    check(!find('.inventory-warning') && status(3) === 'staged', 'Retry failed to recover stage')
    check(count('staged') === '3' && count('downloaded') === '0' && count('source') === '0', 'Retry did not recount inventory')
    return
  }
  check(all('.discover-page [data-filter]').length === Object.keys(expected).length, 'Unexpected filter set')
  const choose = async id => {
    const el = button(id)
    check(el?.getClientRects().length && !el.disabled, 'Missing filter ' + id)
    el.click()
    await wait()
    check(button(id)?.getAttribute('aria-pressed') === 'true', 'Filter not active ' + id)
    if (id !== 'all') {
      const title = find('.discover-page .catalog-title h2')?.textContent
      check(title && button(id).textContent.trim().startsWith(title), 'Heading does not match ' + id)
    }
  }
  for (const [id, rows] of Object.entries(expected)) {
    check(count(id) === String(rows.length), 'Count for ' + id + ' was ' + count(id))
    if (!rows.length) continue
    await choose(id)
    const shown = cards().map(index).sort()
    check(shown.join() === rows.join(), id + ' showed cards ' + shown)
  }
  await choose('all')
  if (page === 'Discover-NoGame') {
    check(!find('.inventory-warning') && status(0) === 'source', 'Game scan required to browse sources')
    check(status(2) === 'staged' && status(5) === 'downloaded', 'Saved files lost without a game')
    await choose('installed')
    check(!cards().length && find('.discover-page .empty button'), 'Empty filter cannot be cleared')
    return
  }
  if (page === 'Discover-Older-NL') {
    check(status(1) === 'installed', 'Unknown version was classified as current')
    check(status(3) === 'staged' && card(3).querySelector('.version-pair dd')?.textContent === '1.0.7',
      'A newer archive hid the staged release')
    const stage = card(3).querySelector('[data-step=stage]')
    check(stage && !stage.disabled && stage.title.endsWith('v1.0.8'), 'The staged version replaced the latest action')
    const versions = card(5).querySelector('.release-info')?.textContent
    check(versions?.includes('1.5.2') && versions.includes('1.6'), 'Missing earlier download or latest tag')
    check(card(5).querySelector('.download-actions button')?.title.endsWith('v1.6'), 'Earlier copy replaced latest action')
    return
  }
  for (const [i, state] of ['update', 'current', 'updateStaged', 'staged', 'source', 'downloaded'].entries()) {
    check(status(i) === state, 'Wrong status for ' + names[i] + ', got ' + status(i))
  }
  check(card(5).querySelector('img.card-img'), 'Missing custom cover')
  await choose('source')
  enterText('input.search', 'Real Car Logos')
  await wait()
  check(!cards().length && count('source') === '0' && count('downloaded') === '1' && count('all') === '1',
    'Counts did not respect alias search and filter intersection')
  const clear = find('.discover-page .empty button')
  check(clear, 'Missing clear filters action')
  clear.click()
  await wait()
  check(cards().length === 6 && !find('input.search').value && button('all').getAttribute('aria-pressed') === 'true',
    'Clear filters failed to restore all cards')
}

function scenario(page, version, groups, installationFixture, exerciseTracking, appearanceFixture, exerciseFilters, extraFixture) {
  const result = { errors: [], modes: [], checks: [], view: [] }
  window.addEventListener('error', e => result.errors.push(e.message))
  window.addEventListener('unhandledrejection', e => result.errors.push(String(e.reason)))
  const guide = page.startsWith('Guide')
  const large = page.startsWith('Large-')
  const largeRetry = ['Large-Retry', 'Large-Cancel', 'Large-Error'].includes(page)
  const largeFramework = page === 'Large-Frameworks'
  const tracking = page.startsWith('Tracking-')
  const stagedTracking = ['Tracking-Discover', 'Tracking-Preparing', 'Tracking-Retry', 'Tracking-Ready', 'Tracking-Review', 'Tracking-Link', 'Tracking-Error'].includes(page)
  const cards = page.startsWith('Discover') || guide || stagedTracking || large || !!appearanceFixture || !!extraFixture
  const language = page.endsWith('-NL') ? 'nl' : 'en'
  const base = Math.floor(Date.now() / 1000)
  const linking = page.startsWith('Link-')
  const project = page.startsWith('Project')
  const action = (!!groups && !stagedTracking) || linking || largeRetry || largeFramework ||
    ['Manage', 'Frameworks', 'Requirements', 'Search'].includes(page)
  const short = page === 'Recovered' || action
  const until = base + (short ? 2 : 512)
  let blocked = !action && !cards
  const git = 'https://github.com/iMex6K/ExtendedShops'
  const hub = 'https://git.gtahub.st/seven/homestead'
  const vise = 'https://github.com/letilav0/VISE'
  const bridge = installationFixture(page, groups, vise, result)
  const limited = { kind: 'rate_limited', host: 'api.github.com', resource: 'core', status: 403,
    retry_at: until, detail: 'private?secret=never-render' }
  const mod = (name, homepage, id, author, tag) => ({
    key: id + '/' + id, source_id: id, source_name: name, trust: 'unverified',
    entry: { name, id, author, homepage, kind: 'mod', category: [], requires: [], conflicts: [], images: [],
      claims: { files: [], hotkeys: [] }, summary: { en: name === 'Homestead' ? 'A mod for VODKA' : 'Additional shops for Vice City.' },
      versions: [{ version: tag, released: '2026-10-01', asset: { url: homepage + '/releases/download/' + tag + '/' + name + '.zip', size: 10240 },
        available: true, builds: {}, install: [] }] },
  })
  const loot = 'https://github.com/Matotoru/LootGoblinTracker'
  const examples = [
    [hub, 'Homestead', 'v0.2.0-rc.25', 75900, 'Buy and furnish homes in Vice City.', 'Koop en richt huizen in Vice City in.'],
    [git, 'ExtendedShops', 'v1.2.1', 11400, 'More hairstyles, tattoos and accessories for your character.', 'Meer kapsels, tatoeages en accessoires voor je personage.'],
    [loot, 'LootGoblinTracker', 'v1.6.2', 3500, 'Track collectibles and follow your progress toward 100%.', 'Houd je verzamelobjecten en voortgang bij.'],
    ['https://github.com/SirReborn/wardrobe-studio', 'wardrobe-studio', 'v1.0.8', 2300, 'Mix and match clothing to create new outfits.', 'Stel nieuwe outfits samen.'],
    ['https://github.com/Sumo1433/SumoNoir-Achievements', 'SumoNoir-Achievements', 'v3.2.0', 2200, 'Unlock achievements and review your progress.', 'Ontgrendel prestaties en bekijk je voortgang.'],
    ['https://github.com/robin00795/gta6-real-car-logos', 'gta6-real-car-logos', 'v1.6', 1600, 'Change manufacturer badges on in-game vehicles.', 'Wijzig de merklogo’s van voertuigen.'],
  ].map(([url, name, tag, downloads, en, nl], index) => {
    const item = mod(name, url, 'mod' + index, url.split('/')[3], tag)
    Object.assign(item.entry, { downloads, summary: { en, nl }, requires: [{ id: 'vise' }] })
    return item
  })
  const appearance = appearanceFixture?.(page, examples[5])
  const editingAppearance = page.startsWith('Appearance-')
  const stage = { id: 'saved', key: examples[2].key, project: loot, name: 'LootGoblinTracker',
    status: 'staged', version: 'v1.6.2', url: examples[2].entry.versions[0].asset.url, downloads: true,
    size: 10240, digest: 'a'.repeat(64), downloaded_at: '2026-10-03T12:00:00Z' }
  const scanned = (index, installers, payloads, preferred = null) => ({
    ...stage, id: 'stage-' + index, key: examples[index].key, name: examples[index].entry.name,
    project: examples[index].entry.homepage, ...examples[index].entry.versions[0], url: examples[index].entry.versions[0].asset.url,
    files: [...installers, ...payloads], filename: examples[index].entry.name + '.zip',
    inspection: { installers, payloads, preferred, incomplete: false },
  })
  const stages = [
    scanned(1, [], ['ExtendedShops/plugins/ExtendedShops.asi', 'ExtendedShops/scripts/shop.luau']),
    { ...scanned(2, ['Start-Tracker.bat', 'LootGoblinTracker.exe', 'scripts/deploy.ps1'], ['plugin/build/auto_tracker.asi']), id: 'saved' },
    scanned(3, ['Install.bat', 'setup/setup.py'], ['mods/WardrobeStudio.asi', 'mods/UiKit.dll',
      'mods/WardrobeStudioArchives.dll', 'setup/recipe/pause/0-WardrobeStudioRow.asi'], 'Install.bat'),
    scanned(4, [], ['mods/Achievements.dll']),
    scanned(5, ['setup/Install.cmd'], [], 'setup/Install.cmd'),
  ]
  if (exerciseFilters && page !== 'Discover-Inventory') {
    const archive = pkg => ({ ...pkg, status: 'downloaded', inspection: null, files: [] })
    const previous = (pkg, version) => ({ ...pkg, id: pkg.id + '-previous', version, url: pkg.url.replace(pkg.version, version) })
    const [shops, loot, wardrobe, achievements, logos] = stages
    // A missing archive must not keep a linked project out of Source only.
    stages.length = 0
    stages.push(loot, { ...archive(achievements), downloads: false })
    if (page === 'Discover-Older-NL') {
      stages.push(archive(shops), previous(wardrobe, 'v1.0.7'), archive(wardrobe), previous(archive(logos), 'v1.5.2'))
    } else stages.push(wardrobe, archive(logos))
  }
  // An oversized download remains on disk even when the user declines staging.
  // The review belongs only to this attempt, never to the persisted package.
  const logoDir = 'Vrais-Logos-Voitures-1.6'
  const largeFile = largeFramework ? 'VISE/data.bin' : logoDir + '/logos.pak'
  const review = { largest_path: largeFile, largest_bytes: 289837127, total_bytes: 291000804, large_count: 1 }
  if (page === 'Large-Keep-NL') Object.assign(review, { total_bytes: 291000804 * 2, large_count: 2 })
  const saved = {
    ...stage, id: 'a'.repeat(64), digest: 'b'.repeat(64), project: largeFramework ? vise : examples[5].entry.homepage,
    name: largeFramework ? 'VISE' : examples[5].entry.name, key: largeFramework ? 'vise' : examples[5].key,
    version: largeFramework ? 'v0.9.1' : 'v1.6', filename: largeFramework ? 'VISE.zip' : logoDir + '.zip',
    status: largeFramework ? 'staged' : 'downloaded', stage_error: null, method: 'unknown', files: [],
  }
  if (large) {
    result.transfers = []
    stages.pop()
    const asset = examples[5].entry.versions[0].asset
    asset.url = saved.url = saved.project + '/releases/download/' + saved.version + '/' + saved.filename
    asset.size = saved.size = 290386499
    if (largeRetry) stages.push(saved)
  }
  function stageRequest(cmd, args) {
    if (!large) throw new Error('Unexpected staging command ' + cmd)
    result.transfers.push(cmd)
    if (cmd === 'download_mod' || cmd === 'local_release') {
      if (args.key !== saved.key || args.version !== saved.version || args.asset.url !== saved.url || args.asset.size !== saved.size) throw new Error('Wrong release')
      if (page === 'Large-Local' && cmd === 'download_mod') throw { kind: 'network', detail: 'Offline' }
      stages.push(saved)
    } else if (args.id !== saved.id) throw new Error('Wrong package')
    if (cmd !== 'confirm_large_stage' && cmd !== 'dismiss_large_stage') return structuredClone({ ...saved, stage_review: review })
    if (args.digest !== saved.digest) throw new Error('Wrong digest')
    if (cmd === 'dismiss_large_stage') return
    if (page === 'Large-Error') throw { kind: 'other', detail: 'The ZIP changed before confirmation.' }
    const preferred = logoDir + '/Installer.bat'
    Object.assign(saved, { status: 'staged', method: 'mixed', inspection: {
      installers: [preferred, logoDir + '/logos-installeur.exe'], preferred,
      payloads: [logoDir + '/carswap.dll'], incomplete: false,
    } })
    return structuredClone(saved)
  }
  const sources = [
    { id: 'official', name: 'GTA VIsta', kind: 'official', enabled: true, removable: false, detail: 'github.com/DeadshotOMEGA/GTA-VIsta-registry' },
    { id: 'extended', name: 'iMex6K/ExtendedShops', kind: 'github', enabled: true, removable: true, detail: git, project: git },
    { id: 'homestead', name: 'seven/homestead', kind: 'gitea', enabled: true, removable: true, detail: hub, project: hub },
  ]
  if (linking) {
    // The local source list remains usable even if a project has no cached release.
    sources.push({ id: 'loot', name: 'Matotoru/LootGoblinTracker', kind: 'github', enabled: true, removable: true, project: loot, detail: loot },
      { id: 'catalog', name: 'Community', kind: 'registry', enabled: true, removable: true, project: null, detail: 'https://example.org/index.json' })
    result.saves = []
  }
  if (project) {
    sources.push({ id: 'mod3', name: 'SirReborn/wardrobe-studio', kind: 'github', enabled: true,
      removable: true, project: groups.wardrobe, detail: groups.wardrobe })
    result.saves = []
  }
  const component = { id: 'vise', name: 'VISE', version: '0.9.1', project: vise, path: '{exe}/vise_core.dll',
    status: 'detected', provides: [], dependencies: [], parent: null, evidence: [] }
  let file = { name: 'ExtendedShops.asi', path: '{mods}/ExtendedShops.asi', enabled: true, sha256: 'example',
    installed_version: '1.2.1', evidence: 'recorded', link: { url: git, method: 'manual', version: '1.2.1' }, candidates: [] }
  const files = [file, ...[[hub, '0.2.0-rc.21'], [loot, 'v1.6.1']].map(([url, tag]) => ({
    ...file, name: url.split('/').pop() + '.dll', path: '{mods}/' + url.split('/').pop() + '.dll',
    link: { ...file.link, url, version: tag }, installed_version: tag,
  }))]
  if (page === 'Discover-Older-NL') file.link.version = file.installed_version = null
  let failInventory = page === 'Discover-Inventory'
  if (linking && page !== 'Link-Edit-NL') file = { ...files[1], link: null }
  if (page === 'Link-Keyboard') {
    file = { ...files[2], link: null, installed_version: null, evidence: null }
    sources.find(s => s.id === 'loot').enabled = false
  }
  const managedFiles = () => groups?.files ?? (cards ? files : [file])
  const now = () => Math.floor(Date.now() / 1000)
  const boot = { version, language, theme: language === 'nl' ? 'light' : 'dark', sidebar_collapsed: false,
    library_sort: 'name_asc', auto_stage_downloads: true, first_run_done: true, safety_notice_seen: true,
    active: page === 'Discover-NoGame' ? null : 'example',
    installs: page === 'Discover-NoGame' ? [] : [{ id: 'example', build_id: 'vodka', label: 'VODKA', exe: 'Example/VODKA/vodka.exe', origin: 'manual' }] }
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} }
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
    transformCallback: bridge.register, unregisterCallback() {},
    async invoke(cmd, args) {
      const override = fixture?.invoke?.(cmd, args)
      if (override) return override.value
      if (cmd === 'installation_report' || cmd.startsWith('tracking_')) return bridge.invoke(cmd, args)
      switch (cmd) {
        case 'plugin:event|listen': return bridge.listen(args)
        case 'bootstrap': return structuredClone(boot)
        case 'set_prefs':
          if (!extraFixture) throw new Error('Unexpected preference change')
          Object.assign(boot, args.prefs)
          return structuredClone(boot)
        case 'installed': return { build_id: 'vodka', build_name: 'VODKA', mods_dir: 'mods', can_play: page.startsWith('Portable-Play'), package_versions: {},
          state: { mods: {}, pinned: [] }, foreign: managedFiles(), repair: { problems: [], roots_missing: false } }
        case 'storage': return { library_bytes: 0, downloads: 'D:/VIsta/Downloads', staging: 'D:/VIsta/Staging' }
        case 'sources': return sources
        case 'mod_appearances': return appearance?.list() ?? {}
        case 'mod_image': case 'save_mod_appearance': return appearance.invoke(cmd, args)
        case 'manage_scan': return structuredClone(managedFiles())
        case 'save_project_match':
          if (!project) throw new Error('Unexpected save_project_match')
          result.saves.push(args)
          if (page === 'Project-Error') throw { kind: 'other', detail: 'This file changed. Rescan before saving.' }
          groups.files = groups.files.map(row => args.files.some(f => f.path === row.path && f.sha256 === row.sha256)
            ? { ...row, project_link: args.link } : row)
          return
        case 'save_match':
          if (!linking) throw new Error('Unexpected save_match')
          result.saves.push(args)
          file = { ...file, link: args.link }
          return
        case 'packages':
          if (failInventory) {
            failInventory = false
            throw { kind: 'other', detail: 'Sample inventory unavailable.' }
          }
          return cards ? structuredClone(stages) : []
        case 'download_mod': case 'stage_download': case 'local_release': case 'stage_framework_package':
        case 'confirm_large_stage': case 'dismiss_large_stage': return stageRequest(cmd, args)
        case 'open_package': result.opened = args; return
        case 'framework_scan': return { install_id: 'example', runner: 'VODKA', components: [component, ...(groups?.components ?? [])],
          bundle_files: groups?.bundle_files, mods: groups?.mods ?? [], issues: [], scanned_at: new Date().toISOString(), rules_origin: 'bundled' }
        case 'framework_rules': return groups?.rules ?? { revision: 1, mods: [], frameworks: [] }
        case 'framework_releases': {
          if (!args.online) return []
          result.checks.push(args.only ?? 'all')
          const failed = result.checks.length === 1
          return [{ id: 'vise', project: vise, version: 'v0.9.1', downloadable: false, checked_at: new Date().toISOString(),
            network: failed ? limited : null, error: failed ? 'paused' : null }]
        }
        case 'package_guidance': return [null, { parts: [] }]
        case 'release_notes_page':
          if(args.page!==1)throw Error('Unrequested history')
          return {entries:[],more:true,stale:false}
        case 'author_requirements':
          if (guide) {
            const doc = { project: args.url, checked_at: new Date().toISOString(), hints: [], install_checked: true }
            if (!args.online) return page === 'Guide-Cache-NL' ? { ...doc, install: 'Use the supplied Install.bat.' } : null
            result.checks.push(args.url)
            if (page === 'Guide-Error') throw { network: limited, kind: limited.kind, detail: limited.detail }
            return { ...doc, install: page === 'Guide-Empty' ? null : '1. Extract the release archive.\n2. Run Install.bat from the extracted folder.' }
          }
          if (!args.online) return null
          if (page==='Large-Retry') {
            if (!result.transfers.includes('confirm_large_stage')) result.errors.push('Checked before staging approval')
            if (result.checks.length && now()<until) result.errors.push('Retried README before provider cooldown expired')
          }
          result.checks.push('hints')
          if (result.checks.length === 1) throw { network: limited, kind: limited.kind, detail: limited.detail }
          return { project: git, checked_at: new Date().toISOString(), hints: ['VISE'] }
        case 'search_projects':
          result.checks.push('search')
          throw { network: { ...limited, resource: 'search', status: 429 }, kind: limited.kind, detail: limited.detail }
        case 'project_info':
          result.checks.push(args.url)
          if (result.checks.length === 1) throw { network: limited, kind: limited.kind, detail: limited.detail }
          return { url: git, version: 'v1.2.1', release_url: git + '/releases' }
        case 'github_connection': {
          if(args.action==='token'){
            if(args.input!=='github_pat_fixture') throw Error('Unexpected test input')
            return {login:'fixture-user',method:'token',wait:0}
          }
          if(args.action==='disconnect')result.disconnected=true
          return {login:null,wait:0}
        }
        case 'api_usage': {
          const core = { host: 'api.github.com', resource: 'core', limit: 60, remaining: blocked ? 0 : 58, used: blocked ? 60 : 2,
            reset_at: blocked ? until : base + 3590, retry_at: blocked ? until : null, last_success: blocked ? base - 240 : now(),
            observed_at: now(), last_error: blocked ? 'rate_limited' : null, authenticated: false }
          return [core, { ...core, resource: 'search', limit: 10, remaining: 8, used: 2, reset_at: base + 45, retry_at: null, last_error: null, last_success: base - 18 },
            { ...core, host: 'git.gtahub.st', limit: null, remaining: null, used: null, reset_at: null, retry_at: null, last_error: null, last_success: base - 8 }]
        }
        case 'catalog':
          result.modes.push([args.mode, args.sourceId ?? null])
          if (args.mode === 'source_due' && args.sourceId === 'extended') {
            if (now() < until) result.errors.push('early retry')
            blocked = false
          }
          return { builds: [{ id: 'vodka', name: 'VODKA' }], offline: false, generated: 'fixture',
            mods: cards ? examples : project ? [examples[3]] : [mod('ExtendedShops', git, 'extended', 'iMex6K', 'v1.2.1'), mod('Homestead', hub, 'homestead', 'seven', 'v0.2.0-rc.23')],
            problems: blocked ? [{ source_id: 'extended', source_name: sources[1].name, network: limited, kind: limited.kind, detail: limited.detail }] : [],
            source_status: sources.map(({ id }) => {
              const stale = blocked && id === 'extended'
              return { source_id: id, stale, checked_at: base - (stale ? 3780 : 10), next_due_at: stale ? null : base + 3600 }
            }) }
        case 'repositories': return linking ? [{ primary_url: hub, fallback_url: 'https://github.com/svnvs/homestead',
          installer_url: hub + '-installer/releases' }] : []
        case 'take_links': return []
        case 'framework_packages': return largeFramework ? [{
          id: saved.id, filename: saved.filename, framework: 'vise', version: saved.version,
          tracked: true, staged: true, downloaded: true, installers: [], can_run: false,
        }] : []
        case 'diagnostic_results': return { install_id: 'example', build: null, vise: '0.9.1', unavailable: null, eligible: [], doctor: null, scripts: [] }
        default:
          if (!cmd.startsWith('plugin:')) result.errors.push('Unexpected action ' + cmd)
          return null
      }
    },
  }

  const find = q => document.querySelector(q)
  const all = q => Array.from(document.querySelectorAll(q))
  const press = q => find(q)?.click()
  const projects = () => all('.match-editor button[data-project]').map(button => button.dataset.project).sort()
  const projectCard = url => '.managed-card.project-card[data-project="' + url + '" i]'
  const fileRows = url => all(projectCard(url) + ' .project-file').filter(row => row.getClientRects().length)
  const wardrobeCard = () => {
    const card = find(projectCard(groups.wardrobe))
    return {
      installed: card?.querySelector('.managed-versions dd')?.textContent,
      method: card?.querySelector('.project-method')?.textContent,
      editable: !!card?.querySelector('button.edit-project:not(:disabled)'),
    }
  }
  const enterText = (selector, value) => {
    const input = find(selector)
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, value)
    input.dispatchEvent(new Event('input', { bubbles: true }))
  }
  const fixture = extraFixture?.({ page, result, examples, stages, files, component, find, all, enterText,
    press, managedFiles, boot, sources, bridge, mod, scanned })
  if(page==='Recovered')setTimeout(async()=>{
    const wait=()=>new Promise(resolve=>setTimeout(resolve,90))
    try{
      press('.github-connection .row .btn-link')
      await wait()
      enterText('.github-connection input[type=password]','github_pat_fixture')
      find('.github-connection form').requestSubmit()
      await wait()
      if(!find('.github-connection').innerText.includes('@fixture-user')||find('.github-connection input'))throw Error('GitHub connection display')
      press('.github-connection > button')
      await wait()
      result.anonymous=!!find('.github-connection .row .btn-link')
    }catch(e){result.errors.push(String(e))}
  },1800)
  if (fixture) setTimeout(() => fixture.run().then(() => { result.fixtureDone = true })
    .catch(error => result.errors.push(String(error))), 440)
  setTimeout(() => {
    result.initial = find('.source-problems')?.innerText.includes('403')
    const nav = page.endsWith('Frameworks') ? 'Frameworks' : language === 'nl' ? 'Installaties' : 'Installations'
    if (action) all('.nav-item').find(e => e.textContent.trim().startsWith(nav))?.click()
    else if (page === 'Releases') press('.refresh')
    else if (page !== 'Rate-Limit' && !page.startsWith('Review-')) press('.source-problems > button:not(.clear-notes)')
  }, 280)
  if (exerciseFilters) setTimeout(() => {
    exerciseFilters({ page, find, all, enterText, examples })
      .then(() => { result.filtersDone = true })
      .catch(e => result.errors.push(String(e)))
  }, 440)
  if (editingAppearance) setTimeout(() => {
    appearance.run({ find, all, enterText })
      .then(() => { result.appearanceDone = true })
      .catch(e => result.errors.push(String(e)))
  }, 440)
  if (tracking) setTimeout(() => {
    exerciseTracking({ page, result, bridge, groups, find, all, enterText, projectCard })
      .then(() => { result.trackingDone = true })
      .catch(e => result.errors.push(String(e)))
  }, 440)
  if (large) setTimeout(async () => {
    const check = (condition, message) => { if (!condition) throw new Error(message) }
    const wait = () => new Promise(resolve => setTimeout(resolve, 120))
    const click = async el => {
      check(el?.getClientRects().length && !el.disabled, 'Missing staging control')
      el.click()
      await wait()
    }
    const logo = () => all('.card').find(el => el.textContent.includes('gta6-real-car-logos'))
    const retry = () => logo()?.querySelector('.package-details .managed-links button')
    const checkPrompt = () => {
      const panel = find('dialog[open] .large-stage')
      check(panel?.textContent.includes(largeFile), 'Missing file in size prompt')
      const sizes = all('.large-stage dd').map(el => el.textContent)
      const expected = page === 'Large-Keep-NL' ? ['276,5 MiB', '555,1 MiB'] : ['276.5 MiB', '277.6 MiB']
      check(sizes.join() === expected.join() && panel.textContent.includes('250'), 'Missing sizes ' + sizes)
      if (page === 'Large-Keep-NL') check(panel.textContent.includes('2 bestanden'), 'Missing large file count')
      check(find('.large-stage-approve') && find('.large-stage-keep'), 'Missing choice')
      check(document.activeElement !== find('.large-stage-approve'), 'Approval should never be focused by default')
      check(!result.transfers.includes('confirm_large_stage'), 'Confirmed before consent')
      check(panel.scrollWidth <= panel.clientWidth + 1, 'Overflow in size prompt')
    }
    try {
      if (largeFramework) {
        await click(find('.fw-card details summary'))
        await click(find('.fw-saved button:last-child'))
      } else if (largeRetry) await click(retry())
      else {
        await click(logo()?.querySelector('.download-actions button'))
        if (page === 'Large-Local') await click(find('dialog[open] .dialog-actions .btn-secondary'))
      }
      checkPrompt()
      if (page === 'Large-Stage') return
      if (page === 'Large-Cancel') {
        find('.large-stage').closest('dialog').dispatchEvent(new Event('cancel', { cancelable: true }))
        await wait()
      } else if (page !== 'Large-Approve' && page !== 'Large-Error') await click(find('.large-stage-keep'))
      if (page === 'Large-Retry') {
        check(!find('dialog[open]') && !find('.package-details [role=alert]'), 'Decline shown as error')
        await click(retry())
        checkPrompt()
      }
      const approve = ['Large-Retry', 'Large-Approve', 'Large-Error'].includes(page)
      if (approve) await click(find('.large-stage-approve'))
      check(!find('dialog[open]'), 'Unexpected dialog after decision')
      if (page === 'Large-Error') {
        check(find('.package-details [role=alert]')?.textContent.includes('ZIP changed'), 'Lost confirmation failure')
      } else if (largeFramework) {
        check(find('.fw-local')?.textContent.includes('Staged'), 'Decline lost existing stage')
      } else if (approve) {
        if (!largeRetry) await click(logo()?.querySelector('[data-step=install]'))
        check((largeRetry ? logo() : find('.install-guide'))?.textContent.includes('Installer.bat'), 'Approval did not update staging')
      } else if (largeRetry) {
        check(retry() && !find('.package-details [role=alert]'), 'Cancel lost retry')
      } else {
        check(logo()?.querySelector('[data-status=downloaded]'), 'Decline lost the download')
      }
    } catch (e) {
      result.errors.push(String(e))
    } finally {
      result.stageDone = true
    }
  }, 440)
  const libraryCard = i => find('.discover-page .card[data-key="' + examples[i].key + '"]')
  if (page === 'Discover' || page === 'Discover-NL') setTimeout(async () => {
    // Installer recognition moved to the drawer. Visit every staged project.
    result.guideLabels = []
    for (let i = 1; i < examples.length; i++) {
      libraryCard(i)?.querySelector('.link-title')?.click()
      await new Promise(resolve => setTimeout(resolve, 110))
      result.guideLabels[i] = find('.project-drawer .package-method')?.textContent
      press('.drawer-close')
      await new Promise(resolve => setTimeout(resolve, 70))
    }
  }, 400)
  setTimeout(() => {
    if (guide) libraryCard(page === 'Guide-Empty' ? 0 : page === 'Guide-Manual' ? 1 : 3)?.querySelector('.link-title')?.click()
    if (page === 'Discover-Updates') press('[data-filter=updates]')
    if (page === 'Requirements') press('.managed-card .dep-details summary')
    if (page === 'Search' || linking) press('.managed-card .card-foot button:last-child')
  }, 410)
  setTimeout(() => {
    if (page === 'Discover-Updates') press('.card:has([data-status=updateStaged]) [data-step=install]')
    if (page === 'Search') press('#match-search-toggle')
    if (linking) press('#match-sources-toggle')
    if (groups && !tracking) {
      result.initialCards = all('.manage-page .managed-card').length
      result.grouping = find('#group-projects')?.getAttribute('aria-pressed')
      result.titles = [vise, groups.wardrobe].map(url => find(projectCard(url) + ' h3')?.textContent)
      result.collapsed = !fileRows(vise).length && !fileRows(groups.wardrobe).length
      if (project) {
        result.before = wardrobeCard()
        if (page === 'Project-Detected-NL') press(projectCard(groups.wardrobe) + ' button.project-toggle')
        else if (page !== 'Project') press(projectCard(groups.wardrobe) + ' button.edit-project')
      } else if (page === 'Groups-Search-NL') enterText('.titlebar-search input', 'WardrobeStudioArchives.dll')
      else if (page === 'Groups-Edit') press('#group-projects')
      else press(projectCard(vise) + ' button.project-toggle')
    }
  }, 520)
  setTimeout(() => {
    if (page === 'Discover-Updates') press('.project-drawer .download-folders button:last-child')
    if (page === 'Frameworks') press('.fw-page .page-head .btn-secondary')
    if (['Guide', 'Guide-Empty', 'Guide-Error'].includes(page)) press('.guide-fetch')
    if (page === 'Manage') press('.managed-card .card-foot .btn-link')
    if (page === 'Requirements') press('.managed-card .dep-author button')
    if (page === 'Search') press('.match-search button[type=submit]')
    if (linking) {
      result.projects = projects()
      result.initialUrl = find('#match-project')?.value
      if (page === 'Link-Save') press('button[data-project="' + hub + '"]')
      if (page === 'Link-Edit-NL' || page === 'Link-Keyboard') enterText('#match-sources-filter', 'mAtOtOrU')
    }
    if (page === 'Groups' || page === 'Groups-Expanded') {
      const rows = fileRows(vise)
      result.viseRows = rows.length
      result.viseNames = groups.files.slice(0, 8).every(f => rows.some(row => row.textContent.includes(f.name)))
      if (page === 'Groups') press(projectCard(vise) + ' button.project-toggle')
    }
    if (page === 'Groups-Edit') {
      result.flatCards = all('.manage-page .managed-card').length
      result.flatGroups = all('.manage-page .project-card').length
      press('#group-projects')
    }
    if (project && !['Project', 'Project-Detected-NL'].includes(page)) {
      result.draft = [find('#match-project')?.value, find('#match-method')?.value, find('#match-version')?.value]
      const listing = find('.match-members')?.textContent ?? ''
      result.members = groups.wardrobeFiles.every(f => listing.includes(f.path.split('/').pop()))
      if (page === 'Project-Save' || page === 'Project-Error') {
        enterText('#match-version', 'v1.0.9')
        const method = find('#match-method')
        method.value = 'exe'
        method.dispatchEvent(new Event('change', { bubbles: true }))
      }
    }
    if (page === 'Sources') {
      press('.source-rows button.btn-icon[aria-label*=homestead]')
      find('.source-rows')?.scrollIntoView({ block: 'center', behavior: 'instant' })
    } else if (find('#api-usage')) {
      if (find('.api-queue')) find('.api-queue').open = true
      find('#api-usage').scrollIntoView({ block: 'center', behavior: 'instant' })
    }
  }, 640)
  setTimeout(() => {
    result.blocked = document.body.innerText.includes(page === 'Search' ? 'HTTP 429' : '403')
    if (page === 'Groups-Edit') press(projectCard(groups.wardrobe) + ' button.project-toggle')
    if (page === 'Project-Save' || page === 'Project-Error') press('.dialog-actions .btn-primary')
    if (page === 'Project-Clear') press('.dialog-actions .match-unlink')
    if (page === 'Link-Save') {
      result.draft = [find('#match-project')?.value, find('#match-installer')?.value, find('#match-version')?.value]
      press('.dialog-actions .btn-primary')
    }
    if (page === 'Link-Keyboard') {
      result.disabled = find('button[data-project="' + loot + '"]')?.innerText.includes('Disabled')
      find('#match-sources-filter')?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
    }
    window.dispatchEvent(new Event('focus'))
    window.dispatchEvent(new Event('online'))
  }, 860)
  if (page === 'Link-Save') setTimeout(() => {
    if (result.saves.length || !find('.match-review')) result.errors.push('Missing manual link confirmation')
    press('.dialog-actions .btn-primary')
  }, 1120)
  if (page === 'Groups-Edit') setTimeout(() => {
    const rows = fileRows(groups.wardrobe)
    result.wardrobeRows = rows.length
    rows.find(row => row.textContent.includes('0-WardrobeStudioRow.asi'))?.querySelector('.project-edit')?.click()
  }, 1120)
  if (['Project-Save', 'Project-Error', 'Project-Clear'].includes(page)) {
    setTimeout(() => {
      const reset = page === 'Project-Clear'
      if (result.saves.length || !find('dialog[open]') || (!reset && !find('.match-review'))) {
        result.errors.push('Missing project confirmation')
      }
      press(reset ? '.dialog-actions .btn-secondary' : '.dialog-actions .btn-primary')
    }, 1120)
    setTimeout(() => {
      result.after = wardrobeCard()
      result.dialogOpen = !!find('dialog[open]')
      result.failure = !!find('.match-editor [role=alert]')
      if (page === 'Project-Save') all('.nav-item').find(e => e.textContent.trim() === 'Mod Library')?.click()
    }, 1600)
  }
  setTimeout(() => {
    if (groups && !tracking) {
      result.shown = all('.manage-page .managed-card').length
      result.wardrobe = !!find(projectCard(groups.wardrobe))
      result.wardrobeFiles = fileRows(groups.wardrobe).length
      result.uiVersion = fileRows(groups.wardrobe).find(row => row.textContent.includes('UiKit.dll'))?.querySelector('.project-state')?.textContent
      result.openRows = fileRows(vise).length
      result.editing = find('.match-file .path')?.textContent
      result.editUrl = find('#match-project')?.value
      result.standalone = all('.managed-card:not(.project-card) .by').map(el => el.textContent).join(' ')
      if (page === 'Project-Save') result.discoverVersion = find('.discover-page .card .version-pair dd')?.textContent
    }
    if (linking) {
      result.filtered = projects()
      result.dialogOpen = !!find('dialog[open]')
      result.url = find('#match-project')?.value
      if (page === 'Link-Keyboard') {
        result.installedVersion = find('#match-version')?.value
        result.unchanged = sources.find(s => s.id === 'loot').enabled === false
      }
    }
    if (cards) {
      result.cards = examples.map((_, i) => libraryCard(i)).filter(Boolean).map(c => ({
        status: c.querySelector('.release-status')?.dataset.status,
        versions: Array.from(c.querySelectorAll('.version-pair dd'), d => d.textContent),
      }))
      if (guide) {
        const dialog = find('.project-drawer[open] .install-guide')
        result.guide = dialog?.textContent
        result.excerpt = find('.guide-excerpt')?.innerText
        result.warning = !!find('.install-guide [role=alert]')
        result.external = find('.guide-project')?.innerText
        result.open = !!find('.project-drawer .download-folders')
      }
      if (page === 'Discover' || page === 'Discover-NL') {
        const color = selector => getComputedStyle(find(selector)).color
        const staged = '.card[data-tone=staged] '
        result.stagedColors = ['[data-filter=staged] svg', staged + '.release-status',
          staged + '.version-pair dd', staged + '[data-step=stage][data-complete=true]'].map(color)
        result.currentColor = color('.card[data-tone=current] .release-status')
        result.downloadColors = [color('[data-filter=downloaded] svg'), color(staged + '[data-step=download][data-complete=true]')]
      }
      result.filter = find('[data-filter=updates]')?.innerText
      result.oldTier = !!find('.discover-page .pop-tier')
    }
    result.view = all('.api-row').map(row => row.className)
    result.queued = !!find('.api-queue')
    result.recovered = !document.body.innerText.includes(page === 'Search' ? 'HTTP 429' : '403')
    if (document.body.innerText.includes('TypeError:')) result.errors.push('Rendered an unexpected TypeError')
    if (document.body.innerText.includes('never-render')) result.errors.push('leaked query parameters')
    for (const el of all('.page,.api-row,.api-queue,.mod-row,.source-problems,.managed-card,.project-file,.project-method,.fw-card,.sidebar,.status-filters,.status-filters button,.discover-page .card,.version-pair,.card-foot,.release-status,.card-meta,.match-editor,.match-heading,.match-options,.match-members,.guide-link,.install-guide,.guide-layout,.guide-author,.guide-files,.guide-summary,.installation-editor,.install-history-panel,.install-watch,.install-details,.install-info,.install-file,.install-fields,.install-url,.appearance-tools,.appearance-crop,.appearance-name,.download-actions,.import-zip,.step-wrap button,.project-drawer,.mod-page,.drawer-versions,.recovery-box,.location-row,.comparison-result,.recovery-group,.kb-group,.kb-keys,.kb-row,.kb-detail,.kb-filters,.kb-head')) {
      if (el.scrollWidth > el.clientWidth + 1) result.errors.push('overflow ' + el.className)
    }
    document.title = btoa(encodeURIComponent(JSON.stringify(result)))
  }, extraFixture ? 5400 : editingAppearance ? 4700 : 2700)
}

const pageHtml = readFileSync(join(ui, 'index.html'), 'utf8')
const server = createServer((request, response) => {
  const url = new URL(request.url, 'http://localhost')
  if (url.pathname === '/decode-tick') {
    setTimeout(() => response.writeHead(204).end(), 10)
    return
  }
  if (url.pathname === '/') {
    const page = url.searchParams.get('page')
    const params = [page, version, /^(Groups|Project|Tracking-)/.test(page) ? groupedFixture(page) : null]
    const appearance = page.startsWith('Appearance-') || page === 'Discover-Filters' || page.startsWith('Library-') ? appearanceFixture : null
    const filters = filterPages.includes(page) ? exerciseFilters : null
    const extra = reviewPages[page]?reviewFixture:detailsPages[page] ? detailsFixture : keyPages.includes(page) ? keyFixture : importPages.includes(page) ? importFixture : portablePages.includes(page) ? portableFixture : recoveryPages.includes(page) ? recoveryFixture : inventoryPages.includes(page) ? inventoryFixture : libraryPages[page] ? libraryFixture : null
    const script = '(' + scenario.toString() + ')(...' + JSON.stringify(params) + ',' + installationFixture + ',' + exerciseTracking + ',' + appearance + ',' + filters + ',' + extra + ')'
    response.setHeader('Content-Type', 'text/html; charset=utf-8')
    // Virtual time can capture a transparent opening dialog or the previous filter's colors.
    const still = url.searchParams.has('still')
      ? '<style>.dialog[open] { animation: none !important } .status-filters button { transition: none !important }</style>' : ''
    response.end(pageHtml.replace('<head>', () => '<head>' + still + '<script>' + script.replaceAll('</script>', '<\\/script>') + '</script>'))
    return
  }
  if (!/^\/(assets\/[\w.-]+|favicon.png)$/.test(url.pathname) || !existsSync(join(ui, url.pathname))) {
    response.writeHead(404).end()
    return
  }
  const types = { js: 'text/javascript', css: 'text/css', png: 'image/png', woff2: 'font/woff2', svg: 'image/svg+xml' }
  response.setHeader('Content-Type', types[url.pathname.split('.').pop()] || 'application/octet-stream')
  response.end(readFileSync(join(ui, url.pathname)))
})

async function inspect(page, image = false) {
  const folder = mkdtempSync(join(target, 'network-preview-'))
  try {
    const shot = join(root, 'dist', 'GTA-VIsta_' + version + '_' + page + '-example.png')
    const extra = !!reviewPages[page]||!!detailsPages[page] || keyPages.includes(page) || importPages.includes(page) || portablePages.includes(page) || recoveryPages.includes(page) || inventoryPages.includes(page) || !!libraryPages[page]
    // Edge --dump-dom includes its frame in --window-size. Screenshots use
    // the entire requested size. Match the actual WebView dimensions in both.
    const viewport = reviewPages[page]||detailsPages[page] || ({'Keys-Small':'960,620','Keys-Medium':'1280,820','Keys-Large':'1920,1080'})[page.replace(/-NL$/, '')] || (keyPages.includes(page) && (page.endsWith('-NL') ? '750,1020' : '1440,1060')) || ((portablePages.includes(page) || importPages.includes(page)) && '1340,1100') || libraryPages[page] || ({'Recovery-Locations':'1280,1010','Recovery-Bundles':'1280,1120'})[page] || '1280,820'
    const width = extra ? image ? viewport : viewport.split(',').map((n, i) => Number(n) + [34, 97][i]).join(',')
      : image && page === 'Tracking-Discover' ? '1280,1240'
      : image && page === 'Discover-Filters' ? '1340,1220'
      : image && page === 'Discover' ? '1280,1140' : image && page === 'Groups-Expanded' ? '1340,1350'
      : image && page === 'Tracking-Review' ? '1340,1230'
      : image && !page.endsWith('-NL') ? '1340,945' : '994,717'
    const flags = ['--headless', '--no-first-run', '--no-default-browser-check', '--disable-extensions', '--disable-gpu',
      '--disable-background-networking', '--user-data-dir=' + folder, '--window-size=' + width,
      extra ? '--virtual-time-budget=6000' : page.startsWith('Appearance-') ? '--virtual-time-budget=5000' : '--virtual-time-budget=3000',
      image ? '--screenshot=' + shot : '--dump-dom', 'http://127.0.0.1:' + server.address().port + '/?page=' + page + (image ? '&still' : '')]
    const { stdout } = await promisify(execFile)(edge, flags, { windowsHide: true, timeout: 20_000, maxBuffer: 4 * 1024 * 1024 })
    if (image) return
    const encoded = stdout.match(/<title>([^<]*)<\/title>/)?.[1]
    assert(encoded && encoded !== 'GTA VIsta', 'Missing test result for ' + page)
    const record = JSON.parse(decodeURIComponent(Buffer.from(encoded, 'base64').toString()))
    assert.deepEqual(record.errors, [], page + ' · ' + record.errors.join(' · '))
    const expected = [['snapshot', null]]
    if (page === 'Sources') expected.push(['source', 'homestead'])
    if (page === 'Releases') expected.push(['releases', null])
    if (page === 'Recovered') expected.push(['source_due', 'extended'])
    if (['Keys-Switch', 'Recovery-Link', 'Recovery-Locations', 'Recovery-Relocation'].includes(page)) expected.push(['snapshot', null])
    if(page==='Review-Dismiss')expected.push(...Array.from({length:3},()=>['snapshot',null]))
    if(page==='Review-Library')expected.push(['snapshot',null])
    assert.deepEqual(record.modes, expected)
    if (extra) {
      assert(record.fixtureDone, 'Scenario did not finish for ' + page)
      assert.deepEqual(record.checks, ['Library-Actions', 'Library-Auto', 'Library-Corrupt', 'Import-Older', 'Import-Stage'].includes(page) ? ['hints'] : [])
      if (record.density) console.log(page, record.density)
    } else if (page.startsWith('Appearance-')) {
      assert(record.appearanceDone, 'Appearance exercise did not finish for ' + page)
      assert.deepEqual(record.checks, [])
      assert(!record.opened)
    } else if (page.startsWith('Large-')) {
      assert(record.stageDone, 'Staging exercise did not finish for ' + page)
      const expected = {
        'Large-Stage': ['download_mod'],
        'Large-Approve': ['download_mod', 'confirm_large_stage'],
        'Large-Keep-NL': ['download_mod', 'dismiss_large_stage'],
        'Large-Local': ['download_mod', 'local_release', 'dismiss_large_stage'],
        'Large-Retry': ['stage_download', 'dismiss_large_stage', 'stage_download', 'confirm_large_stage'],
        'Large-Cancel': ['stage_download', 'dismiss_large_stage'],
        'Large-Error': ['stage_download', 'confirm_large_stage'],
        'Large-Frameworks': ['stage_framework_package', 'dismiss_large_stage'],
      }
      assert.deepEqual(record.transfers, expected[page])
      // Retry from Installations uses the shorter simulated provider cooldown.
      assert.deepEqual(record.checks, page === 'Large-Retry' ? ['hints', 'hints'] : page === 'Large-Approve' ? ['hints'] : [])
      assert(!record.opened)
    } else if (page.startsWith('Tracking-')) {
      assert.deepEqual(record.checks, [])
      assert(record.trackingDone, 'Tracking exercise did not finish for ' + page)
    } else if (page.startsWith('Guide')) {
      const readme = ['Guide', 'Guide-Empty', 'Guide-Error'].includes(page)
      const hub = page === 'Guide-Empty'
      assert.deepEqual(record.checks, readme ? [hub ? 'https://git.gtahub.st/seven/homestead' : 'https://github.com/SirReborn/wardrobe-studio'] : [])
      assert.equal(record.open, !hub)
      assert.equal(record.warning, page === 'Guide-Error')
      assert(!record.opened)
      if (page === 'Guide-Manual') {
        assert.match(record.guide, /ExtendedShops\/plugins\/ExtendedShops.asi/)
        assert.match(record.guide, /scripts\/shop.luau/)
        assert.match(record.guide, /No installer found/)
      } else if (hub) {
        assert.match(record.guide, /No installation section/)
        assert.match(record.external, /git.gtahub.st/)
      } else {
        assert.match(record.guide, /mods\/UiKit.dll/)
        assert.match(record.guide, /Install.bat/)
        if (!record.warning) assert.match(record.excerpt, /Install.bat/)
      }
    } else if (filterPages.includes(page)) {
      assert(record.filtersDone, 'Filter exercise did not finish for ' + page)
      assert.deepEqual(record.checks, [])
      assert(!record.opened)
    } else if (page.startsWith('Discover')) {
      assert.deepEqual(record.checks, [])
      const filtered = page === 'Discover-Updates'
      assert.equal(record.cards.length, filtered ? 2 : 6)
      assert.match(record.filter, /2/)
      assert(!record.oldTier)
      assert.deepEqual(record.cards[0], { status: 'update', versions: ['0.2.0-rc.21', '0.2.0-rc.25'] })
      assert.deepEqual(record.cards[filtered ? 1 : 2], { status: 'updateStaged', versions: ['1.6.1', '1.6.2'] })
      if (filtered) assert.deepEqual(record.opened, { id: 'saved', folder: 'staging' })
      else {
        const gold = page === 'Discover-NL' ? 'rgb(128, 89, 0)' : 'rgb(255, 209, 102)'
        assert.deepEqual(record.stagedColors, Array(4).fill(gold))
        assert.equal(record.downloadColors[0], record.downloadColors[1])
        assert.equal(new Set([gold, record.currentColor, record.downloadColors[0]]).size, 3)
        assert.equal(record.cards[1].status, 'current')
        assert.equal(record.cards[3].status, 'staged')
        assert.match(record.guideLabels[1], /ASI.*LUAU/s)
        assert.match(record.guideLabels[2], /BAT.*EXE.*PS1/s)
        assert.match(record.guideLabels[3], /Install.bat/)
        assert.match(record.guideLabels[4], /DLL.*mods/s)
        assert.match(record.guideLabels[5], /Install.cmd/)
        assert.equal(record.cards[3].versions.at(-1), '1.0.8')
      }
    } else if (page.startsWith('Groups')) {
      assert.deepEqual(record.checks, [])
      assert.equal(record.initialCards, 4)
      assert.equal(record.grouping, 'true')
      assert(record.collapsed)
      assert.match(record.titles[0], /vise/i)
      assert.match(record.titles[1], /wardrobe[ -]?studio/i)
      assert(record.wardrobe)
      assert.equal(record.shown, page === 'Groups-Search-NL' ? 1 : 4)
      if (page !== 'Groups-Search-NL') {
        assert.doesNotMatch(record.standalone, /UiKit\.dll/)
        assert.match(record.standalone, /Kerosene\.asi/)
        assert.match(record.standalone, /VanIty\.asi/)
      }
      if (page === 'Groups' || page === 'Groups-Expanded') {
        assert.equal(record.viseRows, 8)
        assert(record.viseNames)
        assert.equal(record.openRows, page === 'Groups' ? 0 : 8)
      }
      if (page === 'Groups-Edit') {
        assert.equal(record.wardrobeRows, 4)
        assert.equal(record.editing, '{exe}/plugins/0-WardrobeStudioRow.asi')
        assert.equal(record.editUrl, 'https://github.com/SirReborn/wardrobe-studio')
        assert.equal(record.flatCards, 14)
        assert.equal(record.flatGroups, 0)
      }
      if (page === 'Groups-Search-NL') assert.equal(record.wardrobeFiles, 4)
    } else if (page.startsWith('Project')) {
      const { wardrobe, wardrobeFiles } = groupedFixture(page)
      const clearing = page === 'Project-Clear'
      const editing = !['Project', 'Project-Detected-NL'].includes(page)
      const committing = clearing || page === 'Project-Save' || page === 'Project-Error'
      const original = clearing ? '1.0.9' : '1.0.8'
      const byPath = (a, b) => a.path.localeCompare(b.path)
      assert.deepEqual(record.checks, [])
      assert.equal(record.opened, undefined)
      assert(record.before.editable && record.collapsed)
      assert.equal(record.before.installed?.replace(/^v/, ''), original)
      assert.match(record.before.method, clearing ? /exe/i : /install\.bat/i)
      if (page === 'Project-Detected-NL') {
        assert.equal(record.wardrobeFiles, 4)
        assert.match(record.uiVersion, /1\.1\.2/)
      }
      if (editing) {
        assert(record.members, 'The editor must list every affected Wardrobe Studio file')
        assert.equal(record.draft[0], wardrobe)
        assert.equal(record.draft[1], clearing ? 'exe' : 'bat')
        assert.equal(record.draft[2]?.replace(/^v/, ''), original)
      }
      assert.equal(record.saves.length, committing ? 1 : 0)
      if (committing) {
        const { files, ...args } = record.saves[0]
        assert.deepEqual(files.sort(byPath), wardrobeFiles.sort(byPath))
        assert.deepEqual(args, {
          installId: 'example', project: wardrobe,
          link: clearing ? null : { url: wardrobe, method: 'exe', version: 'v1.0.9', installer_url: null },
        })
        assert.equal(record.dialogOpen, page === 'Project-Error')
        assert.equal(record.failure, page === 'Project-Error')
        assert.equal(record.after.installed?.replace(/^v/, ''), page === 'Project-Save' ? '1.0.9' : '1.0.8')
        assert.match(record.after.method, page === 'Project-Save' ? /exe/i : /install\.bat/i)
        if (page === 'Project-Save') assert.equal(record.discoverVersion, '1.0.9')
      }
    } else if (page.startsWith('Link-')) {
      const hub = 'https://git.gtahub.st/seven/homestead'
      const git = 'https://github.com/iMex6K/ExtendedShops'
      const loot = 'https://github.com/Matotoru/LootGoblinTracker'
      assert.deepEqual(record.checks, [])
      assert.deepEqual(record.projects, [git, hub, loot].sort())
      assert.equal(record.initialUrl, page === 'Link-Edit-NL' ? git : '')
      if (page === 'Link-Save') {
        const installer = hub + '-installer/releases'
        assert.deepEqual(record.draft, [hub, installer, '0.2.0-rc.21'])
        assert.deepEqual(record.saves, [{ installId: 'example', path: '{mods}/homestead.dll', sha256: 'example',
          link: { url: hub, installer_url: installer, method: 'manual', version: '0.2.0-rc.21' } }])
        assert(!record.dialogOpen)
      } else if (page === 'Link-Keyboard') {
        assert(record.dialogOpen && record.disabled && record.unchanged)
        assert.equal(record.url, loot)
        assert.equal(record.installedVersion, '')
        assert.deepEqual(record.saves, [])
      } else {
        assert(record.dialogOpen)
        assert.deepEqual(record.filtered, page === 'Link-Edit-NL' ? [loot] : record.projects)
        assert.equal(record.url, record.initialUrl)
        assert.deepEqual(record.saves, [])
      }
    } else if (page === 'Requirements' || page === 'Search') {
      assert.deepEqual(record.checks, page === 'Search' ? ['search'] : ['hints', 'hints'])
      assert(record.blocked && record.recovered)
    } else if (page === 'Frameworks' || page === 'Manage') {
      const git = 'https://github.com/iMex6K/ExtendedShops'
      assert.deepEqual(record.checks, page === 'Frameworks' ? ['all', 'vise'] : [git, git])
      assert(record.blocked && record.recovered)
    } else {
      assert(record.initial)
      if (page.startsWith('API-Usage') || page === 'Recovered') {
        assert.deepEqual(record.view, [page === 'Recovered' ? 'api-row healthy' : 'api-row limited', 'api-row healthy', 'api-row available'])
        if(page==='Recovered')assert(record.disconnected&&record.anonymous,'GitHub disconnect')
        assert.equal(record.queued, page !== 'Recovered')
        assert.equal(record.recovered, page === 'Recovered')
      }
    }
    console.log(page + ' passed')
  } finally {
    const path = realpathSync(folder)
    assert(dirname(path) === realpathSync(target) && path === folder && basename(path).startsWith('network-preview-'))
    rmSync(path, { recursive: true, maxRetries: 4, retryDelay: 200 })
  }
}

await new Promise(ready => server.listen(0, '127.0.0.1', ready))
try {
  const discover = ['Discover', 'Discover-NL', 'Discover-Updates', ...filterPages]
  const guides = ['Guide', 'Guide-Manual', 'Guide-Empty', 'Guide-Cache-NL', 'Guide-Error']
  const large = ['Stage', 'Approve', 'Keep-NL', 'Local', 'Retry', 'Cancel', 'Error', 'Frameworks'].map(name => 'Large-' + name)
  const appearance = ['Crop', 'Discover', 'Manage', 'Fit', 'Reset', 'Cancel'].map(name => 'Appearance-' + name)
  const links = ['Link-Sources', 'Link-Save', 'Link-Edit-NL', 'Link-Keyboard']
  const groups = ['Groups', 'Groups-Expanded', 'Groups-Edit', 'Groups-Search-NL']
  const project = ['Project', 'Project-Edit', 'Project-Detected-NL', 'Project-Save', 'Project-Error', 'Project-Clear']
  const tracking = ['Discover', 'Preparing', 'Retry', 'Ready', 'Review', 'History', 'Detected', 'Watch', 'Import', 'Correction', 'Discard-NL', 'Link', 'Manual', 'Empty',
    'Recover', 'Error', 'Frameworks'].map(name => 'Tracking-' + name)
  const library = Object.keys(libraryPages)
  const pageName = process.argv.find(v => v.startsWith('--page='))?.slice(7)
  const scenarios = pageName ? [pageName] : process.argv.includes('--library') ? library
    : process.argv.includes('--project-review')?Object.keys(reviewPages)
    : process.argv.includes('--project-details') ? Object.keys(detailsPages)
    : process.argv.includes('--key-bindings') ? keyPages
    : process.argv.includes('--import-zip') ? importPages
    : process.argv.includes('--portable') ? portablePages
    : process.argv.includes('--recovery') ? recoveryPages
    : process.argv.includes('--inventory') ? inventoryPages
    : process.argv.includes('--discover') ? discover : process.argv.includes('--link-only') ? links
    : process.argv.includes('--tracking') ? tracking
    : process.argv.includes('--large-stage') ? large
    : process.argv.includes('--appearance') ? appearance
    : process.argv.includes('--guides') ? [...discover, ...guides]
    : process.argv.includes('--groups') ? groups
    : process.argv.includes('--project-only') ? project
    : [...discover, ...guides, ...large, ...appearance, ...links, ...groups, ...project, ...tracking, 'Requirements', 'Search', 'Rate-Limit', 'API-Usage', 'API-Usage-NL', 'Recovered', 'Sources', 'Releases', 'Frameworks', 'Manage', ...library, ...inventoryPages, ...recoveryPages, ...portablePages, ...importPages, ...keyPages, ...Object.keys(detailsPages),...Object.keys(reviewPages)]
  if (pageName) assert(/^[a-zA-Z0-9-]+$/.test(pageName), 'Use a scenario name')
  for (const page of scenarios.filter(page => !page.endsWith('-NL'))) {
    try { await inspect(page) } catch (error) {
      if (!process.argv.includes('--report-all')) throw error
      console.error(page, error.message)
      process.exitCode = 1
      continue
    }
    if (keyPages.includes(page) && !['Keys-Expanded', 'Keys-Linked', 'Keys-Overview', 'Keys-Drawer', 'Keys-Reviewed', 'Keys-Partial', 'Keys-Narrow-NL','Keys-Observe','Keys-README','Keys-Edit','Keys-Discrepancy','Keys-Backup','Keys-Export','Keys-Edit-NL'].includes(page)) continue
    if (filterPages.includes(page) && page !== 'Discover-Filters') continue
    if (page.startsWith('Large-') && page !== 'Large-Stage') continue
    if (page.startsWith('Appearance-') && !['Appearance-Crop', 'Appearance-Discover'].includes(page)) continue
    if (page.startsWith('Tracking-') && !['Tracking-Discover', 'Tracking-Preparing', 'Tracking-Retry', 'Tracking-Ready', 'Tracking-Review', 'Tracking-History', 'Tracking-Detected', 'Tracking-Watch'].includes(page)) continue
    if (writeImages && !['Guide-Error', 'Guide-Empty', 'Project-Save', 'Project-Clear', 'Project-Error', 'Groups-Edit', 'Link-Save', 'Link-Keyboard',
      'Releases', 'Frameworks', 'Manage', 'Requirements', 'Search'].includes(page)) await inspect(page, true)
  }
} finally {
  server.close()
}
