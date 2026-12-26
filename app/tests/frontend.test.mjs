import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { listLink, modLink, parseLink } from '../src/links.ts'
import { canManageGame, catalogStatus } from '../src/availability.ts'

test('a signed build-only registry opens an empty catalog, even with a broken optional source', () => {
  const catalog = { generated: '2026-12-20T10:10:10Z', mods: [], problems: [], offline: false }
  assert.equal(catalogStatus(catalog), 'verified')
  assert.equal(catalogStatus({ ...catalog, problems: [{ source_id: 'third-party' }] }), 'verified')
  assert.equal(catalogStatus({ ...catalog, offline: true }), 'cached')
  assert.equal(catalogStatus({ ...catalog, offline: true, generated: null }), 'unavailable')
  assert.equal(catalogStatus({ ...catalog, problems: [{ source_id: 'official' }] }), 'unavailable')
})

test('file actions require a valid installed game even when old data is still cached', () => {
  const data = { repair: { roots_missing: false } }
  assert.equal(canManageGame({ isError: false }), false)
  assert.equal(canManageGame({ data: null, isError: false }), false)
  assert.equal(canManageGame({ data, isError: false }), true)
  assert.equal(canManageGame({ data, isError: true }), false)
  assert.equal(canManageGame({ data: { repair: { roots_missing: true } }, isError: false }), false)
})

test('links round trip to a mod detail or list preview', () => {
  const text = 'GTAVISTA-LIST:A_1bC-D9'
  assert.deepEqual(parseLink(modLink('coast-2')), { kind: 'mod', id: 'coast-2' })
  assert.deepEqual(parseLink(listLink(text)), { kind: 'list', text })
  assert.equal(listLink(text), 'gtavista://list/A_1bC-D9')
})

test('malformed, automatic install and legacy links are ignored', () => {
  for (const value of ['aviary://mod/a', 'gtavista://install/mod', 'gtavista://list/AVIARY-LIST:abcd1234',
    'gtavista://mod/%', 'gtavista://mod/a%2Fb', 'gtavista://mod/../other', 'gtavista://list/' + 'a'.repeat(20_000)]) {
    assert.equal(parseLink(value), null)
  }
})

test('English is fixed independently of the OS and legacy profile', () => {
  const init=readFileSync(new URL('../src/i18n/index.ts',import.meta.url),'utf8')
  assert.match(init,/supportedLngs: \['en'\]/)
  assert.doesNotMatch(init,/navigator.language|nl.json/)
  const installer=JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json',import.meta.url),'utf8'))
  assert.deepEqual(installer.bundle.windows.nsis.languages,['English'])
})
