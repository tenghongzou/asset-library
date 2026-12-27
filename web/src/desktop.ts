// 桌面版才有的功能。用瀏覽器開啟時 desktop 為 false，走原本的 HTML 拖放。
import { invoke, isTauri } from '@tauri-apps/api/core'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { api } from './api'
import { lib } from './lib.svelte'

export const desktop = isTauri()

export const pickFolder = () => invoke<string | null>('pick_folder')

/** 交給系統拖曳：可以放到其他程式，也可以放回自己的標籤與收藏集 */
export async function dragOut(ids: number[]) {
  if (lib.dragging) return
  lib.dragging = ids
  try {
    await invoke('drag_out', { ids })
  } catch (e) {
    lib.fail(e)
  }
  // 放回視窗內的事件可能比這裡晚到，稍等再清除
  setTimeout(() => {
    lib.dragging = null
    lib.over = ''
  }, 300)
}

export function listenDrops() {
  if (!desktop) return
  getCurrentWebview()
    .onDragDropEvent(({ payload: e }) => {
      if (e.type === 'leave') {
        lib.over = ''
        lib.incoming = false
        return
      }
      const own = lib.dragging
      if (own) {
        const el = document.elementFromPoint(e.position.x / devicePixelRatio, e.position.y / devicePixelRatio)
        const key = el?.closest<HTMLElement>('[data-drop]')?.dataset.drop ?? ''
        lib.over = e.type === 'drop' ? '' : key
        if (e.type === 'drop' && key) lib.dropOn(key, own)
        return
      }
      lib.incoming = e.type !== 'drop'
      if (e.type === 'drop') void addFolders(e.paths)
    })
    .catch((e) => lib.fail(e))
}

async function addFolders(paths: string[]) {
  let last: number | null = null
  for (const path of paths) {
    try {
      last = (await api<{ id: number }>('/sources', 'POST', { path })).id
    } catch (e) {
      lib.fail(e)
    }
  }
  if (last != null) {
    await lib.meta()
    lib.go({ source: last })
  }
}
