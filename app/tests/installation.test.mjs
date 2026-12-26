import test from 'node:test'
import assert from 'node:assert/strict'
import { verifiedFinding } from '../src/installation.ts'

const url = 'https://github.com/studio/project'
const mirror = 'https://git.gtahub.st/author/project'
const links = [{ primary_url: url, fallback_url: mirror, installer_url: 'https://github.com/studio/setup' }]
const file = { path: '{exe}/plugins/project.asi', change: 'present', selected: true, sha256: '123' }
const found = { project: url, confidence: 'verified', version: '1.0.0', files: [file] }
const saved = { ...found, current: 'current', confidence: 'manual', version: 'v1.0.0' }
const report = (findings, history = []) => ({ findings, history, warnings: [] })

test('a confirmed current installation survives finding deduplication and a configured mirror', () => {
  assert.equal(verifiedFinding(report([], [saved]), mirror, links), saved)
  assert.equal(verifiedFinding(report([found], [saved]), url), saved)
  assert.equal(verifiedFinding(report([found]), mirror), undefined)
  assert.equal(verifiedFinding(report([found]), links[0].installer_url, links), undefined)
  assert.equal(verifiedFinding(report([found]), null), undefined)
})

test('Discover avoids stale, ambiguous or supporting-only evidence in release comparisons', () => {
  for (const current of ['superseded', 'changed', 'missing', 'partial', 'unknown'])
    assert.equal(verifiedFinding(report([], [{ ...saved, current }]), url), undefined)
  for (const confidence of ['unconfirmed', 'detected', 'manual'])
    assert.equal(verifiedFinding(report([{ ...found, confidence }]), url), undefined)
  const update = { ...found, version: '1.1.0' }
  assert.equal(verifiedFinding(report([update, found]), url), undefined)
  assert.equal(verifiedFinding(report([update], [saved]), url), update)
})

test('shared components, config files, moves and unselected files cannot establish a mod release', () => {
  for (const patch of [{ shared: true }, { change: 'removed' }, { change: 'moved' }, { selected: false },
    { sha256: null }, { path: '{mods}/settings.ini' }, { path: '{mods}/project.dll.off' }]) {
    const files = [{ ...file, ...patch }]
    assert.equal(verifiedFinding(report([{ ...found, files }], [{ ...saved, files }]), url), undefined)
  }
})
