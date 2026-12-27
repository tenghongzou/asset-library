import { api, count, type Batch, type Facets, type Item, type Source, type Status } from './api'

export const PAGE = 200

export interface Filter {
  q: string
  kind: string
  tags: number[]
  collection: number | null
  source: number | null
  folder: string
  rating: number
  view: '' | 'untagged' | 'missing' | 'failed'
  sort: string
  asc: boolean
}
const EMPTY: Filter = {
  q: '', kind: '', tags: [], collection: null, source: null, folder: '', rating: 0, view: '', sort: 'added', asc: false,
}

class Library {
  filter = $state<Filter>({ ...EMPTY })
  total = $state(0)
  loaded = $state(false)
  pages = $state.raw<Record<number, Item[]>>({})
  selected = $state.raw<Set<number>>(new Set())
  /** 目前焦點在清單中的位置 */
  cursor = $state(-1)
  anchor = -1
  facets = $state.raw<Facets>({ kinds: [], tags: [], collections: [], missing: 0, failed: 0 })
  sources = $state.raw<Source[]>([])
  status = $state.raw<Status>({ pending: 0, scans: [], ffmpeg: true })
  toast = $state('')
  /** 內容有變動時遞增，讓詳細資料面板重新讀取 */
  revision = $state(0)
  opened = $state(false)
  /** 正在拖曳的素材 */
  dragging: number[] | null = null
  /** 拖曳經過的標籤或收藏集，例如 tag:3 */
  over = $state('')
  /** 有外部檔案拖進視窗 */
  incoming = $state(false)
  visible: [number, number] = [0, 0]
  #abort = new AbortController()
  #loading = new Set<number>()
  #toastTimer = 0

  query(extra: Record<string, string> = {}): string {
    const f = this.filter
    const p = new URLSearchParams({ sort: f.sort, asc: String(f.asc), ...extra })
    if (f.q.trim()) p.set('q', f.q)
    if (f.kind) p.set('kind', f.kind)
    if (f.tags.length) p.set('tags', f.tags.join(','))
    if (f.collection != null) p.set('collection', String(f.collection))
    if (f.source != null) p.set('source', String(f.source))
    if (f.folder) p.set('folder', f.folder)
    if (f.rating) p.set('rating', String(f.rating))
    if (f.view) p.set('view', f.view)
    return p.toString()
  }

  item(i: number): Item | undefined {
    return this.pages[Math.floor(i / PAGE)]?.[i % PAGE]
  }

  /** 切換到新的位置（來源、標籤…），保留排序方式 */
  go(change: Partial<Filter>) {
    this.set({ ...EMPTY, sort: this.filter.sort, asc: this.filter.asc, ...change })
  }
  set(change: Partial<Filter>) {
    this.filter = { ...this.filter, ...change }
    this.selected = new Set()
    this.cursor = this.anchor = -1
    this.opened = false
    this.visible = [0, 0]
    void this.reload()
  }

