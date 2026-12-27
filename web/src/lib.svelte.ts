import { ApiError, api, count, type Batch, type Facets, type Item, type Source, type Status } from './api'
import type { IconName } from './Icon.svelte'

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

export interface Question {
  title: string
  body?: string
  ok: string
  danger?: boolean
  /** 有值時顯示輸入框 */
  input?: string
}
export interface MenuItem {
  label: string
  icon?: IconName
  /** 回傳新的選項時，選單會換成下一層 */
  act: () => MenuItem[] | void | Promise<unknown>
  danger?: boolean
  /** 上方加分隔線 */
  line?: boolean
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
  /** 焦點素材本身。清單重新排序後位置會變，檢視器要認素材而不是認位置 */
  current = $state.raw<Item | null>(null)
  /** 焦點素材已不在目前的清單中（例如改了評分後不再符合條件） */
  detached = false
  /** 使用者移動焦點時遞增，清單據此捲動；背景更新不會捲動畫面 */
  moved = $state(0)
  facets = $state.raw<Facets>({ kinds: [], tags: [], collections: [], missing: 0, failed: 0 })
  sources = $state.raw<Source[]>([])
  status = $state.raw<Status>({ pending: 0, scans: [], ffmpeg: true })
  toast = $state('')
  toastAction = $state.raw<{ label: string; act: () => void } | null>(null)
  /** 只給螢幕報讀程式的搜尋結果 */
  announce = $state('')
  /** 連續多次連不上服務 */
  offline = $state(false)
  question = $state.raw<(Question & { done: (v: string | null) => void }) | null>(null)
  menu = $state.raw<{ x: number; y: number; items: MenuItem[] } | null>(null)
  help = $state(false)

  width = $state(innerWidth)
  /** 視窗不夠寬時，詳細資料改成浮在清單上；更窄時側邊欄也一樣 */
  readonly narrow = $derived(this.width < 1000)
  readonly tiny = $derived(this.width < 680)
  drawer = $state<'' | 'nav' | 'details'>('')
  wideDetails = $state(localStorage.getItem('details') !== '0')
  readonly details = $derived(this.narrow ? this.drawer === 'details' : this.wideDetails)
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

  toggleDetails() {
    if (this.narrow) this.drawer = this.drawer === 'details' ? '' : 'details'
    else localStorage.setItem('details', (this.wideDetails = !this.wideDetails) ? '1' : '0')
  }

  /** 切換到新的位置（來源、標籤…），保留排序方式 */
  go(change: Partial<Filter>) {
    if (this.drawer === 'nav') this.drawer = ''
    this.set({ ...EMPTY, sort: this.filter.sort, asc: this.filter.asc, ...change })
  }
  set(change: Partial<Filter>) {
    this.filter = { ...this.filter, ...change }
    this.selected = new Set()
    this.cursor = this.anchor = -1
    this.current = null
    this.detached = false
    this.opened = false
    this.visible = [0, 0]
    const mine = this.filter
    void this.reload().then(() => {
      if (mine === this.filter) this.announce = this.total ? `${count(this.total)} 個素材` : '沒有符合條件的素材'
    })
  }

