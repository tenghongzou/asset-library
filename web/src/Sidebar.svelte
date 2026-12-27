<script lang="ts">
  import { tick } from 'svelte'
  import Icon, { type IconName } from './Icon.svelte'
  import { api, count, when, type Named, type Source } from './api'
  import { DRAG, lib, type MenuItem } from './lib.svelte'
  import { openMenu } from './menus'

  let { onadd }: { onadd: () => void } = $props()

  type Folder = { path: string; count: number }
  let folders = $state.raw<Record<number, Folder[]>>({})
  let open = $state.raw<Set<string>>(new Set())
  let editing = $state('')
  let draft = $state('')
  let find = $state('')

  const f = $derived(lib.filter)
  const atAll = $derived(!f.view && f.source == null && f.collection == null && !f.tags.length)
  /** 標籤多到不好找時才顯示篩選框 */
  const manyTags = $derived(lib.facets.tags.length > 20)
  const tags = $derived(
    manyTags && find.trim() ? lib.facets.tags.filter((t) => t.name.toLowerCase().includes(find.trim().toLowerCase())) : lib.facets.tags,
  )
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
  async function rename(kind: 'tag' | 'collection', n: Named) {
    if (!editing) return
    editing = ''
    const name = draft.trim()
    if (!name || name === n.name) return
    if (kind === 'tag') await lib.renameTag(n.id, n.name, name)
    else await lib.run(() => api(`/collections/${n.id}`, 'PATCH', { name }))
  }
  async function remove(what: 'tag' | 'collection' | 'source', id: number, name: string) {
    const [url, title, body, ok] = {
      tag: [`/tags/${id}`, `刪除標籤「${name}」？`, '所有素材上的這個標籤都會移除。素材檔案不受影響。', '刪除標籤'],
      collection: [`/collections/${id}`, `刪除收藏集「${name}」？`, '收藏集裡的素材不受影響。', '刪除收藏集'],
      source: [
        `/sources/${id}`, `從素材庫移除「${name}」？`,
        '原始檔案不會被刪除。\n這個資料夾內素材的標籤、收藏集、評分、備註與授權資料都會清除，重新加入也不會恢復。', '移除資料夾',
      ],
    }[what]
    if ((await lib.ask({ title, body, ok, danger: true })) == null) return
    if (!(await lib.run(() => api(url, 'DELETE')))) return
    // 只有正在看被移除的項目時才需要換位置
    if (what === 'tag' && f.tags.includes(id)) lib.set({ tags: f.tags.filter((t) => t !== id) })
    if ((what === 'collection' && f.collection === id) || (what === 'source' && f.source === id)) lib.go({})
  }
  /** 結束編輯後把焦點還給原本那一列，鍵盤操作才不會中斷 */
  function keys(e: KeyboardEvent) {
    if (e.isComposing || (e.key !== 'Enter' && e.key !== 'Escape')) return
    e.preventDefault()
    e.stopPropagation()
    const row = (e.currentTarget as HTMLElement).closest('li')
    if (e.key === 'Escape') editing = ''
    else (e.currentTarget as HTMLInputElement).blur()
    void tick().then(() => row?.querySelector<HTMLElement>('.pick')?.focus())
  }
  const rescan = (s: Source) => lib.run(() => api(`/sources/${s.id}/scan`, 'POST'), '開始掃描')
  const sourceMenu = (s: Source): MenuItem[] => [
    { label: '重新掃描', icon: 'refresh', act: () => rescan(s) },
    { label: '移除資料夾…', icon: 'unlink', danger: true, line: true, act: () => remove('source', s.id, s.name) },
  ]
  const namedMenu = (kind: 'tag' | 'collection', n: Named): MenuItem[] => [
    { label: '改名', icon: 'edit', act: () => void setTimeout(() => edit(`${kind}:${n.id}`, n.name)) },
    { label: '刪除…', icon: 'trash', danger: true, line: true, act: () => remove(kind, n.id, n.name) },
  ]
  const focus = (el: HTMLInputElement) => el.select()
</script>

