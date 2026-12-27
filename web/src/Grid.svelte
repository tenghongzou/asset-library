<script lang="ts">
  import { untrack } from 'svelte'
  import Icon, { kindIcon, type IconName } from './Icon.svelte'
  import { bytes, clock, count, kindName, type Item } from './api'
  import { desktop, dragOut } from './desktop'
  import { DRAG, lib } from './lib.svelte'
  import { assetMenu, openMenu } from './menus'

  let { size, onadd }: { size: number; onadd: () => void } = $props()
  const PAD = 12
  const CAPTION = 42

  let box = $state<HTMLDivElement>()
  let width = $state(800)
  let height = $state(600)
  let top = $state(0)

  const cols = $derived(Math.max(1, Math.floor((width - PAD * 2) / size)))
  const cell = $derived((width - PAD * 2) / cols)
  const rowH = $derived(Math.round(cell * 0.78) + CAPTION)
  const rows = $derived(Math.ceil(lib.total / cols))
  const first = $derived(Math.max(0, Math.floor((top - PAD) / rowH) - 2) * cols)
  const last = $derived(Math.min(lib.total, (Math.ceil((top + height) / rowH) + 2) * cols))
  const cells = $derived.by(() => {
    const v = Array.from({ length: Math.max(0, last - first) }, (_, i) => first + i)
    // 焦點項目捲出畫面後仍要留在 DOM，aria-activedescendant 才有對象
    const c = lib.cursor
    if (c >= 0 && c < lib.total && (c < first || c >= last)) v.push(c)
    return v
  })

  $effect(() => {
    void lib.total
    void lib.need(first, last)
  })
  // 換了篩選條件就回到最上面
  $effect(() => {
    void lib.filter
    box?.scrollTo(0, 0)
  })
  // 使用者移動焦點時，把焦點項目捲進畫面
  $effect(() => {
    void lib.moved
    untrack(reveal)
  })
  function reveal() {
    if (lib.cursor < 0 || !box) return
    const y = PAD + Math.floor(lib.cursor / cols) * rowH
    if (y < box.scrollTop) box.scrollTop = y - PAD
    else if (y + rowH > box.scrollTop + box.clientHeight) box.scrollTop = y + rowH - box.clientHeight + PAD
  }

  function key(e: KeyboardEvent) {
    const ctrl = e.ctrlKey || e.metaKey
    const page = Math.max(1, Math.floor(height / rowH)) * cols
    const at = lib.cursor
    const to = {
      ArrowLeft: at - 1, ArrowRight: at + 1, ArrowUp: at - cols, ArrowDown: at + cols,
      PageUp: Math.max(at % cols, at - page), PageDown: Math.min(lib.total - 1, at + page), Home: 0, End: lib.total - 1,
    }[e.key]
    if (to != null) {
      e.preventDefault()
      const i = at < 0 ? 0 : to
      if (i < 0 || i >= lib.total) return
      if (ctrl && !e.shiftKey) void lib.focus(i)
      else void lib.select(i, e.shiftKey ? 'range' : 'one')
    } else if (ctrl && (e.key === 'Enter' || e.key === ' ') && at >= 0) {
      e.preventDefault()
      void lib.select(at, 'toggle')
    } else if ((e.key === 'Enter' || e.key === ' ') && lib.cursor >= 0) {
      e.preventDefault()
      open()
    } else if (ctrl && e.key === 'a') {
      e.preventDefault()
      void lib.selectAll()
    } else if (/^[0-5]$/.test(e.key) && lib.selected.size && !e.ctrlKey && !e.altKey) {
      void lib.rate(lib.selected, Number(e.key))
    } else if (e.key === 'Escape' && !lib.drawer) {
      lib.selected = new Set()
    }
  }
  async function open() {
    // 檢視器與詳細資料都以選取的素材為準
    if (!lib.current) return
    if (lib.selected.size !== 1 || !lib.selected.has(lib.current.id)) await lib.select(lib.cursor)
    lib.opened = true
  }
  function focused() {
    if (lib.cursor < 0 && lib.total && box?.matches(':focus-visible')) void lib.focus(0)
  }
  async function menu(e: MouseEvent) {
    const tile = (e.target as HTMLElement).closest<HTMLElement>('.tile') ?? (lib.cursor >= 0 && e.button !== 2 ? document.getElementById(`t${lib.cursor}`) : null)
    e.preventDefault()
    if (!tile) return
    const i = Number(tile.id.slice(1))
    const it = lib.item(i)
    if (!it) return
    if (!lib.selected.has(it.id)) await lib.select(i)
    openMenu(e, assetMenu(it), tile)
  }
  function click(e: MouseEvent, i: number) {
    void lib.select(i, e.shiftKey ? 'range' : e.ctrlKey || e.metaKey ? 'toggle' : 'one')
  }
  function drag(e: DragEvent, it: Item, i: number) {
    if (!lib.selected.has(it.id)) void lib.select(i)
    if (desktop) {
      e.preventDefault()
      void dragOut([...lib.selected])
      return
    }
    e.dataTransfer!.setData(DRAG, JSON.stringify([...lib.selected]))
    e.dataTransfer!.effectAllowed = 'copy'
  }
  function fact(it: Item): string {
    if (it.duration && it.kind !== 'image') return clock(it.duration)
    if (it.width) return `${it.width}×${it.height}`
    return bytes(it.size)
  }
  const label = { 0: '處理中', 2: '沒有預覽', 3: '無法預覽', 4: '只在雲端' } as Record<number, string>
  const mark = { 0: 'wait', 3: 'warn', 4: 'cloud' } as Record<number, IconName>
  /** 給螢幕報讀程式：圖示與版面代表的資訊都要說出來 */
  const spoken = (it: Item) =>
    [it.name, kindName(it.kind), fact(it), it.rating && `${it.rating} 星`, label[it.thumb]].filter(Boolean).join('，')

  const empty = $derived.by(() => {
    if (!lib.loaded || lib.total) return ''
    if (!lib.sources.length) return 'new'
    const f = lib.filter
    if (lib.status.scans.length) return '正在掃描資料夾'
    const alone = !f.q && !f.kind && !f.rating && f.source == null
    if (alone && f.collection != null && !f.view && !f.tags.length) return '這個收藏集還是空的'
    if (alone && f.view === 'untagged') return '所有素材都有標籤了'
    return '沒有符合條件的素材'
  })
