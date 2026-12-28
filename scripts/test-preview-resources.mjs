// Run after package:windows on Windows x64 with 7-Zip installed.
// Never start the application, installer, game, or any Luau code.
import assert from 'node:assert/strict'
import { execFileSync, spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import {
  mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync,
} from 'node:fs'
import { basename, dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { verifyRuntime } from './prepare-diagnostics.mjs'

const root = fileURLToPath(new URL('../', import.meta.url))
const dist = join(root, 'dist')
const { version } = JSON.parse(readFileSync(join(root, 'app/package.json')))
assert.match(version, /^\d+\.\d+\.\d+(?:-preview\.\d+)?$/)
const stem = 'GTA-VIsta_' + version + '_x64'
const sevenZip = join(process.env.ProgramFiles, '7-Zip', '7z.exe')
const resources = Object.keys(JSON.parse(readFileSync(join(root, 'crates/core/data/diagnostic-hashes.json'))))
resources.push('VISE-LICENSE.txt', 'python/LICENSE.txt')
const files = ['gtavista.exe', 'LICENSE.txt', 'THIRD-PARTY-NOTICES.txt', ...resources.map(name => 'diagnostics/' + name)]
const maxBuffer = 96 * 1024 * 1024
const run = (...args) => execFileSync(sevenZip, args, { windowsHide: true, timeout: 45_000, maxBuffer })

function extract(dir, nsis) {
  const name = stem + (nsis ? '-setup.exe' : '-portable.zip')
  const archive = join(dist, name)
  const digest = createHash('sha256').update(readFileSync(archive)).digest('hex')
  assert.equal(readFileSync(archive + '.sha256', 'utf8').trim(), digest + '  ' + name)
  run('t', archive)
  const layout = []
  const expected = new Set(files)
  for (const record of run('l', '-slt', '-ba', archive).toString().trim().split(/\r?\n\r?\n/)) {
    const raw = record.match(/^Path = (.+)/m)?.[1]
    assert(raw, 'Invalid 7-Zip listing')
    const file = raw.replaceAll('\\', '/')
    if (nsis && (file === 'uninstall.exe' || file.startsWith('$PLUGINSDIR/') || file.startsWith('$TEMP/'))) continue
    assert(expected.delete(file), 'Unexpected or duplicate resource ' + file)
    const size = record.match(/^Size = (\d+)/m)?.[1]
    layout.push({ file, raw, size })
  }
  assert.deepEqual([...expected], [], 'Incomplete payload in ' + name)
  // Extract selected files to stdout in archive order. Only exact allowlisted paths
  // are created, always as new regular files, irrespective of archive link metadata.
  const bytes = run('x', '-so', '-spd', archive, ...layout.map(entry => entry.raw))
  let offset = 0
  for (const entry of layout) {
    // 7-Zip sometimes omits the final size in solid NSIS streams.
    const { file } = entry
    const size = !entry.size && nsis && entry === layout.at(-1) ? bytes.length - offset : Number(entry.size)
    assert(size > 0 && size <= maxBuffer, 'Invalid size for ' + file)
    const output = join(dir, file)
    mkdirSync(dirname(output), { recursive: true })
    writeFileSync(output, bytes.subarray(offset, offset + size), { flag: 'wx' })
    offset += size
  }
  assert.equal(offset, bytes.length)
  verifyRuntime(join(dir, 'diagnostics'))
  assert(readFileSync(join(dir, 'LICENSE.txt')).equals(readFileSync(join(root, 'LICENSE'))))
  assert(readFileSync(join(dir, 'THIRD-PARTY-NOTICES.txt')).equals(readFileSync(join(root, 'THIRD-PARTY-NOTICES.txt'))))
  console.log(name, digest, 'verified', layout.length, 'application files')
  return readFileSync(join(dir, 'gtavista.exe'))
}

function smoke(dir) {
  const runtime = join(dir, 'diagnostics')
  const runner = join(dir, 'Empty test runner')
  const scripts = join(runner, 'scripts')
  mkdirSync(scripts, { recursive: true })
  const win = process.env.SystemRoot
  const env = {
    SystemRoot: win, WINDIR: win, PATH: join(win, 'System32'),
    USERPROFILE: dir, APPDATA: dir, LOCALAPPDATA: dir, TEMP: dir, TMP: dir,
  }
  function python(status, ...args) {
    const p = spawnSync(join(runtime, 'python/python.exe'), ['-I', '-S', '-B', '-X', 'utf8', ...args], {
      cwd: runner, windowsHide: true, env, encoding: 'utf8', timeout: 15_000, maxBuffer: 8 * 1024 * 1024,
    })
    if (p.error) throw p.error
    assert.equal(p.status, status, p.stderr || p.stdout.slice(0, 256))
    return p.stdout
  }
  assert.equal(python(0, '--version').trim(), 'Python 3.14.11')
  // Expected errors are a valid report when the test directory has no game.
  const result = JSON.parse(python(1, join(runtime, 'tools/vise-manage.py'),
    'doctor', '--target', runner, '--platform', 'windows', '--json'))
  assert.equal(result.schema, 'vise.doctor.v1')
  assert.equal(result.redirected, false)
  assert.equal(resolve(result.target), runner)
  assert(result.summary.errors > 0)
  const example = join(scripts, 'test script.luau')
  for (const tag of ['0.9.0', '0.9.1']) {
    const validate = status => JSON.parse(python(status, join(runtime, tag, 'tools/validate-luau-scripts.py'),
      '--natives', join(runtime, 'profiles/natives.1.0.2.1.json'),
      '--patches', join(runtime, 'tools/ragetools-pr-patches.json'), '--json', '--', example))
    writeFileSync(example, 'local name = "ENTITY::DOES_ENTITY_EXIST"\n')
    const good = validate(0)
    assert.equal(good.schema, 'vise.luau-validator.v1')
    assert.equal(good.build, '1.0.2.1')
    assert.equal(good.passed, true)
    assert.equal(good.summary.files_scanned, 1)
    assert.equal(good.summary.native_names_checked, 1)
    // Positive control. The validator silently skips API checking without SDK definitions.
    writeFileSync(example, 'vise.unknown_example_api()\n')
    const bad = validate(1)
    assert.equal(bad.passed, false)
    assert.equal(bad.diagnostics[0].rule, 'unknown-vise-api')
  }
  console.log(basename(dir) + ' passed offline Doctor, native map and SDK checks with private Python.')
}

const target = realpathSync(join(root, 'target'))
const tmp = mkdtempSync(join(target, 'VIsta resource test '))
try {
  const portable = join(tmp, 'Portable')
  const installer = join(tmp, 'NSIS')
  const exe = extract(portable, false)
  const embedded = extract(installer, true)
  assert(exe.includes(Buffer.from(version, 'utf16le')), 'Wrong Windows product version')
  const marker = exe.indexOf('__TAURI_BUNDLE_TYPE_VAR_UNK')
  assert(marker >= 0, 'Missing Tauri bundle marker')
  Buffer.from('__TAURI_BUNDLE_TYPE_VAR_NSS').copy(exe, marker)
  assert(embedded.equals(exe), 'Installer and portable executables differ beyond the Tauri marker')
  smoke(portable)
  smoke(installer)
} finally {
  const path = realpathSync(tmp)
  assert(dirname(path) === target && path === tmp && basename(path).startsWith('VIsta resource test '))
  rmSync(path, { recursive: true, maxRetries: 3 })
}
