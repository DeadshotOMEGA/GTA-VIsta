import test from 'node:test'
import assert from 'node:assert/strict'
import { displayOverrides, groupStatus, lookup } from '../src/preview22.ts'

const project = 'https://github.com/iMex6K/ExtendedShops'
const entry = { project, repository: 'https://git.gtahub.st/iMex6K/ExtendedShops', name: 'Extended Shops' }
const data = { entries: [entry] }
const mods = [{ key: 'm', entry: { homepage: project, name: 'Original' } }]
test('optional metadata matches only canonical projects and their explicit aliases', () => {
  for (const u of [project.toLowerCase(), project + '/releases', entry.repository]) assert.equal(lookup(data, u), entry)
  assert.equal(lookup(data, project + '-fork'), undefined)
  assert.equal(lookup(data, 'https://github.com/other/ExtendedShops'), undefined)
  assert.equal(lookup(undefined, project), undefined)
})
test('PortWatch never replaces local names or image revisions and unlink reveals original values', () => {
  const saved = { m: { name: 'Custom', image_revision: 'abc' } }
  assert.deepEqual(displayOverrides(mods, saved, data), saved)
  const reset = { m: { name: null, image_revision: 'abc' } }
  assert.deepEqual(displayOverrides(mods, reset, data), { m: { name: 'Extended Shops', image_revision: 'abc' } })
  assert.deepEqual(displayOverrides(mods, reset), reset)
  assert.equal(mods[0].entry.name, 'Original')
  assert.equal(reset.m.name, null)
})
test('recovery distinguishes missing files and partial projects from link-only work', () => {
  const states = (...names) => groupStatus({files: names.map(state => ({state}))})
  assert.equal(states('link', 'present'), 'link')
  assert.equal(states('missing', 'present'), 'partial')
  assert.equal(states('review'), 'review')
  assert.equal(states('ambiguous'), 'ambiguous')
  assert.equal(states('different'), 'different')
})
