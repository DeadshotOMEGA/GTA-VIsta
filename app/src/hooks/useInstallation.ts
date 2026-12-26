import { createContext, useContext } from 'react'
import type { InstallationReport, ReleaseRetention, TrackingStarted, TrackingState } from '../installation'
import type { RecordFilter, TrackTarget } from './installationView'

export type Panel = { kind: 'start'; target: TrackTarget } | { kind: 'history'; filter: RecordFilter } |
  { kind: 'ready'; start: TrackingStarted } | { kind: 'review' } | { kind: 'discard'; resume: boolean } | null

export interface InstallationContext {
  locked: boolean
  enabled: boolean
  records?: InstallationReport
  reportStatus: 'pending' | 'error' | 'success'
  state?: TrackingState
  rescan: () => Promise<void>
  refresh: () => Promise<void>
  show: (panel: Panel) => void
  review: (id: string) => void
  finish: () => void
  openStage: (id: string) => void
  busy: boolean
  error: string
  saved: string
  retention: ReleaseRetention | null
  dismiss: () => void
}

export const Context = createContext<InstallationContext | null>(null)

export function useInstallation() {
  return useContext(Context)!
}
