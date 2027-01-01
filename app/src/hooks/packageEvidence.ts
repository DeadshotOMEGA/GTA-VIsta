import { useTranslation } from 'react-i18next'
import { useQuery } from '@tanstack/react-query'
import { api, type PackageInfo, type CatalogMod } from '../api'
import { useFrameworks, useRules, useManagedFiles, useRepositories } from './data'
import { useAuthorNotes } from './refresh'
import { useInstallation } from './useInstallation'
import { repositoryRoot, installedMatch } from '../manage'
import { dependenciesFor } from '../dependencies'
import { matchingDependencyWarnings, unresolved } from '../details'
import { verifiedFinding } from '../installation'
import { useWords } from './projectText'
import type { GuidanceSource } from '../details'

export function usePackageEvidence(
  pkg: PackageInfo | undefined,
  release: string,
  mod?: CatalogMod,
  localUrl?: string | null,
) {
  const { t } = useTranslation()
  const w = useWords()
  const files = useManagedFiles().data
  const links = useRepositories().data
  const tracking = useInstallation()
  const scan = useFrameworks()
  const report = scan.isError ? undefined : scan.data
  const rules = useRules().data
  const finding = mod && verifiedFinding(tracking.records, mod.entry.homepage, links)
  const file = mod && files && installedMatch(mod, files, links)
  const method = finding?.method ?? file?.project_link?.method ?? file?.link?.method
  const recorded = [
    method && method !== 'unknown' ? t('installation.methods.' + method, { defaultValue: method }) : '',
    finding?.installer,
  ]
    .filter(Boolean)
    .join(' · ')
  const local = useQuery({
    queryKey: ['package-guidance', pkg?.id, pkg?.digest, mod?.key, release],
    queryFn: () => api.packageGuidance(pkg?.id ?? null, release),
    enabled: !!(pkg || release),
    staleTime: 0,
    gcTime: 0,
    retry: false,
  })
  const project = repositoryRoot(mod?.entry.homepage ?? localUrl ?? '')
  const saved = useAuthorNotes(project ?? '')
  const data = saved.data
  const raw = local.data?.[0]
  const pack =
    raw && pkg?.inspection?.override_method && !['auto', 'batch'].includes(pkg.inspection.override_method)
      ? { ...raw, components: raw.components.map((c) => ({ ...c, managed: false })) }
      : raw
  const notes = local.data?.[1]
  const sources: GuidanceSource[] = (pack?.documents ?? []).map(([label, guide]) => ({
    label: w('Package', 'Pakket') + ' · ' + label,
    guide,
  }))
  if (notes) sources.push({ label: w('Release notes', 'Versienotities'), guide: notes })
  if (data?.guide || data?.install)
    sources.push({
      label: w('Repository README', 'README van repository'),
      guide: data.guide ?? { parts: [{ task: 'install', label: '', text: data.install! }] },
    })
  const warning = sources.flatMap(({ label, guide }) => [
    ...(guide.warning ? [label + ' · ' + guide.warning] : []),
    ...matchingDependencyWarnings(guide.dependency_warnings, report).map(note => label + ' · ' + note.text),
  ]).join('\n')
  const deps = dependenciesFor(report, rules, links, undefined, project, mod)
  const blocked =
    deps.status === 'missing' && report && pack
      ? unresolved(deps.dependencies, pack, report, rules) || deps.issues.some((i) => i.severity === 'error')
      : undefined
  return { pack, saved, sources, warning, recorded, blocked, project, report, rules, local, deps }
}
