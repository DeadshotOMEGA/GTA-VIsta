import { createContext, useContext } from 'react'
import type { PackageInfo } from '../api'

export type ReviewStage = (pkg: PackageInfo) => Promise<PackageInfo | null>
export const LargeStageContext = createContext<ReviewStage | null>(null)

export function useLargeStage() {
  return useContext(LargeStageContext)!
}
