import { useState } from 'react'
import { ModArt } from './Visuals'

// Never leave a broken image in place of a mod's identifying artwork.
export function ModCover({ name, image, original, className }: {
  name: string
  image?: string
  original?: string
  className?: string
}) {
  const [failedCustom, setFailedCustom] = useState<string>()
  const [failedOriginal, setFailedOriginal] = useState<string>()
  const custom = image && image !== failedCustom
  const src = custom ? image : original !== failedOriginal ? original : undefined
  if (!src) return <ModArt name={name} className={className} />
  return <img data-custom={custom || undefined} src={src} alt="" loading="lazy" className={className}
    onError={() => custom ? setFailedCustom(src) : setFailedOriginal(src)} />
}
