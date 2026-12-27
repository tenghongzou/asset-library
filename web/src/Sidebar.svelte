<script lang="ts">
  import Icon from './Icon.svelte'
  import { api, count, when, type Named, type Source } from './api'
  import { DRAG, lib } from './lib.svelte'

  let { onadd }: { onadd: () => void } = $props()

  type Folder = { path: string; count: number }
  let folders = $state.raw<Record<number, Folder[]>>({})
  let open = $state.raw<Set<string>>(new Set())
  let editing = $state('')
  let draft = $state('')
  let creating = $state(false)

  const f = $derived(lib.filter)
  const atAll = $derived(!f.view && f.source == null && f.collection == null && !f.tags.length)
  const scanning = $derived(new Map(lib.status.scans.map((s) => [s.source_id, s])))

  async function toggle(s: Source, path: string) {
    const key = `${s.id}:${path}`
    const next = new Set(open)
    if (!next.delete(key)) {
      next.add(key)
      if (!path) {
        try {
          folders = { ...folders, [s.id]: await api<Folder[]>(`/sources/${s.id}/folders`) }
        } catch (e) {
          lib.fail(e)
        }
      }
    }
    open = next
  }
  /** 只列出已展開的層級 */
  function shown(id: number): (Folder & { depth: number; leaf: boolean })[] {
    const all = folders[id] ?? []
    const parents = new Set(all.map((d) => d.path.slice(0, Math.max(0, d.path.lastIndexOf('/')))))
    return all
      .filter((d) => {
        const parts = d.path.split('/')
        return parts.slice(0, -1).every((_, i) => open.has(`${id}:${parts.slice(0, i + 1).join('/')}`))
      })
      .map((d) => ({ ...d, depth: d.path.split('/').length, leaf: !parents.has(d.path) }))
  }

  function pickTag(e: MouseEvent, id: number) {
    if (e.ctrlKey || e.metaKey) {
      lib.set({ tags: f.tags.includes(id) ? f.tags.filter((t) => t !== id) : [...f.tags, id] })
    } else {
      lib.go({ tags: [id] })
    }
  }
  function drop(e: DragEvent, key: string) {
    e.preventDefault()
    lib.over = ''
    const raw = e.dataTransfer!.getData(DRAG)
    if (raw) lib.dropOn(key, JSON.parse(raw))
  }
  function hover(e: DragEvent, key: string) {
    if (!e.dataTransfer!.types.includes(DRAG)) return
    e.preventDefault()
    lib.over = key
  }
  function edit(key: string, name: string) {
    editing = key
    draft = name
  }
  async function rename(url: string) {
    if (!editing) return
    editing = ''
    if (draft.trim()) await lib.run(() => api(url, 'PATCH', { name: draft }))
  }
  async function create() {
    if (!creating) return
    creating = false
    if (draft.trim()) await lib.run(() => api('/collections', 'POST', { name: draft }))
  }
  async function remove(url: string, ask: string) {
    if (confirm(ask) && (await lib.run(() => api(url, 'DELETE')))) lib.go({})
  }
  function keys(e: KeyboardEvent) {
    if (e.key === 'Enter') (e.currentTarget as HTMLInputElement).blur()
    if (e.key === 'Escape') {
      editing = ''
      creating = false
    }
  }
  const focus = (el: HTMLInputElement) => el.select()
</script>

