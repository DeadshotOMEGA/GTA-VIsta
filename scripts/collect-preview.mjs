// Stage the NSIS installer and a self-contained portable folder as a ZIP.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, lstatSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { basename, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { verifyRuntime } from './prepare-diagnostics.mjs'

const root = fileURLToPath(new URL('../', import.meta.url))
const { version } = JSON.parse(readFileSync(join(root, 'app/package.json'), 'utf8'))
if (!/^\d+\.\d+\.\d+(?:-preview\.\d+)?$/.test(version)) throw new Error('Expected a release or preview version')
if (process.env.GITHUB_REF_TYPE === 'tag' && process.env.GITHUB_REF_NAME !== 'v' + version) {
  throw new Error('Git tag must match the app version')
}
const rust = readFileSync(join(root, 'Cargo.toml'), 'utf8').split(/\r?\n/)
if (!rust.includes('version = "' + version + '"')) throw new Error('Rust and frontend versions differ')

const target = process.env.CARGO_TARGET_DIR ? resolve(process.env.CARGO_TARGET_DIR) : join(root, 'target')
const release = join(target, 'release')
const source = join(release, 'bundle/nsis', 'GTA VIsta_' + version + '_x64-setup.exe')
const stem = 'GTA-VIsta_' + version + '_x64'
const dist = join(root, 'dist')
const setup = join(dist, stem + '-setup.exe')
const portable = join(dist, stem + '-portable.zip')
const digest = (path) => createHash('sha256').update(readFileSync(path)).digest('hex')
function checksum(path) {
  const sha256 = digest(path)
  writeFileSync(path + '.sha256', sha256 + '  ' + basename(path) + '\n')
  console.log(path, '\nSHA-256', sha256)
}

const names = verifyRuntime(join(release, 'diagnostics'))
const files = ['gtavista.exe', 'LICENSE.txt', 'THIRD-PARTY-NOTICES.txt', ...names.map(name => 'diagnostics/' + name)]
for (const file of files) {
  if (!lstatSync(join(release, file)).isFile()) throw new Error('Bad portable input ' + file)
}
mkdirSync(dist, { recursive: true })
copyFileSync(source, setup)
if (digest(setup) !== digest(source)) throw new Error('Installer copy failed verification')
checksum(setup)

const tar = (...args) => execFileSync('tar.exe', args, {
  cwd: release, windowsHide: true, maxBuffer: 64 * 1024 * 1024,
})
tar('-acf', portable, ...files)
for (const file of files) {
  if (!tar('-xOf', portable, file).equals(readFileSync(join(release, file)))) {
    throw new Error('Portable ZIP verification failed for ' + file)
  }
}
checksum(portable)
