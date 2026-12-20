// Stage the NSIS bundle and checksum locally. Nothing is uploaded.
import { createHash } from 'node:crypto'
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('../', import.meta.url))
const { version } = JSON.parse(readFileSync(join(root, 'app/package.json'), 'utf8'))
if (!/^\d+\.\d+\.\d+-preview\.\d+$/.test(version)) throw new Error('Expected a preview version')
const rust = readFileSync(join(root, 'Cargo.toml'), 'utf8').split(/\r?\n/)
if (!rust.includes('version = "' + version + '"')) throw new Error('Rust and frontend versions differ')

const target = process.env.CARGO_TARGET_DIR ? resolve(process.env.CARGO_TARGET_DIR) : join(root, 'target')
const source = join(target, 'release/bundle/nsis', 'GTA VIsta_' + version + '_x64-setup.exe')
const filename = 'GTA-VIsta_' + version + '_x64-setup.exe'
const dist = join(root, 'dist')
const output = join(dist, filename)
const sha256 = (path) => createHash('sha256').update(readFileSync(path)).digest('hex')
const digest = sha256(source)
mkdirSync(dist, { recursive: true })
copyFileSync(source, output)
if (sha256(output) !== digest) throw new Error('Installer copy failed verification')
writeFileSync(output + '.sha256', digest + '  ' + filename + '\n')
console.log(output, '\nSHA-256', digest)
