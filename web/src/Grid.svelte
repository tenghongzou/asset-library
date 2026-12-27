<script lang="ts">
  import { bytes, clock, kindName, type Item } from './api'
  import { desktop, dragOut } from './desktop'
  import { DRAG, lib } from './lib.svelte'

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
  const cells = $derived(Array.from({ length: Math.max(0, last - first) }, (_, i) => first + i))

  $effect(() => {
    void lib.total
    void lib.need(first, last)
  })
  // 換了篩選條件就回到最上面
  $effect(() => {
    void lib.filter
    box?.scrollTo(0, 0)
  })
  // 用鍵盤移動時，把焦點項目捲進畫面
  $effect(() => {
    if (lib.cursor < 0 || !box) return
    const y = PAD + Math.floor(lib.cursor / cols) * rowH
    if (y < box.scrollTop) box.scrollTop = y - PAD
    else if (y + rowH > box.scrollTop + box.clientHeight) box.scrollTop = y + rowH - box.clientHeight + PAD
  })

  function key(e: KeyboardEvent) {
    const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -cols, ArrowDown: cols }[e.key]
    if (step) {
      e.preventDefault()
      const to = lib.cursor < 0 ? 0 : lib.cursor + step
      if (to >= 0 && to < lib.total) void lib.select(to, e.shiftKey ? 'range' : 'one')
    } else if ((e.key === 'Enter' || e.key === ' ') && lib.cursor >= 0) {
      e.preventDefault()
      lib.opened = true
    } else if ((e.ctrlKey || e.metaKey) && e.key === 'a') {
      e.preventDefault()
      void lib.selectAll()
    } else if (/^[0-5]$/.test(e.key) && lib.selected.size && !e.ctrlKey && !e.altKey) {
      void lib.batch(lib.selected, { rating: Number(e.key) })
    } else if (e.key === 'Escape') {
      lib.selected = new Set()
    }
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
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div class="scroll" bind:this={box} bind:clientWidth={width} bind:clientHeight={height}
  onscroll={() => (top = box!.scrollTop)} onkeydown={key} tabindex="0" role="listbox" aria-label="素材"
  aria-multiselectable="true" aria-activedescendant={lib.cursor >= 0 ? `t${lib.cursor}` : undefined}>
  {#if lib.loaded && !lib.total}
    <div class="empty">
      {#if !lib.sources.length}
        <p>還沒有任何素材</p>
        <p class="muted">選一個放素材的資料夾{desktop ? '，或直接拖進來' : ''}。檔案會留在原位，這裡只建立索引。</p>
        <button class="btn primary" onclick={onadd}>加入資料夾</button>
      {:else if lib.status.scans.length}
        <p>正在掃描資料夾</p>
      {:else}
        <p>沒有符合條件的素材</p>
        <button class="btn" onclick={() => lib.go({})}>清除條件</button>
      {/if}
    </div>
  {/if}
  <div style:height="{rows * rowH + PAD * 2}px" role="presentation">
    {#each cells as i (i)}
      {const it = $derived(lib.item(i))}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div class={["tile", { cursor: i === lib.cursor }]} id={`t${i}`} role="option" tabindex="-1" aria-selected={it ? lib.selected.has(it.id) : false}
        draggable={!!it}
        style:width="{cell}px" style:height="{rowH}px"
        style:transform="translate({PAD + (i % cols) * cell}px, {PAD + Math.floor(i / cols) * rowH}px)"
        onclick={(e) => { box!.focus({ preventScroll: true }); click(e, i) }}
        ondblclick={() => (lib.opened = true)}
        ondragstart={(e) => it && drag(e, it, i)}>
        {#if it}
          <div class="pic">
            {#if it.thumb === 1 && it.print}
              <img src={`/api/thumbs/${it.print}`} alt="" loading="lazy" decoding="async" draggable="false" />
            {:else}
              <span class="none"><b>{it.ext.toUpperCase()}</b>{label[it.thumb] ?? ''}</span>
            {/if}
            {#if it.kind === 'video' || it.kind === 'audio'}<span class="badge">{kindName(it.kind)}</span>{/if}
          </div>
          <div class="cap">
            <div class="ellipsis" title={it.name}>{it.name}</div>
            <div class="sub muted num"><span>{fact(it)}</span>{#if it.rating}<span class="stars" aria-label={`${it.rating} 星`}>{'★'.repeat(it.rating)}</span>{/if}</div>
          </div>
        {/if}
      </div>
    {/each}
  </div>
</div>

<style>
  .scroll { position: relative; overflow-y: scroll; outline-offset: -2px; }
  .scroll:focus-visible { outline: none; }
  .tile { position: absolute; top: 0; left: 0; padding: 4px; display: flex; flex-direction: column; cursor: default; user-select: none; }
  .pic {
    flex: 1; min-height: 0; position: relative; display: grid; place-items: center; border-radius: 4px; overflow: hidden;
    background: var(--check); outline: 2px solid transparent; outline-offset: 0;
  }
  .tile:hover .pic { outline-color: var(--line); }
  .tile[aria-selected='true'] .pic { outline-color: var(--accent); }
  .scroll:focus-visible .cursor .pic { outline-style: solid; outline-color: var(--accent); }
  img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; }
  .none { display: grid; justify-items: center; color: var(--muted); font-size: 12px; }
  .none b { font-size: 17px; font-weight: 600; }
  .badge { position: absolute; left: 6px; bottom: 6px; font-size: 11px; line-height: 1; padding: 3px 6px; border-radius: 3px; background: rgb(0 0 0 / 0.65); color: #fff; }
  .cap { height: 38px; padding: 3px 2px 0; font-size: 12px; line-height: 1.4; }
  .sub { display: flex; justify-content: space-between; }
  .stars { color: var(--accent); }
  .empty { position: absolute; inset: 0; display: grid; place-content: center; justify-items: center; gap: 8px; text-align: center; padding: 24px; }
  .empty p { margin: 0; }
  .empty p:first-child { font-size: 18px; }
  .empty .btn { margin-top: 8px; }
</style>
