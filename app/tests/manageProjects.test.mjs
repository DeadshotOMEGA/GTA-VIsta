import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { matchProject, projectVersion } from '../src/manage.ts'
import { fileCard, matchesQuery, projectCards } from '../src/screens/manageProjects.ts'

const { framework_rules: rules } = JSON.parse(readFileSync(new URL('../../crates/core/data/frameworks/index.json', import.meta.url)))
const vise = 'https://github.com/letilav0/VISE'
const wardrobe = 'https://github.com/SirReborn/wardrobe-studio'
const primary = 'https://git.gtahub.st/seven/homestead'
const fallback = 'https://github.com/example/Homestead'
const installer = primary + '-installer'
const links = [{ primary_url: primary, fallback_url: fallback, installer_url: installer + '/releases' }]

function file(path, url, version = null, extra = {}) {
  return fileCard({
    name: path.split('/').pop(), path, enabled: true, installed_version: version, sha256: 'digest',
    changed: false, link: url ? { url, version } : null, candidates: [], ...extra,
  })
}
const report = { components: [], mods: [], issues: [] }

test('groups confirmed links across host aliases and folders without merging installers or changing any records', () => {
  const main = file('{mods}/main.dll', primary, '1.2')
  const helper = file('{exe}/plugins/helper.asi', fallback.toLowerCase() + '/releases', 'v1.2.0', { enabled: false })
  const setup = file('{mods}/setup.dll', installer)
  const other = file('{mods}/other.dll', 'https://github.com/other/Homestead')
  const cards = [main, helper, setup, other]
  const before = structuredClone(cards)
  const result = projectCards(cards, { links, checked: { [primary]: 'v2' } })
  assert.equal(result.length, 3)
  const group = result.find(c => c.members)
  assert.equal(group.project, primary)
  assert.deepEqual(group.members, [main, helper])
  assert.equal(group.version, '1.2')
  assert.equal(group.status, 'update')
  assert.equal(group.enabled, true)
  assert(matchesQuery(group, 'helper.asi', links))
  assert(matchesQuery(group, 'plugins/', links))
  assert.deepEqual(cards, before)
})

test('a moved Wardrobe plugin and helpers form one card and UiKit remains independent', () => {
  const rows = ['{exe}/plugins/WardrobeStudio.asi', '{exe}/plugins/0-WardrobeStudioRow.asi',
    '{mods}/WardrobeStudioArchives.dll', '{mods}/UiKit.dll'].map(path => file(path))
  const bundle_files = rows.slice(0, 3).map(c => ({ path: c.key, sha256: 'digest', project: wardrobe }))
  const mods = [{ path: rows[0].key, project: wardrobe, version: '1.0.6' },
    { path: rows[2].key, project: wardrobe, version: '0.3' }]
  const cards = projectCards(rows, { report: { ...report, bundle_files, mods }, rules, checked: { [wardrobe.toLowerCase()]: 'v1.0.8' } })
  assert.equal(cards.length, 2)
  const group = cards.find(c => c.members)
  assert.equal(group.title, 'Wardrobe Studio')
  assert.equal(group.version, null)
  assert.equal(group.latest, 'v1.0.8')
  assert.equal(group.members[0].reported, '1.0.6')
  assert.equal(group.members[2].reported, '0.3')
  assert.notEqual(group.status, 'update')
  assert.equal(group.status, 'detected')
  assert.equal(group.members.length, 3)
  assert.equal(cards.find(c => !c.members).item.name, 'UiKit.dll')
  assert(rows.every(row => !row.item.link))
})

test('VISE groups exact framework children and only includes a generic proxy with matching bytes', () => {
  const core = file('{exe}/vise_core.dll')
  const child = file('{exe}/plugins/vise-menu.asi')
  const proxy = file('{exe}/xinput1_4.dll')
  const other = file('{exe}/plugins/Kerosene.asi')
  const script = file('{exe}/scripts/auto_tracker.luau')
  const components = [
    { id: 'vise', path: core.key, project: vise, version: '0.9.1' },
    { id: 'vise-menu', path: child.key.toUpperCase(), parent: 'vise' },
    { id: 'kerosene', path: other.key, project: 'https://github.com/ACDevkit/Kerosene', dependencies: [{ id: 'vise' }] },
  ]
  const rows = [core, child, proxy, other, script]
  for (const sha256 of [undefined, 'different', 'digest']) {
    const bundle_files = sha256 ? [{ path: proxy.key, sha256, project: vise }] : []
    const groups = projectCards(rows, { report: { ...report, components, bundle_files }, rules })
    const group = groups.find(c => c.members)
    assert.equal(group.version, '0.9.1')
    assert.deepEqual(group.members, sha256 === 'digest' ? [core, child, proxy] : [core, child])
  }
})

