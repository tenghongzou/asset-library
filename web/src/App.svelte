<script lang="ts">
  import { onMount } from 'svelte'
  import AddSource from './AddSource.svelte'
  import Grid from './Grid.svelte'
  import Inspector from './Inspector.svelte'
  import Sidebar from './Sidebar.svelte'
  import Toolbar from './Toolbar.svelte'
  import Viewer from './Viewer.svelte'
  import { count } from './api'
  import { listenDrops } from './desktop'
  import { lib } from './lib.svelte'

  let adding = $state(false)
  let size = $state(Number(localStorage.getItem('tile')) || 190)
  $effect(() => localStorage.setItem('tile', String(size)))

  onMount(() => {
    void lib.reload()
    void lib.meta()
    void lib.poll()
    listenDrops()
  })

  const scanned = $derived(lib.status.scans.reduce((n, s) => n + s.files, 0))
</script>

<div class="layout">
  <Sidebar onadd={() => (adding = true)} />
  <main>
    <Toolbar bind:size />
    <Grid {size} onadd={() => (adding = true)} />
    <footer class="muted num" aria-live="off">
      <span>{count(lib.total)} 個素材{lib.selected.size ? `，已選 ${count(lib.selected.size)} 個` : ''}</span>
      {#if lib.status.scans.length}<span>掃描中，已找到 {count(scanned)} 個</span>{/if}
      {#if lib.status.pending}<span>還有 {count(lib.status.pending)} 個等待產生預覽</span>{/if}
      {#if !lib.status.ffmpeg}<span class="warn">找不到 ffmpeg，影片與音訊沒有預覽</span>{/if}
    </footer>
  </main>
  <Inspector />
</div>

{#if adding}<AddSource onclose={() => (adding = false)} />{/if}
{#if lib.incoming}<div class="incoming">放開後，將資料夾加入素材庫</div>{/if}
{#if lib.opened}<Viewer />{/if}
<div class={["toast", { show: lib.toast }]} role="status">{lib.toast}</div>

<style>
  .layout { display: grid; grid-template-columns: 236px minmax(0, 1fr) 300px; height: 100%; }
  main { display: grid; grid-template-rows: auto minmax(0, 1fr) auto; min-width: 0; min-height: 0; }
  footer { display: flex; gap: 18px; padding: 5px 14px; border-top: 1px solid var(--line); font-size: 12px; min-height: 29px; }
  .warn { color: var(--danger); }
  .incoming {
    position: fixed; inset: 10px; z-index: 40; display: grid; place-items: center; pointer-events: none;
    border: 2px dashed var(--accent); border-radius: 8px; background: color-mix(in srgb, var(--bg) 85%, transparent); font-size: 18px;
  }
  .toast {
    position: fixed; left: 50%; bottom: 44px; translate: -50% 0; max-width: min(560px, 90vw); z-index: 30;
    background: var(--text); color: var(--bg); padding: 8px 16px; border-radius: 6px; visibility: hidden;
  }
  .toast.show { visibility: visible; }
  @media (max-width: 1000px) {
    .layout { grid-template-columns: 200px minmax(0, 1fr) 250px; }
  }
</style>
