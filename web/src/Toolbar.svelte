<script lang="ts">
  import Conditions from './Conditions.svelte'
  import Icon, { kindIcon } from './Icon.svelte'
  import Stars from './Stars.svelte'
  import { KINDS, count } from './api'
  import { lib } from './lib.svelte'

  let { size = $bindable() }: { size: number } = $props()
  let q = $state('')
  let timer = 0
  let box: HTMLInputElement

  // 從側邊欄切換位置時會清掉搜尋字，輸入框要跟著清
  $effect(() => {
    if (lib.filter.q === '') q = ''
  })
  function type(e: Event) {
    // 注音選字途中的半成品不搜尋，選完字再查
    if ((e as InputEvent).isComposing) return
    clearTimeout(timer)
    timer = window.setTimeout(() => q !== lib.filter.q && lib.set({ q }), 200)
  }
  function hotkey(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key === 'f' && !lib.opened) {
      e.preventDefault()
      box.select()
    }
  }
  const total = $derived(new Map(lib.facets.kinds.map((k) => [k.kind, k.count])))
</script>

<svelte:window onkeydown={hotkey} />

<header>
  <div class="row top">
    {#if lib.tiny}
      <button class="icon big" title="資料夾、收藏集與標籤" aria-label="開啟側邊欄" aria-expanded={lib.drawer === 'nav'} onclick={() => (lib.drawer = lib.drawer === 'nav' ? '' : 'nav')}><Icon name="menu" size={18} /></button>
    {/if}
    <label class="search">
      <Icon name="search" />
      <input type="search" bind:this={box} bind:value={q} oninput={type} oncompositionend={type} aria-label="搜尋"
        placeholder={lib.filter.source != null || lib.filter.collection != null ? '在目前位置搜尋' : '搜尋檔名、資料夾、標籤、備註'} />
    </label>
    <div class="tools">
      <select aria-label="排序方式" value={lib.filter.sort} onchange={(e) => lib.set({ sort: e.currentTarget.value, asc: e.currentTarget.value === 'name' })}>
        <option value="added">加入時間</option>
        <option value="date">拍攝／修改時間</option>
        <option value="name">檔名</option>
        <option value="size">檔案大小</option>
        <option value="rating">評分</option>
      </select>
      <button class="icon big" onclick={() => lib.set({ asc: !lib.filter.asc })} title={lib.filter.asc ? '目前由小到大' : '目前由大到小'} aria-label={`切換排序方向，${lib.filter.asc ? '目前由小到大' : '目前由大到小'}`}>
        <Icon name={lib.filter.asc ? 'up' : 'down'} size={18} />
      </button>
      <input class="size" type="range" min="110" max="340" step="10" bind:value={size} aria-label="縮圖大小" title="縮圖大小" />
      <button class="icon big" title="快速鍵" aria-label="快速鍵" onclick={() => (lib.help = true)}><Icon name="help" size={18} /></button>
      <button class="icon big" title={lib.details ? '收起詳細資料' : '顯示詳細資料'} aria-label="詳細資料" aria-pressed={lib.details} onclick={() => lib.toggleDetails()}><Icon name="details" size={18} /></button>
    </div>
  </div>
  <div class="row">
    <div class="kinds" role="group" aria-label="素材類型">
      <button aria-pressed={!lib.filter.kind} onclick={() => lib.set({ kind: '' })}>全部類型</button>
      {#each KINDS as [id, name] (id)}
        {#if total.get(id) || lib.filter.kind === id}
          <button aria-pressed={lib.filter.kind === id} title={`共 ${count(total.get(id) ?? 0)} 個`} onclick={() => lib.set({ kind: lib.filter.kind === id ? '' : id })}><Icon name={kindIcon(id)} />{name}</button>
        {/if}
      {/each}
    </div>
    <span class="rate"><span class="muted">至少</span><Stars value={lib.filter.rating} label="最低評分" onset={(rating) => lib.set({ rating })} /></span>
  </div>
  <Conditions />
</header>

<style>
  header { border-bottom: 1px solid var(--line); padding: 10px 14px 8px; display: grid; gap: 8px; min-width: 0; }
  .row { display: flex; align-items: center; flex-wrap: wrap; gap: 6px 8px; min-width: 0; }
  .search { flex: 1 1 200px; min-width: 0; position: relative; display: flex; align-items: center; }
  .search > :global(svg) { position: absolute; left: 9px; color: var(--muted); pointer-events: none; }
  .search input { padding-left: 32px; }
  .tools { display: flex; align-items: center; gap: 4px; min-width: 0; }
  select { width: auto; }
  .size { width: 96px; min-width: 50px; margin: 0 4px; accent-color: var(--accent); }
  .kinds { display: flex; flex-wrap: wrap; gap: 4px; flex: 1 1 auto; min-width: 0; }
  .kinds button { display: flex; align-items: center; gap: 6px; height: 28px; padding: 0 9px; border-radius: 6px; color: var(--muted); white-space: nowrap; }
  .kinds button:hover { color: var(--text); }
  .kinds button[aria-pressed='true'] { background: var(--raised); color: var(--text); }
  .kinds button[aria-pressed='true'] :global(svg) { color: var(--accent); }
  .rate { display: inline-flex; align-items: center; gap: 6px; white-space: nowrap; }
</style>