test('changed, ambiguous and name-only suggestions never merge with a confirmed link', () => {
  const main = file('{mods}/main.dll', primary)
  for (const extra of [
    { changed: true, link: { url: primary } },
    { sha256: null },
    { candidates: [{ url: primary, reason: 'name' }] },
    { candidates: [{ url: primary, reason: 'hash' }, { url: wardrobe, reason: 'hash' }] },
  ]) assert.equal(projectCards([main, file('{mods}/helper.dll', null, null, extra)], {}).length, 2)
  const hash = file('{mods}/verified.dll', null, null, { candidates: [{ url: primary, reason: 'hash' }] })
  assert.equal(projectCards([main, hash], {})[0].members.length, 2)
})

test('mixed installed versions stay visible and a staged release is never treated as installed', () => {
  const files = [file('{mods}/one.dll', primary, 'v1'), file('{mods}/two.dll', primary, 'v2')]
  const packages = [{ key: 'downloads', project: primary, status: 'staged', version: 'v3', files: ['three.dll'] }]
  const saved = { key: 'downloads', title: 'Archive', project: primary, version: null, packages }
  const [group] = projectCards([...files, saved], { checked: { [primary]: 'v3' } })
  assert(group.mixed)
  assert.equal(group.version, null)
  assert.notEqual(group.status, 'update')
  assert.deepEqual(group.packages, packages)
  assert.equal(group.latest, 'v3')
  assert.equal(projectCards([files[0], saved], {}).length, 2)
})

test('known companion rules group exact files only and defer to explicit user links', () => {
  const main = file('{exe}/plugins/ExtendedShops.asi')
  const script = '{exe}/scripts/ExtendedShops_pause_icon.luau'
  const similar = file('{mods}/other/ExtendedShops.asi')
  const group = projectCards([main, file(script), similar], { rules })
  assert.equal(group.length, 2)
  assert.equal(group.find(c => c.members).title, 'ExtendedShops')
  assert.equal(projectCards([main, file(script, primary)], { rules }).length, 2)
})

test('unrelated installers, unverified generic proxies and conflicting local evidence cannot adopt a project', () => {
  const core = file('{exe}/vise_core.dll', vise)
  const path = '{exe}/xinput1_4.dll'
  const files = [core, file(path)]
  const options = { rules, report: { ...report, bundle_files: [{ path, sha256: 'digest', project: vise }] } }
  assert.equal(projectCards(files, options).length, 1)
  assert.equal(projectCards(files, { rules, report }).length, 2)
  assert.equal(projectCards([core, file(path, installer)], options).length, 2)
  const mismatched = { ...options.report, issues: [{ id: 'mismatch:proxy', path }] }
  assert.equal(projectCards(files, { rules, report: mismatched }).length, 2)
})

test('a local release check applies to the whole project and preserves file-specific actions', () => {
  const a = file('{mods}/one.dll', primary, '1.0')
  const b = file('{exe}/scripts/two.luau', fallback, null)
  const one = { key: 'example', version: 'v2.0', filename: 'example.zip', files: ['bin/asset.txt'] }
  a.packages = [one]
  const [group] = projectCards([a, b], { links, checked: { [primary]: 'v2.0' } })
  assert.equal(group.status, 'update')
  assert.equal(group.members[1].item.path, '{exe}/scripts/two.luau')
  assert(matchesQuery(group, 'example.zip'))
  assert(matchesQuery(group, 'asset.txt'))
  assert.deepEqual(group.packages, [one])
  const [rechecked] = projectCards([a, b], { links, checked: { [primary]: null } })
  assert.equal(rechecked.latest, null)
  assert.equal(rechecked.status, 'linked')
})

const paths = ['{exe}/plugins/WardrobeStudio.asi', '{exe}/plugins/0-WardrobeStudioRow.asi',
  '{mods}/WardrobeStudioArchives.dll', '{mods}/UiKit.dll']
