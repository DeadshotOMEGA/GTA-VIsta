import assert from 'node:assert/strict'
import test from 'node:test'
import { discoverStatus, emptyCounts, inventoryState, statusFilters } from '../src/discoverStatus.ts'
import { releaseState } from '../src/releases.ts'

const latest = 'v1.6.2'
const staged = { id: 'stage', version: latest, status: 'staged', downloads: true }
const archive = { id: 'archive', version: latest, status: 'downloaded', downloads: true }

function card({ installed, current, saved = current ? [current] : [], inventory = 'ready', fit = 'works',
  pinned = false, stale = false, version = latest } = {}) {
  const download = { installed, version, current, saved }
  return discoverStatus(download, releaseState(download, fit, pinned, stale), inventory)
}

test('only a completed inventory can confirm that there are no local files', () => {
  assert.equal(inventoryState(['success']), 'ready') // storage only, before choosing a game
  assert.equal(inventoryState(['success', 'pending']), 'checking')
  assert.equal(inventoryState(['success', 'error', 'pending']), 'unavailable')
  assert.deepEqual(card().filters, ['all', 'source'])
  assert.equal(card().status, 'source')
  for (const inventory of ['checking', 'unavailable']) {
    assert.deepEqual(card({ inventory }).filters, ['all'])
    assert.equal(card({ inventory }).status, inventory)
    assert.deepEqual(card({ inventory, installed: null }).filters, ['all', 'installed'])
    assert.deepEqual(card({ inventory, current: staged }).filters, ['all', 'staged'])
  }
})

test('a staged package with its ZIP retained counts only as staged, even after ZIP removal', () => {
  for (const downloads of [true, false]) {
    const current = { ...staged, downloads }
    assert.deepEqual(card({ current }).filters, ['all', 'staged'])
  }
  assert.deepEqual(card({ current: archive }).filters, ['all', 'downloaded'])
  assert.deepEqual(card({ saved: [{ ...archive, downloads: false }] }).filters, ['all', 'source'])
})

test('a staged version takes priority over every download until the mod is installed', () => {
  const older = { ...staged, version: 'v1.0', downloads: false }
  for (const saved of [[archive, older], [older, archive]]) {
    const result = card({ current: archive, saved })
    assert.deepEqual(result.filters, ['all', 'staged'])
    assert.equal(result.status, 'staged')
    assert.equal(result.local[0], older)
    assert.deepEqual(card({ saved }).filters, ['all', 'staged'])
    assert.equal(card({ current: archive, saved, fit: 'broken' }).status, 'incompatible')
  }
})

test('installed mods leave both storage filters even with an unknown version or a pending update', () => {
  for (const current of [staged, archive]) {
    const saved = [archive, staged]
    assert.deepEqual(card({ installed: null, current, saved }).filters, ['all', 'installed'])
    assert.deepEqual(card({ installed: latest, current, saved }).filters, ['all', 'installed', 'current'])
    assert.deepEqual(card({ installed: '1.0', current, saved }).filters, ['all', 'installed', 'updates'])
  }
})

test('installed updates retain their package evidence without inflating filter counts', () => {
  const older = { ...staged, version: 'v1.0' }
  const saved = [older, { ...archive, version: '1.2' }, archive, staged, older]
  const result = card({ installed: '1.6.1', current: staged, saved })
  assert.equal(result.status, 'updateStaged')
  assert.deepEqual(result.filters, ['all', 'installed', 'updates'])
  assert.deepEqual(result.local, [staged, saved[1]])
  const counts = emptyCounts()
  for (const row of [result, card({ installed: latest }), card(), card({ current: staged }), card({ current: archive })]) {
    for (const key of row.filters) counts[key]++
  }
  assert.deepEqual(Object.keys(counts), statusFilters)
  assert.deepEqual(counts, { all: 5, source: 1, downloaded: 1, staged: 1, portable: 0, installed: 2, current: 1, updates: 1, review: 0 })
})

test('an older download or a different asset at the same tag cannot impersonate the latest update', () => {
  for (const version of ['1.5', latest]) {
    const saved = [{ ...archive, version }]
    assert.equal(card({ saved }).status, 'downloaded')
    assert.equal(card({ saved, installed: '1.4' }).status, 'update')
    assert.deepEqual(card({ saved, installed: '1.4' }).filters, ['all', 'installed', 'updates'])
  }
  assert.equal(card({ current: archive, installed: '1.4' }).status, 'updateDownloaded')
})

test('only a confirmed version comparison can put an installation under Current or Updates', () => {
  for (const overrides of [
    { installed: null }, { installed: 'custom' }, { installed: '2.0' },
    { pinned: true }, { stale: true }, { fit: 'impossible' }, { fit: 'broken' }, { fit: 'made_for' },
  ]) {
    assert.deepEqual(card({ installed: '1.0', ...overrides }).filters, ['all', 'installed'])
  }
  assert.deepEqual(card({ installed: '1.6.2' }).filters, ['all', 'installed', 'current'])
  assert.deepEqual(card({ installed: '1.6.1' }).filters, ['all', 'installed', 'updates'])
})

test('portable applications have a dedicated filter at every stage', () => {
  for (const installed of [undefined, null, '1.0.0']) {
    const app = { installed, saved: [], portableApplication: true }
    assert.deepEqual(discoverStatus(app, 'portable', 'ready').filters, ['all', 'portable'])
    assert.equal(discoverStatus(app, 'portable', 'ready').status, 'portable')
  }
  assert.deepEqual(discoverStatus(
    { installed: '1.0.0', saved: [], portableApplication: true }, 'update', 'ready',
  ).filters, ['all', 'portable', 'updates'])
})