  /** 重新抓目前看得到的範圍；抓到之前保留舊畫面，避免閃爍 */
  async reload() {
    this.#abort.abort()
    this.#abort = new AbortController()
    this.#loading.clear()
    const signal = this.#abort.signal
    const [a, b] = this.visible
    const need = new Set<number>()
    for (let p = Math.floor(a / PAGE); p <= Math.floor(b / PAGE); p++) need.add(p)
    if (this.cursor >= 0) need.add(Math.floor(this.cursor / PAGE))
    const want = [...need]
    try {
      const got = await Promise.all(want.map((p) => this.#fetch(p, signal)))
      this.total = got[0].total
      this.pages = Object.fromEntries(want.map((p, i) => [p, got[i].items]))
      this.loaded = true
      if (this.current) await this.#relocate(this.current.id, signal)
    } catch (e) {
      if (!signal.aborted) this.fail(e)
    }
  }
  /** 清單更新後，找回焦點素材的新位置 */
  async #relocate(id: number, signal: AbortSignal) {
    let at = this.item(this.cursor)?.id === id ? this.cursor : -1
    if (at < 0) {
      for (const [p, items] of Object.entries(this.pages)) {
        const i = items.findIndex((it) => it.id === id)
        if (i >= 0) at = Number(p) * PAGE + i
      }
    }
    if (at < 0 && this.total > Object.values(this.pages).reduce((n, p) => n + p.length, 0)) {
      at = (await api<number[]>('/assets/ids?' + this.query(), 'GET', undefined, signal)).indexOf(id)
      if (this.current?.id !== id) return // 等待期間使用者已經移到別的素材
    }
    this.detached = at < 0
    if (at < 0) {
      this.cursor = Math.min(this.cursor, this.total - 1)
      return
    }
    if (this.anchor === this.cursor) this.anchor = at
    this.cursor = at
    this.current = this.item(at) ?? this.current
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

  /** 取得某個位置的素材，還沒載入就先載入 */
  async #at(i: number): Promise<Item | undefined> {
    if (i < 0 || i >= this.total || this.item(i)) return this.item(i)
    const p = Math.floor(i / PAGE)
    const signal = this.#abort.signal
    try {
      const r = await this.#fetch(p, signal)
      if (!signal.aborted) this.pages = { ...this.pages, [p]: r.items }
    } catch (e) {
      if (!signal.aborted) this.fail(e)
    }
    return this.item(i)
  }
  /** 只移動焦點，不改變選取 */
  async focus(i: number) {
    const it = this.item(i) ?? (await this.#at(i))
    if (!it) return
    this.cursor = i
    this.current = it
    this.detached = false
    this.moved++
  }

  async select(i: number, mode: 'one' | 'toggle' | 'range' = 'one') {
    const it = this.item(i) ?? (await this.#at(i)) // 已載入時要立刻生效，拖曳才拿得到選取結果
    if (!it) return
    this.current = it
    this.detached = false
    this.moved++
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

  /** 評分。一次改多個時可以復原 */
  async rate(ids: Iterable<number>, rating: number) {
    const all = [...ids]
    let before: Record<string, number[]> = {}
    const ok = await this.run(async () => {
      before = (await api<{ ratings_before: typeof before }>('/assets/batch', 'POST', { ids: all, rating })).ratings_before
    })
    if (!ok) return
    this.announce = rating ? `已評為 ${rating} 星` : '已清除評分'
    if (all.length < 2) return
    const groups = Object.entries(before)
    this.say(
      rating ? `已將 ${count(all.length)} 個素材評為 ${rating} 星` : `已清除 ${count(all.length)} 個素材的評分`,
      groups.length
        ? {
            label: '復原',
            act: () =>
              void this.run(async () => {
                for (const [r, g] of groups) await api('/assets/batch', 'POST', { ids: g, rating: Number(r) })
              }, '已復原評分'),
          }
        : null,
    )
  }
  async tag(ids: Iterable<number>, names: string[]) {
    const all = [...ids]
    const done = all.length > 1 ? `已為 ${count(all.length)} 個素材加上「${names.join('」「')}」` : ''
    return this.batch(all, { add_tags: names }, done)
  }
  /** 改成既有的標籤名稱會合併，合併後無法分開，所以先問 */
  async renameTag(id: number, from: string, name: string) {
    let clash = false
    const send = (merge: boolean) => api(`/tags/${id}`, 'PATCH', { name, merge })
    await this.run(async () => {
      try {
        await send(false)
      } catch (e) {
        if (!(e instanceof ApiError && e.status === 409)) throw e
        clash = true
      }
    })
    if (!clash) return
    const yes = await this.ask({
      title: `「${name}」已經存在`,
      body: `要把「${from}」併入「${name}」嗎？合併後無法分開。`,
      ok: '合併標籤',
      danger: true,
    })
    if (yes != null) await this.run(() => send(true), `已併入「${name}」`)
  }
  async newCollection(ids: Iterable<number> = []) {
    const all = [...ids]
    const name = (await this.ask({ title: '新增收藏集', ok: all.length ? '新增並加入' : '新增', input: '' }))?.trim()
    if (!name) return
    await this.run(async () => {
      const { id } = await api<{ id: number }>('/collections', 'POST', { name })
      if (all.length) await api('/assets/batch', 'POST', { ids: all, add_to: id })
    }, all.length ? `已將 ${count(all.length)} 個素材加入「${name}」` : '')
  }
  async forget(ids: Iterable<number>) {
    const all = [...ids]
    const yes = await this.ask({
      title: `移除 ${count(all.length)} 筆紀錄？`,
      body: '標籤、評分與備註會一併清除，無法復原。',
      ok: '移除紀錄',
      danger: true,
    })
    if (yes != null && (await this.run(() => api('/assets/forget', 'POST', { ids: all }), '已移除紀錄'))) this.selected = new Set()
  }
  open(id: number, how: 'open' | 'reveal') {
    return api(`/assets/${id}/${how}`, 'POST').catch((e) => this.fail(e))
  }

  /** 按下確定時回傳輸入的文字（沒有輸入框則為空字串），取消時回傳 null */
  ask(q: Question): Promise<string | null> {
    this.question?.done(null)
    return new Promise((ok) => {
      this.question = {
        ...q,
        done: (v) => {
          this.question = null
          ok(v)
        },
      }
    })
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
    let failures = 0
    for (;;) {
      const before = this.status
      if (!document.hidden) {
        try {
          this.status = await api<Status>('/status')
          failures = 0
          this.offline = false
          const changed = before.pending !== this.status.pending || busy(before) !== busy(this.status)
          // 處理中每 3 秒更新一次；閒置時每 15 秒檢查資料夾監看帶來的變動
          if ((changed && Date.now() - last > 3000) || Date.now() - last > 15000 || (busy(before) && !busy(this.status))) {
            last = Date.now()
            await Promise.all([this.reload(), this.meta()])
          }
        } catch {
          // 服務可能正在重新啟動，連續失敗才提示
          if (++failures >= 3) this.offline = true
        }
      }
      await new Promise((r) => setTimeout(r, busy(this.status) ? 1500 : 5000))
    }
  }

  say(text: string, action: { label: string; act: () => void } | null = null) {
    this.toast = text
    this.toastAction = action
    clearTimeout(this.#toastTimer)
    this.#toastTimer = window.setTimeout(() => this.hush(), action ? 10000 : 5000)
  }
  hush() {
    this.toast = ''
    this.toastAction = null
  }
  fail(e: unknown) {
    this.say(e instanceof Error ? e.message : String(e))
  }
}

export const lib = new Library()

export const DRAG = 'application/x-asset-ids'
