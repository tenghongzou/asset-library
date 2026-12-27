// 右鍵選單的內容
import { api, count, type Item } from './api'
import { lib, type MenuItem } from './lib.svelte'

/** 以滑鼠位置開選單；用鍵盤（Shift+F10）開啟時沒有座標，改用元素的位置 */
export function openMenu(e: MouseEvent, items: MenuItem[], el = e.currentTarget as HTMLElement) {
  e.preventDefault()
  const keyboard = e.button !== 2
  const r = el.getBoundingClientRect()
  lib.menu = { x: keyboard ? r.left + 16 : e.clientX, y: keyboard ? r.top + Math.min(r.height, 32) : e.clientY, items }
}

async function copyPath(id: number) {
  try {
    await navigator.clipboard.writeText((await api<{ path: string }>(`/assets/${id}`)).path)
    lib.say('已複製檔案路徑')
  } catch (e) {
    lib.fail(e)
  }
}

export function assetMenu(it: Item): MenuItem[] {
  const ids = [...lib.selected]
  const one = ids.length === 1
  const missing = lib.filter.view === 'missing'
  const out: MenuItem[] = []
  if (one) out.push({ label: '放大檢視', icon: 'zoom', act: () => void (lib.opened = true) })
  if (one && !missing) {
    out.push(
      { label: '用預設程式開啟', icon: 'open', act: () => lib.open(it.id, 'open') },
      { label: '在檔案總管顯示', icon: 'reveal', act: () => lib.open(it.id, 'reveal') },
    )
  }
  if (one) out.push({ label: '複製檔案路徑', icon: 'copy', act: () => copyPath(it.id) })
  const what = one ? '' : `（${count(ids.length)} 個）`
  out.push(
    { label: `加入收藏集${what}…`, icon: 'collectionPlus', line: one, act: () => collections(ids) },
    { label: `評分${what}…`, icon: 'star', act: () => ratings(ids) },
  )
  const from = lib.filter.collection
  if (from != null) {
    out.push({ label: `移出目前的收藏集${what}`, icon: 'collectionMinus', act: () => lib.batch(ids, { remove_from: from }, '已移出收藏集') })
  }
  if (missing) out.push({ label: `移除紀錄${what}…`, icon: 'unlink', danger: true, line: true, act: () => lib.forget(ids) })
  return out
}

const collections = (ids: number[]): MenuItem[] => [
  ...lib.facets.collections.map((c): MenuItem => ({
    label: c.name,
    icon: 'collection',
    act: () => lib.batch(ids, { add_to: c.id }, `已將 ${count(ids.length)} 個素材加入「${c.name}」`),
  })),
  { label: '新增收藏集並加入…', icon: 'plus', line: lib.facets.collections.length > 0, act: () => lib.newCollection(ids) },
]

const ratings = (ids: number[]): MenuItem[] => [
  ...[5, 4, 3, 2, 1].map((n): MenuItem => ({ label: `${n} 星`, icon: 'star', act: () => lib.rate(ids, n) })),
  { label: '清除評分', icon: 'close', line: true, act: () => lib.rate(ids, 0) },
]
