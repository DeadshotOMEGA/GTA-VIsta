import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { destinations, readyFolders } from '../src/destinations.ts'

const rules = JSON.parse(readFileSync(new URL('../../crates/core/data/frameworks/index.json', import.meta.url))).framework_rules
const loot = 'https://github.com/Matotoru/LootGoblinTracker'
const roots = {
  mods: 'D:\\Redirected', plugins: 'D:\\Game\\CustomPlugins', scripts: 'D:\\Game\\Lua',
  native_enabled: true, vise: true, vicehook: true, vise_vicehook: true, luau: true, shvi: true, bridge: false,
}
const runtime = { eligible: true, name: 'ScriptHookVI.dll', location: 'E:\\Extras\\ScriptHookVI.dll' }
const staged = (payloads, extra) => ({ payloads, preferred: null, installers: [], incomplete: false, ...extra })
const suggest = (scan, project, changes, files = [], runner = 'vodka') =>
  destinations(scan, project, { roots: { ...roots, ...changes }, files }, rules, runner)

test('Guide uses redirected roots, preserves disabled loader warnings and excludes helper folders', () => {
  const result = suggest(staged(['Simple.dll', 'mods/Pack.dll', 'scripts/Start.luau', 'scripts/lib/helper.luau',
    'Plugin/Examples/scripts/Test.luau', 'plugins/demo.asi', 'UiKit.dll', 'Unknown.asi']), null, { luau: false })
  assert.deepEqual(result.map(r => r.path), [roots.mods, roots.mods, roots.scripts, undefined, undefined, roots.plugins, undefined, undefined])
  assert.equal(result[2].inactive, true)
  assert.equal(result[0].inactive, false)
})

test('Reviewed ViceHook destinations require an active VISE bridge and explain mismatched author layout', () => {
  for (const [slug, asi] of [['glove-compartment', 'Gloves.asi'], ['Too-Much-Baggage', 'StashBag.asi']]) {
    const repo = 'https://github.com/sjackp/' + slug
    const file = 'release/mods/' + asi
    assert.deepEqual(suggest(staged([file]), repo), [{ file, path: roots.plugins, reason: 'vicehook', inactive: false, mismatch: true }])
    assert.equal(suggest(staged([file]), repo, { vise_vicehook: false })[0].reason, 'check')
    assert.equal(suggest(staged([file]), null)[0].reason, 'check')
  }
})

test('Existing ScriptHookVI location takes priority over default native path, competing hosts require review', () => {
  const scan = staged(['mods/ScriptHookVI.dll', 'auto_tracker.asi', 'auto_tracker.luau'])
  assert.deepEqual(suggest(scan, loot, {}, [runtime]).map(t => t.path), ['E:\\Extras', 'E:\\Extras\\shvi\\plugins', roots.scripts])
  assert.deepEqual(suggest(scan, loot, {}, [{ ...runtime, eligible: false }]).map(t => t.path),
    [roots.mods, roots.mods + '\\shvi\\plugins', roots.scripts])
  assert.deepEqual(suggest(scan, loot, {}, [runtime, { ...runtime, location: 'E:\\Other\\ScriptHookVI.dll' }]).map(t => t.reason),
    ['check', 'check', 'script'])
  assert.deepEqual(suggest(scan, loot, { bridge: true }, [], 'victory').map(t => t.path),
    [undefined, roots.plugins + '\\shvi\\plugins', roots.scripts])
})

test('Inspected interfaces identify plugins even if the package has a generic layout', () => {
  const scan = staged(['A.asi', 'B.asi', 'C.asi'], { interfaces: { 'A.asi': ['vise'], 'B.asi': ['vicehook'], 'C.asi': ['shvi'] } })
  assert.deepEqual(suggest(scan, null, {}, [runtime]).map(t => t.reason), ['vise', 'vicehook', 'shvi'])
  assert.equal(suggest(scan, null)[2].reason, 'check')
})

