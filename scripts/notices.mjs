// Refresh the Windows distribution notices after dependency updates.
import { execFileSync } from 'node:child_process'
import { readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

process.chdir(fileURLToPath(new URL('../', import.meta.url)))
const notices = new Map()
const packages = []
function include(name, dir, license, source) {
  const label = name + ' (' + (license || 'see license file') + ')'
  packages.push(label + '  ' + source)
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (!entry.isFile() || !/^(licen[sc]e|copying|copyright|notice|unlicense)\b/i.test(entry.name)) continue
    const text = readFileSync(join(dir, entry.name), 'utf8').replace(/\r\n/g, '\n').replace(/[ \t]+$/gm, '').trim()
    if (!notices.has(text)) notices.set(text, [])
    notices.get(text).push(name)
  }
}
const cargo = JSON.parse(execFileSync('cargo', [
  'metadata', '--format-version', '1', '--locked', '--filter-platform', 'x86_64-pc-windows-msvc',
], { encoding: 'utf8', maxBuffer: 16 * 1024 * 1024 }))
for (const pkg of cargo.packages) {
  if (!pkg.source) continue
  include(pkg.name + ' ' + pkg.version, dirname(pkg.manifest_path), pkg.license,
    'https://crates.io/crates/' + pkg.name + '/' + pkg.version)
}
for (const [path, pkg] of Object.entries(JSON.parse(readFileSync('app/package-lock.json')).packages)) {
  if (!path || pkg.dev || pkg.optional || path.startsWith('node_modules/@typescript/') || path === 'node_modules/typescript') continue
  const name = path.slice('node_modules/'.length)
  include(name + ' ' + pkg.version, join('app', path), pkg.license, 'https://www.npmjs.com/package/' + name + '/v/' + pkg.version)
}
const output = [
  'GTA VIsta | Third-party notices',
  'Built on aVIary, copyright (c) 2026 CrumbleCode. See LICENSE.txt for the MIT license.',
  'The Windows distribution includes the private Python 3.14.11 embedded runtime. See diagnostics/python/LICENSE.txt and https://www.python.org/downloads/release/python-31411/.',
  'The VISE manager, Luau validators, SDK declarations and reference data come from https://github.com/letilav0/VISE (v0.9.0 and v0.9.1). See diagnostics/VISE-LICENSE.txt for the MIT license.',
  'Package sources and declared licenses are listed below, followed by the notice files supplied with the packages.',
  packages.sort().join('\n'),
]
for (const [text, names] of notices) output.push('--- ' + names.sort().join(', ') + ' ---', text)
writeFileSync('THIRD-PARTY-NOTICES.txt', output.join('\n\n') + '\n')