  /** 重新抓目前看得到的範圍；抓到之前保留舊畫面，避免閃爍 */
  async reload() {
    this.#abort.abort()
    this.#abort = new AbortController()
    this.#loading.clear()
    const signal = this.#abort.signal
    const [a, b] = this.visible
    const want: number[] = []
    for (let p = Math.floor(a / PAGE); p <= Math.floor(b / PAGE); p++) want.push(p)
    try {
      const got = await Promise.all(want.map((p) => this.#fetch(p, signal)))
      this.total = got[0].total
      this.pages = Object.fromEntries(want.map((p, i) => [p, got[i].items]))
      this.loaded = true
      if (this.cursor >= this.total) this.cursor = this.total - 1
    } catch (e) {
      if (!signal.aborted) this.fail(e)
    }
  }
  #fetch(page: number, signal: AbortSignal) {
    const q = this.query({ offset: String(page * PAGE), limit: String(PAGE) })
    return api<{ total: number; items: Item[] }>('/assets?' + q, 'GET', undefined, signal)
  }

  async need(from: number, to: number) {
    this.visible = [Math.max(0, from), Math.max(0, to)]
    if (!this.loaded) return
    const signal = this.#abort.signal
    for (let p = Math.floor(this.visible[0] / PAGE); p <= Math.floor(this.visible[1] / PAGE); p++) {
      if (this.pages[p] || this.#loading.has(p) || p * PAGE >= this.total) continue
      this.#loading.add(p)
      this.#fetch(p, signal)
        .then((r) => {
          if (!signal.aborted) this.pages = { ...this.pages, [p]: r.items }
        })
        .catch((e) => signal.aborted || this.fail(e))
        .finally(() => signal.aborted || this.#loading.delete(p))
    }
  }

  async range(a: number, b: number): Promise<number[]> {
    const [lo, hi] = a < b ? [a, b] : [b, a]
    const ids: number[] = []
    for (let i = lo; i <= hi; i++) {
      const it = this.item(i)
      if (!it) return (await api<number[]>('/assets/ids?' + this.query())).slice(lo, hi + 1)
      ids.push(it.id)
    }
    return ids
  }

  async select(i: number, mode: 'one' | 'toggle' | 'range' = 'one') {
    const it = this.item(i)
    if (!it) return
    if (mode === 'range' && this.anchor >= 0) {
      this.cursor = i
      try {
        this.selected = new Set(await this.range(this.anchor, i))
      } catch (e) {
        this.fail(e)
      }
      return
    }
    if (mode === 'toggle') {
      const s = new Set(this.selected)
      if (!s.delete(it.id)) s.add(it.id)
      this.selected = s
    } else {
      this.selected = new Set([it.id])
    }
    this.cursor = this.anchor = i
  }
  async selectAll() {
    try {
      this.selected = new Set(await api<number[]>('/assets/ids?' + this.query()))
    } catch (e) {
      this.fail(e)
    }
  }

  async meta() {
    try {
      const [f, s] = await Promise.all([api<Facets>('/facets'), api<Source[]>('/sources')])
      this.facets = f
      this.sources = s
    } catch (e) {
      this.fail(e)
    }
  }

  /** 執行會改變資料的操作，完成後更新畫面 */
  async run(work: () => Promise<unknown>, done = ''): Promise<boolean> {
    try {
      await work()
    } catch (e) {
      this.fail(e)
      return false
    }
    if (done) this.say(done)
    this.revision++
    await Promise.all([this.reload(), this.meta()])
    return true
  }
  batch(ids: Iterable<number>, change: Batch, done = '') {
    return this.run(() => api('/assets/batch', 'POST', { ids: [...ids], ...change }), done)
  }

  /** 把素材放到標籤或收藏集上 */
  dropOn(key: string, ids: number[]) {
    const [kind, id] = key.split(':')
    const to = (kind === 'tag' ? this.facets.tags : this.facets.collections).find((n) => n.id === Number(id))
    if (!to) return
    void this.batch(ids, kind === 'tag' ? { add_tags: [to.name] } : { add_to: to.id }, `已將 ${count(ids.length)} 個素材加入「${to.name}」`)
  }

  async poll() {
    const busy = (s: Status) => s.pending > 0 || s.scans.length > 0
    let last = 0
    for (;;) {
      const before = this.status
      if (!document.hidden) {
        try {
          this.status = await api<Status>('/status')
          const changed = before.pending !== this.status.pending || busy(before) !== busy(this.status)
          // 處理中每 3 秒更新一次；閒置時每 15 秒檢查資料夾監看帶來的變動
          if ((changed && Date.now() - last > 3000) || Date.now() - last > 15000 || (busy(before) && !busy(this.status))) {
            last = Date.now()
            await Promise.all([this.reload(), this.meta()])
          }
        } catch {
          /* 服務重新啟動中，下一輪再試 */
        }
      }
      await new Promise((r) => setTimeout(r, busy(this.status) ? 1500 : 5000))
    }
  }

  say(text: string) {
    this.toast = text
    clearTimeout(this.#toastTimer)
    this.#toastTimer = window.setTimeout(() => (this.toast = ''), 5000)
  }
  fail(e: unknown) {
    this.say(e instanceof Error ? e.message : String(e))
  }
}

export const lib = new Library()

export const DRAG = 'application/x-asset-ids'
