import assert from 'node:assert/strict'
import test from 'node:test'
import { notesBetween, migrationMatch, preferredBranch, supplier, unresolved } from '../src/details.ts'
import { releaseAction } from '../src/library.ts'
import { initialDraft } from '../src/hooks/installationView.ts'

test('compare the installed version to the selected release, including a downgrade or unknown version', () => {
  assert.deepEqual(
    [undefined, null, 'nightly', '1.1', 'v1.2', '1.3'].map((v) => releaseAction(v, '1.2')),
    ['install', 'inspect', 'inspect', 'update', 'reinstall', 'downgrade'],
  )
  assert.equal(releaseAction('0.2.0-rc.21', '0.2.0-rc.25'), 'update')
})
test('cumulative history ends at selected, ignores duplicates and avoids guessing order', () => {
  const notes = ['1.0.9', '1.0.7', 'test', '1.0.8', '1.0.6', 'v1.0.7', '1.0.5'].map((version) => ({
    version,
    body: version,
  }))
  const results = (from) => notesBetween(notes, from, '1.0.8').map((n) => n.version)
  assert.deepEqual(results('1.0.5'), ['1.0.8', '1.0.7', '1.0.6'])
  for (const from of [undefined, null, 'test', '1.0.9', '1.0.8']) assert.deepEqual(results(from), ['1.0.8'])
})
test('author conditions differ by release and ambiguous starting versions stay unselected', () => {
  assert.ok(migrationMatch('Updating from 1.2.5 or older?', '1.1'))
  assert.ok(!migrationMatch('Updating from 1.2.5 or older?', '1.9.7'))
  assert.ok(migrationMatch('Updating from 1.9.7 or older?', 'v1.9.7'))
  assert.ok(migrationMatch('From 2.0 or 2.1?', '2.1'))
  assert.ok(!migrationMatch('Update from 2.0', null))
  assert.ok(!migrationMatch('Coming from an older version', '2.0'))
  assert.equal(preferredBranch(['Linux', 'Windows', 'Under VODKA'], 'vodka', ''), 'Under VODKA')
  assert.equal(
    preferredBranch(['First launch with Full', 'First launch with Lite'], '', 'Tracker-Lite.zip'),
    'First launch with Lite',
  )
  assert.equal(preferredBranch(['By hand', 'Easy way'], '', 'unknown'), '')
})
test('shared component versions come from framework evidence, never the mod version', () => {
  const dep = { id: 'uikit', min: '1.1.0', status: 'missing' }
  const rules = { frameworks: [{ id: 'uikit', files: ['UiKit.dll'] }] }
  const file = { file: 'mods/uikit.dll', digest: 'verified', version: '1.1.2', managed: true }
  const pkg = { components: [file], incomplete: false }
  const report = {
    components: [{ id: 'uikit', version: '1.1.4' }],
    mods: [{ name: 'Other project', dependencies: [dep] }],
  }
  const seen = supplier(dep, pkg, report, rules)
  assert.ok(seen.downgrade && seen.provides)
  assert.deepEqual(seen.users, ['Other project'])
  const blocked = (pack, extra = {}) => unresolved([{ ...dep, ...extra }], pack, report, rules)
  assert.ok(!blocked(pkg))
  assert.ok(blocked(pkg, { min: '1.1.3' }))
  assert.ok(blocked(pkg, { status: 'conflict' }))
  assert.ok(!blocked(null, { optional: true }))
  assert.ok(blocked({ ...pkg, incomplete: true }))
  assert.ok(blocked({ components: [file, file] }))
  assert.ok(blocked({ components: [{ ...file, managed: false }] }))
  assert.ok(blocked({ components: [{ ...file, version: null }] }))
})
test('installer ambiguity keeps the selected release and waits for an explicit choice', () => {
  const pkg = {
    version: 'v2',
    id: 'pkg',
    inspection: { installers: ['setup.cmd', 'tool.exe'], preferred: 'setup.cmd' },
  }
  assert.equal(initialDraft({ pkg }).installer, null)
  assert.equal(initialDraft({ pkg, method: 'batch' }).installer, 'setup.cmd')
  assert.equal(initialDraft({ pkg, method: 'exe' }).installer, 'tool.exe')
  assert.equal(initialDraft({ pkg, method: 'manual' }).method, 'manual')
  assert.equal(initialDraft({ pkg }).package_id, pkg.id)
})
