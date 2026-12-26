import test from 'node:test'
import assert from 'node:assert/strict'
import { addedProjects, installedMatch, isNewerRelease, matchStatus } from '../src/manage.ts'

const mod = { url: 'https://git.gtahub.st/seven/homestead', version: 'v0.2.0-rc.23' }
const file = { installed_version: '0.2.0-rc.21', candidates: [mod], link: null, changed: false }

test('Discover distinguishes an installed file from an archive, a suggestion or a replaced link', () => {
  const catalog = { entry: { homepage: mod.url + '/' } }
  const detected = { ...file, sha256: 'bytes', evidence: 'manifest', candidates: [{ ...mod, reason: 'manifest' }] }
  assert.equal(installedMatch(catalog, []), undefined)
  assert.equal(installedMatch(catalog, [detected])?.installed_version, '0.2.0-rc.21')
  assert.equal(installedMatch(catalog, [{ ...detected, evidence: null }]), undefined)
  assert.equal(installedMatch(catalog, [{ ...detected, changed: true }]), undefined)
  assert.equal(installedMatch(catalog, [{ ...detected, link: { url: 'https://github.com/another/homestead' } }]), undefined)
  const verified = { ...detected, evidence: 'hash', candidates: [{ ...mod, reason: 'hash' }] }
  assert.equal(installedMatch(catalog, [verified]), verified)
  const both = { ...verified, evidence: 'manifest' }
  assert.equal(installedMatch(catalog, [both]), both)
  assert.equal(installedMatch(catalog, [{ ...verified, candidates: [...verified.candidates, {url:'https://github.com/seven/homestead', reason:'hash'}] }]), undefined)
})

test('an unconfirmed match is a suggestion even when a newer release exists', () => {
  assert.equal(matchStatus(file).status, 'suggested')
  const linked = { ...file, link: { url: mod.url } }
  assert.equal(matchStatus(linked).status, 'update')
  assert.equal(matchStatus({ ...linked, changed: true }).status, 'changed')
  assert.equal(matchStatus({ ...linked, installed_version: null }).status, 'linked')
  assert.equal(matchStatus(linked, 'v0.2.0-rc.21').status, 'linked')
})

test('a different repo with the same name cannot supply the linked release', () => {
  const other = { url: 'https://github.com/example/homestead' }
  const ambiguous = matchStatus({ ...file, candidates: [mod, other] })
  assert.equal(ambiguous.project, undefined)
  assert.equal(ambiguous.latest, null)
  const chosen = matchStatus({ ...file, link: other })
  assert.equal(chosen.project, other.url)
  assert.equal(chosen.latest, null)
})

test('compare numbered mod versions, never installer or arbitrary tags', () => {
  assert.ok(isNewerRelease('v0.2.0', '0.2.0-rc.23'))
  assert.ok(isNewerRelease('2.1-rc.10', 'v2.1-rc.9'))
  assert.ok(!isNewerRelease('v2.1-rc.1', '2.1'))
  assert.ok(!isNewerRelease('app-v1.1.0', '0.2.0-rc.21'))
  assert.ok(!isNewerRelease('nightly', '1.0'))
  assert.ok(!isNewerRelease('v1.0.0', '1.0'))
})

test('added projects work without a release and can be filtered by owner, project or host', () => {
  const github = 'https://github.com/seven/Homestead'
  const sources = [
    { kind: 'github', project: github + '.git', enabled: true },
    { kind: 'gitea', project: mod.url + '/releases', enabled: true },
  ]
  const urls = query => addedProjects(sources, [], query).map(p => p.url)
  assert.equal(urls('homestead').length, 2)
  assert.deepEqual(urls(' SeVen   gTa HUB '), [mod.url])
  assert.deepEqual(urls('GITHUB.com/seven'), [github])
  assert.deepEqual(urls('other'), [])
})

test('duplicate roots are merged and disabled sources are marked without changing settings', () => {
  const disabled = Object.freeze({ kind: 'gitea', project: mod.url.toUpperCase(), enabled: false })
  const enabled = Object.freeze({ kind: 'gitea', project: mod.url, enabled: true })
  assert.equal(addedProjects([disabled], [])[0].enabled, false)
  for (const sources of [[disabled, enabled], [enabled, disabled]]) {
    assert.deepEqual(addedProjects(sources, []), [
      { url: mod.url, provider: 'GTA Hub', owner: 'seven', name: 'homestead', enabled: true },
    ])
  }
})

test('only projects in saved, enabled custom registries are eligible from the cached catalog', () => {
  const registry = { id: 'saved', kind: 'registry_signed', enabled: true, detail: 'https://example.org/index.json' }
  const entry = (source_id, homepage) => ({ source_id, entry: { homepage } })
  const mods = [entry('saved', mod.url), entry('saved', mod.url + '/releases/latest'),
    entry('saved', 'https://other.example/file.zip'), entry('removed', 'https://github.com/o/removed'),
    entry('official', 'https://github.com/o/official')]
  assert.deepEqual(addedProjects([registry], mods).map(p => p.url), [mod.url])
  assert.deepEqual(addedProjects([{ ...registry, enabled: false }], mods), [])
  assert.deepEqual(addedProjects([], mods), [])
})

test('the source picker ignores index, credential, asset and non-project URLs', () => {
  const bad = [undefined, 'https://github.com/o/index.json', 'https://user@github.com/o/Mod',
    mod.url + '/releases/download/t/file.zip', 'https://example.org/o/Mod']
  const invalid = bad.map(project => ({ kind: 'github', enabled: true, project, detail: mod.url }))
  assert.deepEqual(addedProjects([...invalid, { kind: 'official', project: mod.url },
    { kind: 'registry', project: mod.url, enabled: true }], []), [])
})