{#snippet namedRow(kind: 'tag' | 'collection', n: Named, active: boolean, pick: (e: MouseEvent) => void)}
  {const key = $derived(`${kind}:${n.id}`)}
  <li class={["row", { active, over: lib.over === key }]} data-drop={key} ondragover={(e) => hover(e, key)} ondragleave={() => (lib.over = '')} ondrop={(e) => drop(e, key)} oncontextmenu={(e) => openMenu(e, namedMenu(kind, n))}>
    {#if editing === key}
      <input type="text" aria-label="新名稱" bind:value={draft} {@attach focus} onkeydown={keys} onblur={() => rename(kind, n)} />
    {:else}
      <button class="pick" aria-current={active} onclick={pick}><Icon name={kind} /><span class="ellipsis">{n.name}</span><span class="n num">{count(n.count)}</span></button>
      <span class="tools">
        <button class="icon" title="改名" aria-label={`改名：${n.name}`} onclick={() => edit(key, n.name)}><Icon name="edit" /></button>
        <button class="icon" title="刪除" aria-label={`刪除：${n.name}`} onclick={() => remove(kind, n.id, n.name)}><Icon name="trash" /></button>
      </span>
    {/if}
  </li>
{/snippet}

{#snippet place(view: typeof f.view, icon: IconName, name: string, n: number | null)}
  {const active = $derived(view ? f.view === view : atAll)}
  <li class={["row", { active }]}>
    <button class="pick" aria-current={active} onclick={() => lib.go({ view })}><Icon name={icon} /><span class="ellipsis">{name}</span>{#if n != null}<span class="n num">{count(n)}</span>{/if}</button>
    {#if view === 'failed'}<span class="tools"><button class="icon" title="全部重試" aria-label="全部重試" onclick={() => lib.run(() => api('/assets/retry', 'POST'), '已重新排入處理')}><Icon name="retry" /></button></span>{/if}
  </li>
{/snippet}

<nav aria-label="素材庫">
  <div class="brand"><img src="/icon.svg" alt="" width="22" height="22" />素材庫</div>
  <ul>
    {@render place('', 'library', '所有素材', null)}
    {@render place('untagged', 'tagx', '未加標籤', null)}
    {#if lib.facets.failed}{@render place('failed', 'broken', '無法預覽', lib.facets.failed)}{/if}
    {#if lib.facets.missing}{@render place('missing', 'lost', '找不到檔案', lib.facets.missing)}{/if}
  </ul>

  <section>
    <header><h2>資料夾</h2><button class="icon" title="加入資料夾" aria-label="加入資料夾" onclick={onadd}><Icon name="folderPlus" /></button></header>
    <ul>
      {#each lib.sources as s (s.id)}
        {const run = $derived(scanning.get(s.id))}
        {const active = $derived(f.source === s.id && !f.folder)}
        <li class={["row", { active }]} oncontextmenu={(e) => openMenu(e, sourceMenu(s))}>
          <button class={["twist", { open: open.has(`${s.id}:`) }]} aria-label={`展開 ${s.name}`} aria-expanded={open.has(`${s.id}:`)} onclick={() => toggle(s, '')}><Icon name="right" /></button>
          <button class="pick" aria-current={active} title={s.root} onclick={() => lib.go({ source: s.id })}><Icon name={open.has(`${s.id}:`) ? 'folderOpen' : 'folder'} /><span class="ellipsis">{s.name}</span><span class="n num">{count(run?.running ? run.files : s.count)}</span></button>
          <span class="tools">
            <button class="icon" title={s.last_scan_at ? `重新掃描（上次 ${when(s.last_scan_at)}）` : '重新掃描'} aria-label={`重新掃描 ${s.name}`} disabled={!!run} onclick={() => rescan(s)}><Icon name="refresh" /></button>
            <button class="icon" title="移除" aria-label={`移除 ${s.name}`} onclick={() => remove('source', s.id, s.name)}><Icon name="unlink" /></button>
          </span>
        </li>
        {#if s.last_error}<li class={["note", { bad: !s.online }]}>{s.last_error}</li>{/if}
        {#if open.has(`${s.id}:`)}
          {#each shown(s.id) as d (d.path)}
            {const here = $derived(f.source === s.id && f.folder === d.path)}
            <li class={["row", { active: here }]} style:padding-left="{d.depth * 14}px">
              {#if d.leaf}<span class="twist"></span>{:else}
                <button class={["twist", { open: open.has(`${s.id}:${d.path}`) }]} aria-label={`展開 ${d.path}`} aria-expanded={open.has(`${s.id}:${d.path}`)} onclick={() => toggle(s, d.path)}><Icon name="right" /></button>
              {/if}
              <button class="pick" aria-current={here} title={d.path} onclick={() => lib.go({ source: s.id, folder: d.path })}><Icon name="folder" /><span class="ellipsis">{d.path.split('/').pop()}</span><span class="n num">{count(d.count)}</span></button>
            </li>
          {/each}
        {/if}
      {:else}
        <li class="note">按右上角的按鈕加入放素材的資料夾</li>
      {/each}
    </ul>
  </section>

  <section>
    <header><h2>收藏集</h2><button class="icon" title="新增收藏集" aria-label="新增收藏集" onclick={() => lib.newCollection()}><Icon name="plus" /></button></header>
    <ul>
      {#each lib.facets.collections as c (c.id)}
        {@render namedRow('collection', c, f.collection === c.id, () => lib.go({ collection: c.id }))}
      {:else}
        <li class="note">把素材拖到收藏集就能加入</li>
      {/each}
    </ul>
  </section>

  <section>
    <header><h2>標籤</h2></header>
    {#if manyTags}<input class="find" type="search" placeholder="篩選標籤" aria-label="篩選標籤" bind:value={find} />{/if}
    <ul>
      {#each tags as t (t.id)}
        {@render namedRow('tag', t, f.tags.includes(t.id), (e) => pickTag(e, t.id))}
      {:else}
        <li class="note">{lib.facets.tags.length ? '沒有符合的標籤' : '選取素材後，在詳細資料中輸入標籤'}</li>
      {/each}
    </ul>
    {#if lib.facets.tags.length > 1}<p class="note">按住 Ctrl 可同時選多個標籤</p>{/if}
  </section>
</nav>

<style>
  nav { background: var(--panel); border-right: 1px solid var(--line); overflow-y: auto; padding: 10px 8px 24px; min-width: 0; }
  .brand { display: flex; align-items: center; gap: 9px; padding: 2px 8px 10px; font-size: 15px; font-weight: 600; }
  ul { list-style: none; margin: 0; padding: 0; }
  section { margin-top: 20px; }
  h2 { font-size: 12px; color: var(--muted); }
  .find { height: 28px; margin-bottom: 4px; }
  header { display: flex; align-items: center; justify-content: space-between; padding: 0 2px 2px 8px; min-height: 26px; }
  .row { display: flex; align-items: center; border-radius: 5px; min-height: 28px; position: relative; }
  .row:hover { background: var(--raised); }
  .row.active { background: var(--raised); }
  .row.active::before { content: ''; position: absolute; left: 0; top: 6px; bottom: 6px; width: 3px; border-radius: 2px; background: var(--accent); }
  .pick :global(svg) { color: var(--muted); }
  .active .pick :global(svg) { color: var(--accent); }
  .row.over { outline: 2px solid var(--accent); }
  .pick { flex: 1; min-width: 0; display: flex; gap: 8px; align-items: center; min-height: 28px; padding: 2px 8px; }
  .n { color: var(--muted); font-size: 12px; margin-left: auto; }
  .tools { display: none; }
  .row:hover .tools, .row:focus-within .tools { display: flex; }
  .row:hover:has(.tools) .n, .row:focus-within:has(.tools) .n { display: none; }
  .twist { width: 24px; height: 28px; flex: none; display: grid; place-items: center; color: var(--muted); }
  .twist + .pick { padding-left: 2px; }
  .twist :global(svg) { width: 13px; transition: rotate 0.12s; }
  .twist.open :global(svg) { rotate: 90deg; }
  .note { color: var(--muted); font-size: 12px; padding: 2px 8px; margin: 0; }
  .note.bad { color: var(--danger); }
  @media (prefers-reduced-motion: reduce) { .twist :global(svg) { transition: none; } }
</style>