{#snippet namedRow(kind: 'tag' | 'collection', n: Named, active: boolean, pick: (e: MouseEvent) => void)}
  {const key = $derived(`${kind}:${n.id}`)}
  {const url = $derived(kind === 'tag' ? `/tags/${n.id}` : `/collections/${n.id}`)}
  <li class={["row", { active, over: lib.over === key }]} data-drop={key} ondragover={(e) => hover(e, key)} ondragleave={() => (lib.over = '')} ondrop={(e) => drop(e, key)}>
    {#if editing === key}
      <input type="text" aria-label="新名稱" bind:value={draft} {@attach focus} onkeydown={keys} onblur={() => rename(url)} />
    {:else}
      <button class="pick" aria-current={active} onclick={pick}><span class="ellipsis">{n.name}</span><span class="n num">{count(n.count)}</span></button>
      <span class="tools">
        <button class="icon" title="改名" aria-label={`改名：${n.name}`} onclick={() => edit(key, n.name)}><Icon name="edit" /></button>
        <button class="icon" title="刪除" aria-label={`刪除：${n.name}`} onclick={() => remove(url, `刪除「${n.name}」？素材檔案不受影響。`)}><Icon name="trash" /></button>
      </span>
    {/if}
  </li>
{/snippet}

<nav aria-label="素材庫">
  <ul>
    <li class={["row", { active: atAll }]}><button class="pick" aria-current={atAll} onclick={() => lib.go({})}>所有素材</button></li>
    <li class={["row", { active: f.view === 'untagged' }]}><button class="pick" onclick={() => lib.go({ view: 'untagged' })}>未加標籤</button></li>
    {#if lib.facets.failed}
      <li class={["row", { active: f.view === 'failed' }]}>
        <button class="pick" onclick={() => lib.go({ view: 'failed' })}>無法預覽<span class="n num">{count(lib.facets.failed)}</span></button>
        <span class="tools"><button class="icon" title="全部重試" aria-label="全部重試" onclick={() => lib.run(() => api('/assets/retry', 'POST'), '已重新排入處理')}><Icon name="refresh" /></button></span>
      </li>
    {/if}
    {#if lib.facets.missing}
      <li class={["row", { active: f.view === 'missing' }]}><button class="pick" onclick={() => lib.go({ view: 'missing' })}>找不到檔案<span class="n num">{count(lib.facets.missing)}</span></button></li>
    {/if}
  </ul>

  <section>
    <header><h2>資料夾</h2><button class="icon" title="加入資料夾" aria-label="加入資料夾" onclick={onadd}><Icon name="plus" /></button></header>
    <ul>
      {#each lib.sources as s (s.id)}
        {const run = $derived(scanning.get(s.id))}
        {const active = $derived(f.source === s.id && !f.folder)}
        <li class={["row", { active }]}>
          <button class={["twist", { open: open.has(`${s.id}:`) }]} aria-label={`展開 ${s.name}`} aria-expanded={open.has(`${s.id}:`)} onclick={() => toggle(s, '')}><Icon name="right" /></button>
          <button class="pick" title={s.root} onclick={() => lib.go({ source: s.id })}><span class="ellipsis">{s.name}</span><span class="n num">{count(run?.running ? run.files : s.count)}</span></button>
          <span class="tools">
            <button class="icon" title={s.last_scan_at ? `重新掃描（上次 ${when(s.last_scan_at)}）` : '重新掃描'} aria-label={`重新掃描 ${s.name}`} disabled={!!run} onclick={() => lib.run(() => api(`/sources/${s.id}/scan`, 'POST'), '開始掃描')}><Icon name="refresh" /></button>
            <button class="icon" title="移除" aria-label={`移除 ${s.name}`} onclick={() => remove(`/sources/${s.id}`, `從素材庫移除「${s.name}」？\n\n原始檔案不會被刪除，但這個資料夾內素材的標籤、評分與備註會一併清除。`)}><Icon name="trash" /></button>
          </span>
        </li>
        {#if s.last_error}<li class={["note", { bad: !s.online }]}>{s.last_error}</li>{/if}
        {#if open.has(`${s.id}:`)}
          {#each shown(s.id) as d (d.path)}
            <li class={["row", { active: f.source === s.id && f.folder === d.path }]} style:padding-left="{d.depth * 14}px">
              {#if d.leaf}<span class="twist"></span>{:else}
                <button class={["twist", { open: open.has(`${s.id}:${d.path}`) }]} aria-label={`展開 ${d.path}`} aria-expanded={open.has(`${s.id}:${d.path}`)} onclick={() => toggle(s, d.path)}><Icon name="right" /></button>
              {/if}
              <button class="pick" title={d.path} onclick={() => lib.go({ source: s.id, folder: d.path })}><span class="ellipsis">{d.path.split('/').pop()}</span><span class="n num">{count(d.count)}</span></button>
            </li>
          {/each}
        {/if}
      {:else}
        <li class="note">按 + 加入放素材的資料夾</li>
      {/each}
    </ul>
  </section>

  <section>
    <header><h2>收藏集</h2><button class="icon" title="新增收藏集" aria-label="新增收藏集" onclick={() => { creating = true; draft = '' }}><Icon name="plus" /></button></header>
    <ul>
      {#if creating}
        <li class="row"><input type="text" placeholder="收藏集名稱" aria-label="收藏集名稱" bind:value={draft} {@attach focus} onkeydown={keys} onblur={create} /></li>
      {/if}
      {#each lib.facets.collections as c (c.id)}
        {@render namedRow('collection', c, f.collection === c.id, () => lib.go({ collection: c.id }))}
      {:else}
        {#if !creating}<li class="note">把素材拖到收藏集就能加入</li>{/if}
      {/each}
    </ul>
  </section>

  <section>
    <header><h2>標籤</h2></header>
    <ul>
      {#each lib.facets.tags as t (t.id)}
        {@render namedRow('tag', t, f.tags.includes(t.id), (e) => pickTag(e, t.id))}
      {:else}
        <li class="note">選取素材後，在右側輸入標籤</li>
      {/each}
    </ul>
    {#if lib.facets.tags.length > 1}<p class="note">按住 Ctrl 可同時選多個標籤</p>{/if}
  </section>
</nav>

<style>
  nav { background: var(--panel); border-right: 1px solid var(--line); overflow-y: auto; padding: 10px 8px 24px; }
  ul { list-style: none; margin: 0; padding: 0; }
  section { margin-top: 18px; }
  header { display: flex; align-items: center; justify-content: space-between; padding: 0 2px 2px 8px; min-height: 26px; }
  .row { display: flex; align-items: center; border-radius: 5px; min-height: 28px; position: relative; }
  .row:hover { background: var(--raised); }
  .row.active { background: var(--raised); box-shadow: inset 2px 0 var(--accent); }
  .row.over { outline: 2px solid var(--accent); }
  .pick { flex: 1; min-width: 0; display: flex; gap: 8px; justify-content: space-between; padding: 3px 8px; }
  .n { color: var(--muted); font-size: 12px; line-height: 21px; }
  .tools { display: none; }
  .row:hover .tools, .row:focus-within .tools { display: flex; }
  .row:hover:has(.tools) .n, .row:focus-within:has(.tools) .n { display: none; }
  .twist { width: 20px; height: 24px; flex: none; display: grid; place-items: center; color: var(--muted); margin-right: -6px; }
  .twist :global(svg) { width: 12px; transition: rotate 0.12s; }
  .twist.open :global(svg) { rotate: 90deg; }
  .note { color: var(--muted); font-size: 12px; padding: 2px 8px; margin: 0; }
  .note.bad { color: var(--danger); }
  @media (prefers-reduced-motion: reduce) { .twist :global(svg) { transition: none; } }
</style>
