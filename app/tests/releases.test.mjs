import { test } from 'node:test'
import assert from 'node:assert/strict'
import { availableVersions, compareReleases, displayRelease, isUpdate, latestVersion, releaseState } from '../src/releases.ts'

const entry = (...tags) => ({ versions: tags.map(version => ({ version, available: true })) })
const status = (installed, version, current) => releaseState({ installed, version, current }, 'untested', false, false)

test('Homestead separates installer tags and orders release candidate revisions numerically', () => {
  const feed = entry('v0.2.0-rc.9', 'app-v1.1.0', 'v0.2.0-rc.25', 'v0.2.0-rc.21')
  const latest = latestVersion(feed)
  assert.equal(latest.version, 'v0.2.0-rc.25')
  assert.equal(status('0.2.0-rc.21', latest.version), 'update')
  assert.equal(displayRelease(latest.version), '0.2.0-rc.25')
  assert.equal(availableVersions(feed).length, 3)
  assert.equal(feed.versions.length, 4)
  assert.equal(latestVersion(entry('app-v1.1.0')).version, 'app-v1.1.0')
})

test('stable wins over its prereleases and an unavailable tag cannot become the download', () => {
  const feed = entry('v1.0.8-beta.9', '1.0.8-rc.10', 'v1.0.8', '1.0.8-alpha.1', '1.0.8-rc.2', 'v1.1.0')
  feed.versions.at(-1).available = false
  assert.deepEqual(availableVersions(feed).map(row => row.version),
    ['v1.0.8', '1.0.8-rc.10', '1.0.8-rc.2', 'v1.0.8-beta.9', '1.0.8-alpha.1'])
  assert.equal(latestVersion(feed).version, 'v1.0.8')
  assert.equal(status('v1.0.8', '1.0.8-rc.10'), 'ahead')
  assert.equal(status('v1.0.8-rc.10', '1.0.8'), 'update')
  assert.equal(latestVersion(entry()), undefined)
})

test('the update can be staged before being installed, with no change to the installed version', () => {
  const old = 'v1.6.1'
  const version = 'v1.6.2'
  const staged = { version, status: 'staged' }
  assert.equal(status(old, version, staged), 'updateStaged')
  assert.equal(status(old, version, { version, status: 'downloaded' }), 'updateDownloaded')
  assert.equal(status(old, version, { ...staged, version: old }), 'update')
  assert.equal(status(version, version, staged), 'current')
  assert.equal(status(undefined, version, staged), 'staged')
  assert.equal(status(undefined, version), undefined)
  for (const state of ['update', 'updateDownloaded', 'updateStaged']) assert(isUpdate(state))
})

test('unknown, unparseable and older remote versions never prompt an upgrade', () => {
  assert.equal(status(null, 'v2.0.0'), 'installed')
  assert.equal(status('nightly', 'v2.0.0'), 'compare')
  assert.equal(status('1.1.0', 'app-v2.0.0'), 'compare')
  assert.equal(status('v2.2', 'v2.1'), 'ahead')
  assert.equal(status('v2.2', undefined), 'installed')
  assert.equal(status('1.0', 'v1.0.0+build.1'), 'current')
  assert.equal(compareReleases('2.3.4.11', 'v2.3.4.2'), 9)
  assert.equal(displayRelease('vista-nightly'), 'vista-nightly')
  assert.equal(displayRelease('v1.2.1'), displayRelease('1.2.1'))
})

test('stale, pinned and incompatible releases stay out of Updates', () => {
  const evidence = { version: 'v2.0.0', installed: 'v1.0.0' }
  for (const [fit, pinned, stale, expected] of [
    ['works', false, true, 'cached'], ['works', true, false, 'pinned'],
    ['made_for', false, false, 'checkBuild'], ['impossible', false, false, 'incompatible'],
    ['broken', false, false, 'incompatible'],
  ]) {
    const state = releaseState(evidence, fit, pinned, stale)
    assert.equal(state, expected)
    assert(!isUpdate(state))
  }
  assert.equal(releaseState({ installed: '1.0', version: '1.0' }, 'works', false, true), 'cached')
})
