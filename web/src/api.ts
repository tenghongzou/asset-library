export interface Item {
  id: number
  name: string
  ext: string
  kind: string
  print: string | null
  thumb: number
  width: number | null
  height: number | null
  duration: number | null
  rating: number
  size: number
  dated_at: number
}
export interface Named { id: number; name: string; count: number }
export interface Detail extends Item {
  rel_path: string
  path: string
  mtime: number
  status: string
  error: string | null
  meta: Record<string, string | number>
  note: string
  author: string
  origin_url: string
  license: string
  license_expires: string | null
  added_at: number
  source_name: string
  copies: number
  native: boolean
  tags: Named[]
  collections: Named[]
}
export interface Source {
  id: number
  name: string
  root: string
  online: number
  last_scan_at: number | null
  last_error: string | null
  count: number
}
export interface Facets {
  kinds: { kind: string; count: number }[]
  tags: Named[]
  collections: Named[]
  missing: number
  failed: number
}
export interface Status {
  pending: number
  scans: { source_id: number; running: boolean; files: number }[]
  ffmpeg: boolean
}
export interface Batch {
  add_tags?: string[]
  remove_tags?: number[]
  add_to?: number
  remove_from?: number
  rating?: number
  note?: string
  author?: string
  origin_url?: string
  license?: string
  license_expires?: string
}

export class ApiError extends Error {
  constructor(message: string, readonly status: number) {
    super(message)
  }
}

export async function api<T>(path: string, method = 'GET', body?: unknown, signal?: AbortSignal): Promise<T> {
  let res: Response
  try {
    res = await fetch('/api' + path, {
      method,
      signal,
      headers: { 'x-asset-library': '1', ...(body === undefined ? {} : { 'content-type': 'application/json' }) },
      body: body === undefined ? undefined : JSON.stringify(body),
    })
  } catch (e) {
    if (signal?.aborted) throw e
    throw new Error('連不上素材庫服務，請確認程式仍在執行')
  }
  const data = await res.json().catch(() => null)
  if (!res.ok) throw new ApiError(data?.error ?? `請求失敗（${res.status}）`, res.status)
  return data as T
}

export const KINDS: [string, string][] = [
  ['image', '圖片'],
  ['video', '影片'],
  ['audio', '音訊'],
  ['design', '設計檔'],
  ['font', '字型'],
  ['model3d', '3D'],
]
export const kindName = (k: string) => KINDS.find(([id]) => id === k)?.[1] ?? k

export function bytes(n: number): string {
  if (n < 1024) return `${n} B`
  const u = ['KB', 'MB', 'GB', 'TB']
  let i = -1
  do { n /= 1024; i++ } while (n >= 1000 && i < 3)
  return `${n.toFixed(n < 10 ? 1 : 0)} ${u[i]}`
}
export function clock(ms: number): string {
  const s = Math.round(ms / 1000)
  const p = (n: number) => String(n).padStart(2, '0')
  const h = Math.floor(s / 3600)
  return h ? `${h}:${p(Math.floor(s / 60) % 60)}:${p(s % 60)}` : `${Math.floor(s / 60)}:${p(s % 60)}`
}
export const when = (ms: number) =>
  new Date(ms).toLocaleString('zh-TW', { dateStyle: 'medium', timeStyle: 'short', hour12: false })
export const count = (n: number) => n.toLocaleString('zh-TW')
