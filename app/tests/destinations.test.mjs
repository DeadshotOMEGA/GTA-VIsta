import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { destinations } from '../src/destinations.ts'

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
