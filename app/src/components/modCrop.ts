// The Discover card uses a 2.15:1 window. Preview and save the same raster.
export const WIDTH = 1075
export const HEIGHT = 500
export const centered = { x: 0.5, y: 0.5 }
export type Position = typeof centered
type Size = { width: number; height: number }

/** Position is a fraction of the overflow, so no pan or zoom can reveal a gap. */
export function frame(image: Size, zoom: number, fit: boolean) {
  const ratios = [WIDTH / image.width, HEIGHT / image.height]
  const scale = fit ? Math.min(...ratios) : Math.max(...ratios) * zoom / 100
  const pixels = (length: number) => Math.max(1, Math.round(length * scale))
  return { width: pixels(image.width), height: pixels(image.height) }
}

export function pan(size: Size, start: Position, dx: number, dy: number): Position {
  const move = (value: number, overflow: number, delta: number) =>
    overflow <= 0 ? value : Math.min(1, Math.max(0, value - delta / overflow))
  return { x: move(start.x, size.width - WIDTH, dx), y: move(start.y, size.height - HEIGHT, dy) }
}

export function paint(canvas: HTMLCanvasElement, image: ImageBitmap, zoom: number, fit: boolean, position: Position) {
  const ctx = canvas.getContext('2d')!
  ctx.fillStyle = '#0d1726'
  ctx.fillRect(0, 0, WIDTH, HEIGHT)
  ctx.imageSmoothingQuality = 'high'
  if (fit) {
    const bg = frame(image, 115, false)
    ctx.save()
    ctx.filter = 'blur(24px)'
    ctx.globalAlpha = 0.5
    ctx.drawImage(image, (WIDTH - bg.width) / 2, (HEIGHT - bg.height) / 2, bg.width, bg.height)
    ctx.restore()
  }
  const { width, height } = frame(image, zoom, fit)
  const { x, y } = fit ? centered : position
  ctx.drawImage(image, Math.round((WIDTH - width) * x), Math.round((HEIGHT - height) * y), width, height)
}

const formats = ['image/png', 'image/jpeg', 'image/webp']
export type ClipboardImage = Blob | 'denied' | 'noImage'

export async function readClipboardImage(): Promise<ClipboardImage> {
  try {
    for (const item of await navigator.clipboard.read()) {
      const format = item.types.find(type => formats.includes(type))
      if (format) return await item.getType(format)
    }
    return 'noImage'
  } catch {
    return 'denied'
  }
}

export function pastedImage(event: ClipboardEvent): ClipboardImage {
  return Array.from(event.clipboardData?.files ?? []).find(file => formats.includes(file.type)) ?? 'noImage'
}

export async function decode(source: ClipboardImage) {
  if (typeof source === 'string') return source
  if (source.size > 32 * 1024 * 1024) return 'tooBig'
  try {
    const image = await createImageBitmap(source)
    if (image.width * image.height > 32_000_000) {
      image.close()
      return 'tooBig'
    }
    return image
  } catch {
    return 'invalidImage'
  }
}
