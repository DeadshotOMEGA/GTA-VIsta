import test from 'node:test'
import assert from 'node:assert/strict'
import { formatTime, initialDraft, installerMethod, normalizeDraft, recordsFor } from '../src/hooks/installationView.ts'

const project = 'https://github.com/SirReborn/wardrobe-studio'
const fallback = 'https://git.gtahub.st/SirReborn/wardrobe-studio'

test('tracking prioritizes staged installer and package version over the previous version', () => {
  const pkg = { name: 'Wardrobe Studio', id: 'wardrobe', version: 'v1.1.0', project,
    inspection: { installers: ['setup/Install.BAT'], preferred: 'setup/Install.BAT' } }
  assert.deepEqual(initialDraft({ pkg, version: 'v1.0.0' }), {
    name: pkg.name, project, version: pkg.version, method: 'bat', installer: 'setup/Install.BAT', package_id: pkg.id,
  })
  assert.equal(initialDraft({ pkg: { ...pkg, inspection: { installers: ['a.cmd', 'b.bat'] } } }).method, 'unknown')
  assert.equal(initialDraft({ pkg: { ...pkg, inspection: { installers: [] } } }).method, 'manual')
  assert.deepEqual(['BAT','CMD','EXE','MSI','PS1','py'].map(ext => installerMethod('deploy.' + ext)),
    ['bat','cmd','exe','msi','ps1','script'])
})

test('manual drafts store a repository root, preserve unknowns, and omit unrelated record fields', () => {
  const draft = initialDraft({ name: ' Test ', project: fallback + '/releases/tag/1.0' })
  assert.deepEqual(normalizeDraft({ ...draft, installer: '  ', version: ' ', id: 'unused' }), {
    name: 'Test', project: fallback, method: 'manual', installer: null, package_id: null, version: null,
  })
})

test('installation details match aliases, exact shared files and move origins, never display names or suffixes', () => {
  const aliases = [{ primary_url: project, fallback_url: fallback, installer_url: project + '-installer' }]
  const rows = [
    { name: 'Wardrobe Studio', project, files: [{ path: '{mods}/UiKit.dll' }] },
    { name: 'Wardrobe Studio', project: null, files: [{ from: '{mods}/A.asi', path: '{exe}/plugins/A.asi' }] },
  ]
  assert.deepEqual(recordsFor(rows, {}, aliases), rows)
  assert.deepEqual(recordsFor(rows, { name: rows[0].name }), [])
  assert.deepEqual(recordsFor(rows, { project: fallback.toLowerCase() }, aliases), [rows[0]])
  assert.deepEqual(recordsFor(rows, { project: project + '-installer' }, aliases), [])
  assert.deepEqual(recordsFor(rows, { path: 'UiKit.dll' }), [])
  assert.deepEqual(recordsFor(rows, { path: '{mods}\\uikit.dll' }), [rows[0]])
  assert.deepEqual(recordsFor(rows, { path: '{mods}/a.asi' }), [rows[1]])
  assert.deepEqual(recordsFor(rows, { path: '{exe}/plugins/A.asi' }), [rows[1]])
})

test('installation wall times keep their clock reading when the installer recorded no offset', () => {
  assert.match(formatTime('2026-11-02T15:06:08', 'nl', 'zone?'), /15:06 · zone\?$/)
  assert.doesNotMatch(formatTime('2026-11-02T15:06:08-05:00', 'nl', 'zone?'), /zone\?/)
  assert.equal(formatTime('unknown', 'en', 'zone?'), 'unknown')
})
