import { repositoryRoot } from './manage.ts'
import type { CatalogMod, ModAppearance } from './api'

export type WatchEntry = {
  id: string; project: string; repository: string; url: string; name: string; summary: string; author: string
  body: string; instructions: string; verified: boolean; likes: number | null; reports: [string, number, number][]
  release: string; icon: string; banner: string; gallery: string[]; stale: boolean; updated: number; existing: boolean
}
export type WatchView = { entries: WatchEntry[]; links: Record<string, string>; preview?: WatchEntry }
export function lookup(data?: WatchView, project?: string | null) {
  const url = repositoryRoot(project ?? '')?.toLowerCase()
  return data?.entries.find(entry => entry.project.toLowerCase() === url || entry.repository.toLowerCase() === url)
}
export function displayOverrides(mods: CatalogMod[], custom?: Record<string, ModAppearance>, data?: WatchView) {
  const result = { ...custom }
  for (const m of mods) {
    const entry = lookup(data, m.entry.homepage)
    if (entry?.name && !result[m.key]?.name) result[m.key] = { name: entry.name, image_revision: result[m.key]?.image_revision ?? null }
  }
  return result
}
export type RecoveryFile = { old: string; new?: string; version?: string; state: string; restore: boolean }
export type RecoveryGroup = { project?: string; files: RecoveryFile[]; packages: [string, string, string][]; tier: number; review?: string }
export function groupStatus(group: RecoveryGroup) {
  const states = new Set(group.files.map(f => f.state))
  if (states.size === 1) return group.files[0].state
  return [...states].every(s => ['present', 'link'].includes(s)) ? 'link' : 'partial'
}
