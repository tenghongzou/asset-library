<script lang="ts">
  import { onMount } from 'svelte'
  import AddSource from './AddSource.svelte'
  import Ask from './Ask.svelte'
  import Grid from './Grid.svelte'
  import Help from './Help.svelte'
  import Icon from './Icon.svelte'
  import Inspector from './Inspector.svelte'
  import Menu from './Menu.svelte'
  import Sidebar from './Sidebar.svelte'
  import Toast from './Toast.svelte'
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
  function key(e: KeyboardEvent) {
    if (e.key === 'Escape' && lib.drawer && !e.defaultPrevented) lib.drawer = ''
  }

  const scanned = $derived(lib.status.scans.reduce((n, s) => n + s.files, 0))
</script>

<svelte:window bind:innerWidth={lib.width} onkeydown={key} />

<div class={['layout', { narrow: lib.narrow, tiny: lib.tiny, details: lib.details }]}>
  {#if !lib.tiny || lib.drawer === 'nav'}<div class="nav"><Sidebar onadd={() => (adding = true)} /></div>{/if}
  <main>
    <Toolbar bind:size />
    <Grid {size} onadd={() => (adding = true)} />
    <footer class="muted num">
      <span>{count(lib.total)} 個素材{lib.selected.size ? `，已選 ${count(lib.selected.size)} 個` : ''}</span>
      {#if lib.offline}
        <span class="warn"><Icon name="warn" size={14} />連不上素材庫服務，正在重試。若持續發生，請從系統匣結束後重新開啟</span>
      {:else}
        {#if lib.status.scans.length}<span>掃描中，已找到 {count(scanned)} 個</span>{/if}
        {#if lib.status.pending}<span>還有 {count(lib.status.pending)} 個等待產生預覽</span>{/if}
        {#if !lib.status.ffmpeg}<span class="warn"><Icon name="warn" size={14} />找不到 ffmpeg，影片與音訊沒有預覽。安裝後請重新啟動素材庫</span>{/if}
      {/if}
    </footer>
  </main>
  {#if lib.details && !lib.opened}<div class="side"><Inspector /></div>{/if}
</div>

{#if adding}<AddSource onclose={() => (adding = false)} />{/if}
{#if lib.incoming}<div class="incoming"><Icon name="folderPlus" size={40} />放開後，將資料夾加入素材庫</div>{/if}
{#if lib.opened}<Viewer />{/if}
{#if lib.help}<Help />{/if}
{#if lib.question}{#key lib.question}<Ask />{/key}{/if}
{#if lib.menu}{#key lib.menu}<Menu />{/key}{/if}
{#if !lib.opened}<Toast />{/if}
<div class="sr" role="status">{lib.announce}</div>

<style>
  .layout { display: grid; grid-template-rows: minmax(0, 1fr); grid-template-columns: 236px minmax(0, 1fr); height: 100%; position: relative; }
  .layout.details { grid-template-columns: 236px minmax(0, 1fr) 300px; }
  .layout.narrow { grid-template-columns: 200px minmax(0, 1fr); }
  .layout.tiny { grid-template-columns: minmax(0, 1fr); }
  .nav, .side { min-height: 0; display: grid; }
  .narrow .side, .tiny .nav { position: absolute; inset-block: 0; z-index: 20; width: min(300px, calc(100vw - 56px)); box-shadow: 0 0 24px rgb(0 0 0 / 0.4); }
  .narrow .side { right: 0; top: 50px; }
  .tiny .nav { left: 0; top: 50px; }
  main { display: grid; grid-template-rows: auto minmax(0, 1fr) auto; min-width: 0; min-height: 0; }
  footer { display: flex; flex-wrap: wrap; gap: 0 18px; padding: 5px 14px; border-top: 1px solid var(--line); font-size: 12px; min-height: 29px; }
  .warn { color: var(--danger); display: inline-flex; align-items: center; gap: 5px; }
  .incoming {
    position: fixed; inset: 10px; z-index: 40; display: grid; place-content: center; justify-items: center; gap: 12px; pointer-events: none;
    border: 2px dashed var(--accent); border-radius: 8px; background: color-mix(in srgb, var(--bg) 85%, transparent); font-size: 18px;
  }
  .incoming :global(svg) { color: var(--accent); }
</style>