const recorded = { url: wardrobe, method: 'bat', version: 'v1.0.8', installer_url: null }
const setupRecord = { ...report, bundle_files: paths.map((path, index) => ({
  path, project: wardrobe, sha256: 'digest',
  ...(index === 0 ? { method: 'bat', installer: 'install.bat', version: '1.0.8' } : {}),
})) }

test('one edit covers both ASIs and both DLLs and inherits matching legacy annotations', () => {
  const rows = paths.map(path => file(path, wardrobe, recorded.version, { link: recorded }))
  const [group] = projectCards(rows, { rules, report: setupRecord })
  assert.equal(group.details.saved, false)
  assert.equal(group.details.version, 'v1.0.8')
  assert.equal(group.details.method, 'bat')
  assert.equal(group.details.installer, 'install.bat')
  assert.deepEqual(group.details.files, paths.map(path => ({ path, sha256: 'digest' })))
  assert(matchesQuery(group, 'install.bat'))
})

test('an installed setup record works without per-file edits, even if a staged release contains other installers', () => {
  const rows = paths.map(path => file(path))
  const staged = { key: 'pkg', project: wardrobe, packages: [{ version: '1.1', method: 'mixed' }] }
  const [group] = projectCards([...rows, staged], { rules, report: setupRecord })
  assert.equal(group.version, '1.0.8')
  assert.equal(group.details.method, 'bat')
  assert.equal(group.details.files.length, 4)
  assert.equal(group.status, 'detected')
  assert.equal(group.details.installer, 'install.bat')
  assert(rows.every(c => !c.item.link))
})

test('a shared edit takes precedence across Manage and Discover, including renames and clearing an uncertain version', () => {
  for (const version of ['1.0.9', null]) {
    const project_link = { url: primary, version, method: 'exe', installer_url: installer }
    const rows = paths.map(path => file(path, wardrobe, recorded.version, { link: recorded, project_link }))
    const [group] = projectCards(rows, { rules, report: setupRecord })
    assert.equal(group.details.saved, true)
    assert.equal(group.version, version)
    assert.equal(group.details.method, 'exe')
    assert.equal(group.details.installerUrl, installer)
    assert.equal(group.details.installer, undefined)
    const files = rows.map(row => row.item)
    assert.equal(projectVersion(matchProject(primary, files)), version)
    assert.equal(matchProject(wardrobe, files), undefined)
    assert(files.every(f => f.link === recorded))
  }
})

test('mismatched installer evidence and conflicting file methods do not silently become project defaults', () => {
  const rows = [file(paths[0], wardrobe, '1', { sha256: 'other', link: { ...recorded, method: 'manual' } }),
    file(paths[1], wardrobe, '2', { link: recorded })]
  const [group] = projectCards(rows, { report: setupRecord })
  assert.equal(group.details.installer, undefined)
  assert.equal(group.details.method, 'mixed')
  assert.equal(group.details.version, null)
  assert(group.mixed)
})

test('changed legacy links require fresh matching installer evidence and explicit project review', () => {
  const rows = paths.map(path => file(path, wardrobe, null, { changed: true, link: { ...recorded, version: null, method: 'exe' } }))
  assert.equal(projectCards(rows, { rules }).length, 4)
  const [group] = projectCards(rows, { rules, report: setupRecord })
  assert.equal(group.status, 'changed')
  assert.equal(group.details.changed, true)
  assert.equal(group.details.files.length, 4)
  assert.equal(group.details.method, 'bat')
  assert.equal(matchProject(wardrobe, rows.map(c => c.item)), undefined)
  const unrelated = { ...setupRecord, bundle_files: setupRecord.bundle_files.map(f => ({ ...f, project: primary })) }
  assert.equal(projectCards(rows, { rules, report: unrelated }).length, 4)
})

test('the UiKit file version never replaces the Wardrobe Studio project version', () => {
  const rows = paths.map(path => file(path, wardrobe, recorded.version, { link: recorded, evidence: 'recorded' }))
  const ui = { path: paths[3], id: 'uikit', version: '1.1.2', project: null }
  const [group] = projectCards(rows, { rules, report: { ...setupRecord, components: [ui] } })
  assert.equal(group.version, 'v1.0.8')
  assert.equal(group.mixed, false)
  assert.equal(group.members[3].reported, '1.1.2')
  assert.equal(group.status, 'linked')
})