</script>

<div class="wrap">
{#if empty}
  <div class="empty">
    {#if empty === 'new'}
      <img src="/icon.svg" alt="" width="72" height="72" />
      <p>還沒有任何素材</p>
      <p class="muted">選一個放素材的資料夾{desktop ? '，或直接拖進來' : ''}。檔案會留在原位，這裡只建立索引。</p>
      <button class="btn primary" onclick={onadd}><Icon name="folderPlus" />加入資料夾</button>
    {:else}
      <p>{empty}</p>
      {#if empty === '這個收藏集還是空的'}
        <p class="muted">把素材拖到左側的收藏集，或在素材上按右鍵加入。</p>
      {:else if empty === '沒有符合條件的素材'}
        <button class="btn" onclick={() => lib.go({})}>清除條件</button>
      {/if}
    {/if}
  </div>
{/if}
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div class="scroll" bind:this={box} bind:clientWidth={width} bind:clientHeight={height}
  onscroll={() => (top = box!.scrollTop)} onkeydown={key} onfocus={focused} oncontextmenu={menu} tabindex={lib.total ? 0 : -1} role="listbox" aria-label={`素材，共 ${count(lib.total)} 個`}
  aria-multiselectable="true" aria-activedescendant={lib.cursor >= 0 ? `t${lib.cursor}` : undefined}>
  <div style:height="{rows * rowH + PAD * 2}px" role="presentation">
    {#each cells as i (i)}
      {const it = $derived(lib.item(i))}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div class={["tile", { cursor: i === lib.cursor }]} id={`t${i}`} role="option" tabindex="-1" aria-selected={it ? lib.selected.has(it.id) : false}
        aria-label={it ? spoken(it) : '載入中'} aria-setsize={lib.total} aria-posinset={i + 1}
        draggable={!!it}
        style:width="{cell}px" style:height="{rowH}px"
        style:transform="translate({PAD + (i % cols) * cell}px, {PAD + Math.floor(i / cols) * rowH}px)"
        onclick={(e) => { box!.focus({ preventScroll: true }); click(e, i) }}
        ondblclick={() => void open()}
        ondragstart={(e) => it && drag(e, it, i)}>
        {#if it}
          <div class="pic">
            {#if it.thumb === 1 && it.print}
              <img src={`/api/thumbs/${it.print}`} alt="" loading="lazy" decoding="async" draggable="false" />
            {:else}
              <span class="none"><Icon name={kindIcon(it.kind)} size={32} /><b>{it.ext.toUpperCase()}</b><span class={['state', { bad: it.thumb === 3 }]}>{#if mark[it.thumb]}<Icon name={mark[it.thumb]} size={13} />{/if}{label[it.thumb] ?? ''}</span></span>
            {/if}
            {#if lib.selected.size > 1 && lib.selected.has(it.id)}<span class="tick"><Icon name="check" size={13} /></span>{/if}
          </div>
          <div class="cap">
            <div class="ellipsis" title={it.name}>{it.name}</div>
            <div class="sub muted num"><span class="fact">{#if it.kind !== 'image'}<Icon name={kindIcon(it.kind)} size={13} />{/if}{fact(it)}</span>{#if it.rating}<span class="stars">{'★'.repeat(it.rating)}</span>{/if}</div>
          </div>
        {/if}
      </div>
    {/each}
  </div>
</div>
</div>

<style>
  .wrap { position: relative; min-height: 0; display: grid; }
  .scroll { position: relative; overflow-y: scroll; min-height: 0; }
  .scroll:focus-visible { outline: none; }
  .tile { position: absolute; top: 0; left: 0; padding: 4px; display: flex; flex-direction: column; cursor: default; user-select: none; }
  .pic {
    flex: 1; min-height: 0; position: relative; display: grid; place-items: center; border-radius: 4px; overflow: hidden;
    background: var(--check); outline-offset: 1px;
  }
  .tile:hover .pic { outline: 1px solid var(--control); }
  /* 內側留一圈底色，選取框才不會和圖片混在一起 */
  .tile[aria-selected='true'] .pic::after {
    content: ''; position: absolute; inset: 0; border-radius: 4px; border: 3px solid var(--accent); box-shadow: inset 0 0 0 2px var(--bg);
  }
  .tile[aria-selected='true'] .cap { background: var(--raised); border-radius: 0 0 4px 4px; }
  .scroll:focus-visible .cursor .pic { outline: 2px solid var(--text); }
  img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; }
  .none { display: grid; justify-items: center; gap: 4px; color: var(--muted); font-size: 12px; }
  .none b { font-size: 13px; font-weight: 600; color: var(--text); }
  .state { display: inline-flex; align-items: center; gap: 4px; }
  .bad { color: var(--danger); }
  .tick { position: absolute; z-index: 1; left: 8px; top: 8px; width: 20px; height: 20px; display: grid; place-items: center; border-radius: 50%; background: var(--accent); color: var(--accent-ink); }
  .cap { height: 38px; padding: 3px 5px 0; font-size: 12px; line-height: 1.4; }
  .sub { display: flex; justify-content: space-between; }
  .fact { display: inline-flex; align-items: center; gap: 5px; }
  .stars { color: var(--accent); }
  .empty { position: absolute; inset: 0; z-index: 1; display: grid; place-content: center; justify-items: center; gap: 8px; text-align: center; padding: 24px; }
  .empty p { margin: 0; }
  .empty p:not(.muted) { font-size: 18px; }
  .empty img { position: static; width: 72px; height: 72px; margin-bottom: 8px; }
  .empty .btn { margin-top: 8px; }
  @media (forced-colors: active) {
    .tile[aria-selected='true'] .pic::after { border-color: Highlight; }
    .tick { background: Highlight; color: HighlightText; forced-color-adjust: none; }
  }
</style>
