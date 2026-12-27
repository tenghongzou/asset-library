<script lang="ts">
  import Icon from './Icon.svelte'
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
  function type() {
    clearTimeout(timer)
    timer = window.setTimeout(() => lib.set({ q }), 200)
  }
  function hotkey(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key === 'f') {
      e.preventDefault()
      box.select()
    }
  }
  const total = $derived(new Map(lib.facets.kinds.map((k) => [k.kind, k.count])))
</script>

<svelte:window onkeydown={hotkey} />

<header>
  <div class="row">
    <input type="search" bind:this={box} bind:value={q} oninput={type} aria-label="搜尋"
      placeholder="搜尋檔名、資料夾、標籤、備註" />
    <select aria-label="排序方式" value={lib.filter.sort} onchange={(e) => lib.set({ sort: e.currentTarget.value, asc: e.currentTarget.value === 'name' })}>
      <option value="added">加入時間</option>
      <option value="date">拍攝／修改時間</option>
      <option value="name">檔名</option>
      <option value="size">檔案大小</option>
      <option value="rating">評分</option>
    </select>
    <button class="icon" onclick={() => lib.set({ asc: !lib.filter.asc })} title={lib.filter.asc ? '目前由小到大' : '目前由大到小'} aria-label="切換排序方向">
      <Icon name={lib.filter.asc ? 'up' : 'down'} />
    </button>
    <input class="size" type="range" min="110" max="340" step="10" bind:value={size} aria-label="縮圖大小" title="縮圖大小" />
  </div>
  <div class="row">
    <div class="kinds" role="group" aria-label="素材類型">
      <button aria-pressed={!lib.filter.kind} onclick={() => lib.set({ kind: '' })}>全部類型</button>
      {#each KINDS as [id, name] (id)}
        {#if total.get(id) || lib.filter.kind === id}
          <button aria-pressed={lib.filter.kind === id} title={`共 ${count(total.get(id) ?? 0)} 個`} onclick={() => lib.set({ kind: lib.filter.kind === id ? '' : id })}>{name}</button>
        {/if}
      {/each}
    </div>
    <span class="rate"><span class="muted">至少</span><Stars value={lib.filter.rating} label="最低評分" onset={(rating) => lib.set({ rating })} /></span>
  </div>
</header>

<style>
  header { border-bottom: 1px solid var(--line); padding: 10px 14px 6px; display: grid; gap: 6px; }
  .row { display: flex; align-items: center; gap: 8px; min-width: 0; }
  input[type='search'] { flex: 1; }
  select { width: auto; }
  .size { width: 110px; accent-color: var(--accent); }
  .kinds { display: flex; gap: 2px; flex: 1; min-width: 0; overflow-x: auto; margin-left: -9px; }
  .kinds button { padding: 3px 9px; border-radius: 5px; color: var(--muted); white-space: nowrap; }
  .kinds button:hover { color: var(--text); }
  .kinds button[aria-pressed='true'] { background: var(--raised); color: var(--text); }
  .rate { display: inline-flex; align-items: center; gap: 6px; white-space: nowrap; }
</style>
