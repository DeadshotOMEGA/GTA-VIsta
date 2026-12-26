import assert from 'node:assert/strict'
import test from 'node:test'
import { stageSize, stageSummary, stagedPackage } from '../src/staging.ts'

test('large staging sizes keep the threshold visible and use localized MiB units', () => {
  assert.equal(stageSize(250 * 1024 * 1024, 'en'), '250.0 MiB')
  assert.equal(stageSize(250 * 1024 * 1024 + 1, 'en'), '250.1 MiB')
  assert.equal(stageSize(291_000_804, 'en'), '277.6 MiB')
  assert.equal(stageSize(291_000_804, 'nl'), '277,6 MiB')
})

const scan = { installers: [], preferred: null, payloads: [], incomplete: false }

test('staged install clues preserve filenames, handle ambiguity and never promote incomplete scans', () => {
  const pkg = { ...scan, installers: ['Pack/Install-VISE.cmd', 'Pack/setup/tools.exe'], preferred: 'Pack/Install-VISE.cmd' }
  assert.deepEqual(stageSummary(pkg), { kind: 'installer', detail: 'Install-VISE.cmd' })
  assert.equal(stageSummary({ ...pkg, preferred: null }).kind, 'review')
  assert.equal(stageSummary({ ...pkg, incomplete: true }).kind, 'partial')
  assert.equal(stageSummary(scan).kind, 'unknown')
})

test('standalone files and nested mod folders are described without guessing game destinations', () => {
  const pkg = { ...scan, payloads: ['HudMeters.asi', 'Pack/mods/Helper.DLL', 'Pack/plugins/Meter.asi', 'Pack/Scripts/test.luau', 'sub/tools/test.asi'] }
  assert.deepEqual(stageSummary(pkg), { kind: 'manual', detail: 'ASI · DLL · LUAU',
    folders: ['root', 'mods', 'plugins', 'scripts', 'nested'] })
})

test('show the selected asset first and keep older staging separate from a newer download', () => {
  const newest = { version: '1.2', status: 'staged', url: 'new' }
  const archive = { ...newest, status: 'downloaded' }
  const older = { version: '1.1', status: 'staged', url: 'old' }
  const other = { ...newest, url: 'replaced' }
  assert.equal(stagedPackage([older, newest], newest, '1.2', true), newest)
  assert.equal(stagedPackage([other, older], archive, '1.2', false), older)
  assert.equal(stagedPackage([other, older], archive, '1.2', true), undefined)
  assert.equal(stagedPackage([other], undefined, '1.2', false), undefined)
})
