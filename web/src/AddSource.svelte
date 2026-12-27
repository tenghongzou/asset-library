<script lang="ts">
  import { onMount, tick } from 'svelte'
  import Icon from './Icon.svelte'
  import { api } from './api'
  import { desktop, pickFolder } from './desktop'
  import { lib } from './lib.svelte'

  let { onclose }: { onclose: () => void } = $props()
  type Listing = { path: string; parent: string | null; dirs: { name: string; path: string }[] }

  let dialog: HTMLDialogElement
  let at = $state.raw<Listing>({ path: '', parent: null, dirs: [] })
  let path = $state('')
  let error = $state('')
  let busy = $state(false)

  let list: HTMLUListElement

  /** 進入資料夾後按鈕會被換掉，把焦點放到新清單的第一項 */
  async function enter(to: string) {
    await go(to)
    await tick()
    list.querySelector('button')?.focus()
  }
  async function go(to: string) {
    try {
      at = await api<Listing>('/fs?path=' + encodeURIComponent(to))
      path = at.path
      error = ''
    } catch (e) {
      error = (e as Error).message
    }
  }
  async function pick() {
    const p = await pickFolder().catch((e) => (lib.fail(e), null))
    if (p) await go(p)
  }
  async function add(e: Event) {
    e.preventDefault()
    busy = true
    try {
      const { id } = await api<{ id: number }>('/sources', 'POST', { path })
      await lib.meta()
      lib.go({ source: id })
      dialog.close()
    } catch (err) {
      error = (err as Error).message
    }
    busy = false
  }
  onMount(() => {
    dialog.showModal()
    void go('')
  })
</script>

<dialog class="box" bind:this={dialog} {onclose} aria-labelledby="add-title">
  <form onsubmit={add}>
    <h2 id="add-title">加入資料夾</h2>
    <p class="muted">子資料夾會一起加入。檔案留在原位，不會被搬移或修改。</p>
    <label>資料夾路徑<input type="text" bind:value={path} placeholder="例如 D:\素材 或 \\主機\分享" spellcheck="false" /></label>
    {#if desktop}<button type="button" class="btn" onclick={pick}><Icon name="reveal" />用 Windows 視窗選擇…</button>{/if}
    <ul bind:this={list} aria-label="資料夾">
      {#if at.parent != null}<li><button type="button" onclick={() => enter(at.parent!)}><Icon name="parent" />回上一層</button></li>{/if}
      {#each at.dirs as d (d.path)}<li><button type="button" onclick={() => enter(d.path)}><Icon name={at.parent == null ? 'drive' : 'folder'} /><span class="ellipsis">{d.name}</span></button></li>{:else}<li class="muted none">沒有子資料夾</li>{/each}
    </ul>
    <div role="alert">{#if error}<p class="err"><Icon name="warn" />{error}</p>{/if}</div>
    <div class="end">
      <button type="button" class="btn" onclick={() => dialog.close()}>取消</button>
      <button class="btn primary" disabled={busy || !path.trim()}>加入這個資料夾</button>
    </div>
  </form>
</dialog>

<style>
  dialog { width: min(520px, 92vw); }
  form { display: grid; gap: 10px; }
  p { margin: 0; }
  label { display: grid; gap: 4px; }
  ul { list-style: none; margin: 0; padding: 4px; height: 260px; overflow-y: auto; border: 1px solid var(--line); border-radius: 6px; }
  li button { display: flex; align-items: center; gap: 9px; width: 100%; min-height: 30px; padding: 3px 8px; border-radius: 4px; }
  li button :global(svg) { color: var(--muted); }
  li button:hover { background: var(--raised); }
  .none { padding: 4px 8px; }
  .err { color: var(--danger); display: flex; align-items: center; gap: 7px; }
</style>
