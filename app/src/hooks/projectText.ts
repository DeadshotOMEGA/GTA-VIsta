// Older callers still supply a second argument. New copy only needs English.
export function useWords() {
  return (english: string, _legacy?: string) => english
}

export function cleanNotes(md: string) {
  return md
    .replace(/\r\n/g, '\n')
    .replace(/!\[[^\]]*\]\([^)]+\)/g, '')
    .replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')
    .replace(/(\*\*|__|\x60)/g, '')
    .replace(/^#{1,6}\s+/gm, '')
    .replace(/\n{3,}/g, '\n\n')
    .trim()
}
