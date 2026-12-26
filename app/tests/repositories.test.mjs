import test from 'node:test'
import assert from 'node:assert/strict'
import { installedMatch, matchStatus, repositoriesFor, repositoryRoot } from '../src/manage.ts'

test('repository links preserve owner and project casing and normalize release pages', () => {
  for (const host of ['github.com', 'git.gtahub.st']) {
    const root = 'https://' + host + '/Owner/Mod.2-beta'
    for (const suffix of ['', '/', '.git', '/releases', '/releases/latest/', '/releases/tag/app-v2', '/releases/tag/release%2F1']) {
      assert.equal(repositoryRoot('  ' + root + suffix + '  '), root)
    }
    assert.equal(repositoryRoot('HTTPS://' + host.toUpperCase() + '/Owner/Mod.2-beta'), root)
  }
})

test('an address must identify exactly one supported project and cannot point at a file', () => {
  const base = 'https://git.gtahub.st/owner/mod'
  for (const input of [
    '', 'http://github.com/owner/mod', 'https://example.com/owner/mod',
    'https://github.com.invalid/owner/mod', 'https://github.com@other.example/owner/mod',
    'https://x:secret@github.com/owner/mod', 'https://git.gtahub.st:9000/owner/mod',
    'https://github.com/owner', 'https://github.com/../repo', 'https://github.com/owner/.git',
    'https://github.com/owner/catalog.json', 'https://github.com/owner/mod%2Fsetup',
    base + '/releases/download/v1/setup.exe', base + '/releases/tag/..',
    base + '/raw/main/index.json', base + '/issues', base + '?access=private', base + '#anchor',
  ]) assert.equal(repositoryRoot(input), null, input)
})

test('opening either side of a fallback pair returns one profile with its exact installer setting', () => {
  const primary = 'https://git.gtahub.st/seven/Homestead'
  const fallback = 'https://github.com/example/homestead'
  const installer = 'https://git.gtahub.st/seven/homestead-installer/releases'
  const profile = { primary_url: primary, fallback_url: fallback, installer_url: installer }
  assert.equal(repositoriesFor([profile], fallback + '/releases'), profile)
  assert.equal(repositoriesFor([profile], primary.toLowerCase() + '.git/'), profile)
  assert.equal(repositoriesFor([profile], installer), undefined)
  const cleared = { ...profile, installer_url: null, fallback_url: null }
  assert.equal(repositoriesFor([cleared], primary)?.installer_url, null)
  assert.equal(repositoriesFor([cleared], fallback), undefined)
  assert.equal(repositoriesFor(undefined, primary), undefined)
})

test('primary release and linked mirror share installed evidence without merging the installer or unrelated names', () => {
  const url = 'https://git.gtahub.st/seven/homestead'
  const backup = 'https://github.com/svnvs/homestead'
  const installer = url + '-installer'
  const links = [{ primary_url: url, fallback_url: backup, installer_url: installer + '/releases' }]
  const mod = { entry: { homepage: url } }
  const file = { sha256: 'abc', link: { url: backup }, installed_version: 'v1', candidates: [
    { url: backup, version: 'v0', reason: 'hash' }, { url, version: 'v2', reason: 'hash' },
  ] }
  assert.equal(matchStatus(file, undefined, links).latest, 'v2')
  assert.equal(matchStatus(file, undefined, links).status, 'update')
  assert.equal(installedMatch(mod, [file], links), file)
  assert.equal(installedMatch(mod, [file]), undefined)
  assert.equal(installedMatch(mod, [{ ...file, changed: true }], links), undefined)
  const hash = { ...file, evidence: 'hash', link: null }
  assert.equal(installedMatch(mod, [hash], links), hash)
  for (const other of [installer, 'https://github.com/another/homestead']) {
    assert.equal(installedMatch(mod, [{ ...file, link: { url: other } }], links), undefined)
    assert.equal(installedMatch(mod, [{ ...hash, candidates: [...hash.candidates, { url: other, reason: 'hash' }] }], links), undefined)
  }
})
