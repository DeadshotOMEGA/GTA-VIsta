import test from 'node:test'
import assert from 'node:assert/strict'
import { frameworksEn } from '../src/i18n/frameworks.ts'
import { frameworkGraph, localReleases, searchGraph, updateTarget } from '../src/screens/frameworkGraph.ts'

const component = (id, parent = null) => ({ id, name: id, status: 'detected', parent, dependencies: [], provides: [] })
const vise = component('vise')
const bridge = component('vise-vicehook', 'vise')
const ui = component('uikit')
const file = {
  name: 'StashBag.asi', path: '{mods}/StashBag.asi', status: 'loaded',
  dependencies: [
    { id: 'vicehook', provider: bridge.id, status: 'satisfied' },
    { id: 'uikit', provider: ui.id, status: 'satisfied' },
  ],
}
const warning = { id: 'stash_gameinput', severity: 'warning', path: file.path, component: bridge.id, title: 'Controller input unavailable' }

test('a shared dependency uses the actual bridge and preserves both search trails', () => {
  const graph = frameworkGraph({ components: [vise, bridge, ui], mods: [file], issues: [warning, warning] })
  assert.deepEqual(graph.roots, [vise.id, ui.id])
  assert.equal(graph.issues.length, 1)
  assert.equal(graph.nodes.has('vicehook'), false)
  assert.deepEqual(graph.nodes.get(file.path).parents, new Set([bridge.id, ui.id]))
  assert.deepEqual(searchGraph(graph, 'stashbag', 'loaded').visible, new Set([file.path, vise.id, ui.id, bridge.id]))
  assert.deepEqual(searchGraph(graph, 'controller', 'attention').matched, new Set([bridge.id, file.path]))
  assert.equal(searchGraph(graph, 'other', 'all').visible.size, 0)
})

test('cycles and disconnected components are reachable once and searches terminate', () => {
  const a = component('a', 'b')
  const b = component('b', 'a')
  const graph = frameworkGraph({ components: [a, b, ui], mods: [], issues: [] })
  assert.deepEqual(graph.roots, ['uikit', 'a'])
  assert.deepEqual(searchGraph(graph, 'b', 'all').visible, new Set(['b', 'a']))
})

test('a framework file is one Manage target even with mixed-case paths and Windows separators', () => {
  const mod = { ...file, path: '{exe}/plugins/Kerosene.asi' }
  const kerosene = { ...component('kerosene', 'vise'), path: '{EXE}\\plugins\\kerosene.asi' }
  const graph = frameworkGraph({ components: [vise, kerosene], mods: [mod], issues: [] })
  assert.equal(graph.nodes.size, 2)
  assert.equal(graph.nodes.get('kerosene').file, mod.path)
  assert.deepEqual(graph.nodes.get('vise').children, new Set(['kerosene']))
})

test('bridge, Kerosene, and ViceHook actions direct VISE users to the runner bundle', () => {
  const standalone = component('vicehook')
  const trainer = component('kerosene')
  for (const provider of [standalone, trainer, bridge, component('vise-luau')]) {
    assert.equal(updateTarget(provider, [vise, provider]), 'vise')
  }
  assert.equal(updateTarget(standalone, [standalone]), 'vicehook')
  assert.equal(updateTarget(trainer, [trainer, { ...vise, status: 'missing' }]), 'kerosene')
  assert.equal(updateTarget(ui, [ui, vise]), 'uikit')
})

test('uncertain, missing, disabled and optional providers stay distinct in health filters', () => {
  const helper = { ...component('helper'), status: 'disabled' }
  const unknown = { ...file, path: 'mystery', status: 'detected', dependencies: [] }
  const alternate = { ...file, path: 'optional', dependencies: [{ id: 'helper', status: 'missing', optional: true }] }
  const needed = { ...file, path: 'required', dependencies: [{ id: 'helper', status: 'missing', optional: false }] }
  const graph = frameworkGraph({ components: [helper], mods: [unknown, alternate, needed], issues: [] })
  assert.deepEqual([...searchGraph(graph, '', 'disabled').matched], ['helper'])
  assert.deepEqual([...searchGraph(graph, '', 'attention').matched], ['required'])
  assert.deepEqual([...searchGraph(graph, '', 'uncertain').matched], ['mystery'])
})

test('framework issue counts preserve the count substitution', () => {
  const substitutions = messages => Object.fromEntries(Object.entries(messages).map(([key, value]) => [
    key, typeof value === 'string' ? value.match(/{{\w+}}/g) : substitutions(value),
  ]))
  for(const k of ['issueCount_one','issueCount_other'])assert.deepEqual(substitutions(frameworksEn)[k],['{{count}}'])
})

test('a saved release replaces its own download, including on bundled components', () => {
  const saved = { framework: 'vise', version: 'v0.9.1', downloaded: true, staged: false }
  const stage = { ...saved, version: '0.9.1', downloaded: false, staged: true, installers: ['Install-VISE.cmd'] }
  const older = { ...stage, version: 'v0.9.0' }
  const other = { ...stage, framework: 'vicehook' }
  const packages = [older, saved, other, stage]
  const target = updateTarget(bridge, [vise, bridge])
  assert.deepEqual(localReleases(packages, target, saved.version), { rows: [stage, saved, older], hasRelease: true })
  assert.equal(localReleases([saved], 'vise', '0.9.1').hasRelease, true)
  assert.equal(localReleases(packages, 'vise', 'v0.9.2').hasRelease, false)
  assert.equal(localReleases(packages, 'vise', 'v0.9.1-rc.1').hasRelease, false)
  assert.equal(localReleases(packages, 'vise').rows[0], stage)
  assert.equal(localReleases([other, { ...saved, downloaded: false }], 'vise', saved.version).rows.length, 0)
})

test('search finds a standalone ScriptHook plugin and keeps ABI separate from release', () => {
  const host = { ...component('shvi'), abi: '1.12', loaded_files: ['auto_tracker.asi'], version: null }
  const bridge = { ...component('vise-shvi', 'vise'), abi: '1.0–1.14', version: null }
  const graph = frameworkGraph({ components: [vise, bridge, host], mods: [], issues: [] })
  assert.deepEqual([...searchGraph(graph, 'auto_tracker.asi', 'all').matched], ['shvi'])
  assert.deepEqual([...searchGraph(graph, '1.12', 'all').matched], ['shvi'])
  assert.deepEqual([...searchGraph(graph, '1.14', 'all').matched], ['vise-shvi'])
  assert.equal(graph.nodes.get('shvi').item.version, null)
})