test('No instructions guessed for ambiguous installers, missing games, incomplete data or managed files', () => {
  const payload = ['plugins/Mod.asi']
  assert.equal(destinations(staged(payload), null)[0].reason, 'select')
  assert.equal(suggest(staged(payload, { incomplete: true }), null)[0].reason, 'check')
  assert.equal(suggest(staged(payload, { installers: ['one.cmd', 'two.bat'] }))[0].reason, 'check')
  assert.equal(suggest(staged(payload, { installers: ['install.cmd'], preferred: 'install.cmd' }))[0].reason, 'managed')
})

const location = {
  runner: 'C:\\Runner',
  values: { mods: 'C:\\Runner\\mods', plugins: 'C:\\Runner\\plugins', scripts: 'C:\\Runner\\scripts' },
  additional: null,
}

function readyPlan(inspection, method = 'manual', installer = null, locations = location) {
  const inventory = { roots: { ...roots, ...locations.values }, files: [] }
  return readyFolders({ inspection, locations, stage_root: 'C:\\Stage',
    record: { package_id: 'demo', method, installer, project: null } }, inventory, rules, 'vodka')
}

test('A wrapped package with loader folders opens its copy root and runner', () => {
  const plan = readyPlan(staged(['Release/mods/Foo/Foo.dll', 'Release/plugins/Bar.asi', 'Release/scripts/Baz.luau'],
    { content_root: 'Release' }))
  assert.deepEqual(plan.automatic, [
    { target: { kind: 'stage', relative: 'Release' }, path: 'C:\\Stage\\Release' },
    { target: { kind: 'runner' }, path: 'C:\\Runner' },
  ])
  assert.equal(plan.needsChoice, false)
})

test('Loose supported payloads open their matching loader folder', () => {
  for (const [file, kind, interfaces] of [
    ['Release/Mod.dll', 'mods', []],
    ['Release/Trainer.asi', 'plugins', ['vise']],
    ['Release/Script.luau', 'scripts', []],
  ]) {
    const plan = readyPlan(staged([file], { content_root: 'Release', interfaces: { [file]: interfaces } }))
    assert.equal(plan.automatic[1].target.kind, kind)
  }
})

test('Selected installers only open their own containing stage folder', () => {
  for (const [method, file] of [['bat', 'Install.bat'], ['exe', 'Setup.exe'], ['msi', 'Setup.msi']]) {
    const installer = 'Release/Installers/' + file
    const plan = readyPlan(staged(['Mods/Mod.dll'], { installers: [installer] }), method, installer)
    assert.deepEqual(plan.automatic.map(folder => folder.target), [{ kind: 'stage', relative: 'Release/Installers' }])
    assert.equal(plan.installer, true)
    assert.equal(plan.needsChoice, false)
  }
})

test('Mixed layouts and redirected folders require an explicit choice where appropriate', () => {
  const mixed = readyPlan(staged(['Mod.dll', 'plugins/Mod.asi']))
  assert.equal(mixed.automatic.length, 1)
  assert.equal(mixed.needsChoice, true)
  assert.deepEqual(mixed.choices.map(folder => folder.target.kind), ['mods', 'plugins'])
  const redirected = { ...location, values: { ...location.values, mods: 'D:\\Custom Mods' } }
  const plan = readyPlan(staged(['mods/Mod.dll', 'plugins/Mod.asi']), 'manual', null, redirected)
  assert.equal(plan.automatic.length, 1)
  assert.equal(plan.needsChoice, true)
  assert.equal(plan.choices[0].path, 'D:\\Custom Mods')
})

test('Incomplete package inspection never opens a destination automatically', () => {
  const plan = readyPlan(staged(['mods/Mod.dll'], { incomplete: true }))
  assert.equal(plan.automatic.length, 1)
  assert.equal(plan.needsChoice, true)
  assert.ok(plan.choices.length > 1)
})

test('Loose and pre-arranged payloads sharing one loader require explicit routing', () => {
  const plan = readyPlan(staged(['Mod.dll', 'mods/Support.dll']))
  assert.deepEqual(plan.automatic.map(folder => folder.target.kind), ['stage'])
  assert.equal(plan.needsChoice, true)
  for (const kind of ['runner', 'mods']) assert.ok(plan.choices.some(folder => folder.target.kind === kind))
})
