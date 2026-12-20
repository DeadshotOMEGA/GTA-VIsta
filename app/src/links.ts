/** Links may open a detail page or a list preview. They never install a mod. */
export type AppLink = { kind: 'mod'; id: string } | { kind: 'list'; text: string }

export function parseLink(raw: string): AppLink | null {
  if (raw.length >= 20_000) return null
  const match = /^gtavista:\/\/(mod|list)\/([^/?#]+)\/?$/i.exec(raw.trim())
  if (!match) return null
  try {
    const value = decodeURIComponent(match[2])
    if (match[1].toLowerCase() === 'mod') {
      return /^[a-z0-9][a-z0-9._-]{0,63}$/i.test(value) ? { kind: 'mod', id: value.toLowerCase() } : null
    }
    const code = value.replace(/^GTAVISTA-LIST:/i, '')
    return /^[A-Za-z0-9_-]{8,}$/.test(code) ? { kind: 'list', text: 'GTAVISTA-LIST:' + code } : null
  } catch {
    return null
  }
}

export const modLink = (id: string) => 'gtavista://mod/' + encodeURIComponent(id)
export const listLink = (code: string) => 'gtavista://list/' + encodeURIComponent(code.replace(/^GTAVISTA-LIST:/, ''))
