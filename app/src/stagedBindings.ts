export interface StagedBindingParticipant {
  chord: string
  project: string | null
  provider: string
  action: string
  path: string | null
}

export interface StagedBindingReport {
  complete: boolean
  warnings: {
    kind: 'conflict' | 'possible'
    staged: StagedBindingParticipant
    installed: StagedBindingParticipant
  }[]
}
