import test from 'node:test'
import assert from 'node:assert/strict'
import { application, pluginChecks, suggestion } from '../src/portable.ts'
import { sortLibrary } from '../src/library.ts'
const project = 'https://github.com/Matotoru/LootGoblinTracker'
const app = {
  project,
  method: 'portable_plugins',
  games: { new: false },
  status: 'running',
  bundle: {
    'plugin/auto_tracker.asi': 'abc',
    'scripts/auto_tracker.luau': 'def',
    'plugin/ScriptHookVI.dll': 'aaa',
  },
}
const files = [
  { name: 'auto_tracker.asi', loader: 'vise', eligible: true, sha256: 'abc' },
  { name: 'auto_tracker.asi', loader: 'shvi', eligible: true, sha256: 'old' },
  { name: 'auto_tracker.luau', loader: 'vise', eligible: true, sha256: 'def' },
  { name: 'ScriptHookVI.dll', loader: 'native', eligible: true, sha256: 'aaa' },
]
const snapshot = { files, warnings: [], roots: {} }
test('Portable suggestion excludes ambiguous installer combinations', () => {
  assert.equal(suggestion(project), 'portable_plugins')
  const guess = (...installers) => suggestion('other', { inspection: { installers, payloads: [] } })
  assert.equal(guess('Tool.exe'), 'portable')
  assert.equal(guess('Setup.exe'), 'exe')
  assert.equal(guess('Setup.exe', 'run.cmd'), 'choose')
  assert.equal(guess('Install.ps1'), 'ps1')
  assert.equal(guess('Install.cmd'), 'batch')
  assert.equal(guess(), 'auto')
})
test('App status cannot mask an older nested plugin, companion or runtime', () => {
  assert.equal(application([app], project.toLowerCase()), app)
  assert.equal(pluginChecks(app, snapshot, 'old').length, 0)
  assert.deepEqual(
    pluginChecks(app, snapshot, 'new').map((c) => c.state),
    ['different', 'match', 'match'],
  )
  const good = structuredClone(snapshot)
  good.files[1].sha256 = 'abc'
  assert.equal(pluginChecks(app, good, 'new')[0].state, 'match')
  good.files[1].eligible = false
  assert.equal(pluginChecks(app, good, 'new')[0].state, 'inactive')
  good.files.splice(1, 1)
  assert.equal(pluginChecks(app, good, 'new')[0].state, 'missing')
  good.warnings.push('incomplete')
  assert.equal(pluginChecks(app, good, 'new')[0].state, 'unknown')
})
test('Bridge and native runtime expectations are distinct', () => {
  const rows = pluginChecks(app, { ...snapshot, roots: { bridge: true } }, 'new')
  assert.ok(rows.some((r) => r.name === 'lootgoblinscripthookvi.asi'))
  assert.ok(!rows.some((r) => r.name === 'scripthookvi.dll'))
})
test('Author sorting respects PortWatch and portable installation types', () => {
  const rows = ['Z', 'M'].map((author, i) => ({
    mod: { key: author, entry: { author } },
    name: author,
    release: { download: { method: i ? 'portable_plugins' : 'portable' } },
  }))
  rows[0].author = 'A'
  for (const key of ['author', 'method']) assert.equal(sortLibrary(rows, key, 'en', new Map())[0].name, 'Z')
})
