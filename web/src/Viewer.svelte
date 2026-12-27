<script lang="ts">
  import { onMount } from 'svelte'
  import Icon from './Icon.svelte'
  import { api, count, type Detail } from './api'
  import { lib } from './lib.svelte'

  let dialog: HTMLDialogElement
  let d = $state.raw<Detail | null>(null)
  let failed = $state(false)
  const it = $derived(lib.item(lib.cursor))
  const id = $derived(it?.id)

  onMount(() => dialog.showModal())
  $effect(() => {
    if (id == null) return
    let stale = false
    failed = false
    api<Detail>(`/assets/${id}`).then((r) => { if (!stale) d = r }).catch((e) => lib.fail(e))
    return () => { stale = true }
  })
  function move(by: number) {
    const to = lib.cursor + by
    if (to < 0 || to >= lib.total) return
    void lib.need(to, to)
    void lib.select(to)
  }
  function key(e: KeyboardEvent) {
    // 焦點在播放器上時，方向鍵與空白鍵留給播放器
    if (e.target instanceof HTMLMediaElement) return
    if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
      e.preventDefault()
      move(e.key === 'ArrowLeft' ? -1 : 1)
    } else if (e.key === ' ' && e.target === dialog) {
      e.preventDefault()
      dialog.close()
    } else if (/^[0-5]$/.test(e.key) && it) {
      void lib.batch([it.id], { rating: Number(e.key) })
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<dialog bind:this={dialog} onclose={() => (lib.opened = false)} onkeydown={key} aria-label="放大檢視" tabindex="-1">
  <header>
    <span class="ellipsis">{it?.name ?? ''}</span>
    <span class="muted num">{count(lib.cursor + 1)} / {count(lib.total)}</span>
    <button class="icon" aria-label="上一個" title="上一個（←）" disabled={lib.cursor <= 0} onclick={() => move(-1)}><Icon name="left" /></button>
    <button class="icon" aria-label="下一個" title="下一個（→）" disabled={lib.cursor >= lib.total - 1} onclick={() => move(1)}><Icon name="right" /></button>
    <button class="icon" aria-label="關閉" title="關閉（Esc）" onclick={() => dialog.close()}><Icon name="close" /></button>
  </header>
  <div class="stage">
    {#if d && d.id === id}
      {#key d.id}
        {#if d.status === 'missing' || failed}
          <div class="msg">
            <p>{d.status === 'missing' ? '原位置已找不到這個檔案' : d.kind === 'video' || d.kind === 'audio' ? '瀏覽器不支援播放這種編碼' : '無法顯示這個檔案'}</p>
            {#if d.status !== 'missing'}<button class="btn" onclick={() => api(`/assets/${d!.id}/open`, 'POST').catch((e) => lib.fail(e))}>用預設程式開啟</button>{/if}
          </div>
        {:else if d.kind === 'video'}
          <!-- svelte-ignore a11y_media_has_caption -->
          <video src={`/api/assets/${d.id}/file`} controls autoplay onerror={() => (failed = true)}></video>
        {:else if d.kind === 'audio'}
          <div class="audio">
            {#if d.thumb === 1}<img src={`/api/thumbs/${d.print}`} alt="" />{/if}
            <audio src={`/api/assets/${d.id}/file`} controls autoplay onerror={() => (failed = true)}></audio>
          </div>
        {:else if d.thumb === 1}
          <img class="full" src={`/api/assets/${d.id}/${d.native ? 'file' : 'preview'}`} alt={d.name} onerror={() => (failed = true)} />
        {:else}
          <div class="msg"><p>這種格式沒有預覽</p><button class="btn" onclick={() => api(`/assets/${d!.id}/open`, 'POST').catch((e) => lib.fail(e))}>用預設程式開啟</button></div>
        {/if}
      {/key}
    {/if}
  </div>
</dialog>

<style>
  dialog { width: 100vw; height: 100vh; max-width: none; max-height: none; border: 0; padding: 0; background: var(--bg); color: var(--text); outline: none; }
  dialog[open] { display: grid; grid-template-rows: auto minmax(0, 1fr); }
  header { display: flex; align-items: center; gap: 8px; padding: 7px 12px; border-bottom: 1px solid var(--line); }
  header .ellipsis { flex: 1; }
  .stage { display: grid; place-items: center; min-height: 0; padding: 14px; }
  .full, video { max-width: 100%; max-height: 100%; min-height: 0; object-fit: contain; }
  .stage > * { max-height: calc(100vh - 72px); }
  .full { background: repeating-conic-gradient(var(--check) 0 25%, transparent 0 50%) 0 0 / 20px 20px; }
  .audio { display: grid; gap: 16px; width: min(720px, 90vw); }
  .audio img, audio { width: 100%; }
  .msg { display: grid; justify-items: center; gap: 12px; }
  .msg p { margin: 0; font-size: 16px; }
</style>
