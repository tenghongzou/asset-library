<script lang="ts">
  import Icon, { kindIcon, type IconName } from './Icon.svelte'
  import { kindName } from './api'
  import { lib } from './lib.svelte'

  type Chip = { key: string; icon: IconName; text: string; drop: () => void }
  const VIEWS = { untagged: ['tagx', '未加標籤'], missing: ['lost', '找不到檔案'], failed: ['broken', '無法預覽'] } as const

  const chips = $derived.by(() => {
    const f = lib.filter
    const out: Chip[] = []
    if (f.source != null) {
      const name = lib.sources.find((s) => s.id === f.source)?.name ?? '資料夾'
      out.push({ key: 'source', icon: 'folder', text: [name, ...f.folder.split('/').filter(Boolean)].join(' / '), drop: () => lib.set({ source: null, folder: '' }) })
    }
    if (f.collection != null) {
      const name = lib.facets.collections.find((c) => c.id === f.collection)?.name ?? '收藏集'
      out.push({ key: 'collection', icon: 'collection', text: name, drop: () => lib.set({ collection: null }) })
    }
    if (f.view) out.push({ key: 'view', icon: VIEWS[f.view][0], text: VIEWS[f.view][1], drop: () => lib.set({ view: '' }) })
    for (const id of f.tags) {
      const name = lib.facets.tags.find((t) => t.id === id)?.name ?? '標籤'
      out.push({ key: `tag${id}`, icon: 'tag', text: name, drop: () => lib.set({ tags: f.tags.filter((t) => t !== id) }) })
    }
    if (f.kind) out.push({ key: 'kind', icon: kindIcon(f.kind), text: kindName(f.kind), drop: () => lib.set({ kind: '' }) })
    if (f.rating) out.push({ key: 'rating', icon: 'star', text: f.rating === 5 ? '5 星' : `${f.rating} 星以上`, drop: () => lib.set({ rating: 0 }) })
    if (f.q.trim()) out.push({ key: 'q', icon: 'search', text: `「${f.q.trim()}」`, drop: () => lib.set({ q: '' }) })
    return out
  })
</script>

{#if chips.length}
  <div class="bar" role="group" aria-label="目前的條件">
    {#each chips as c (c.key)}
      <button class="chip" onclick={c.drop} title={`移除條件：${c.text}`} aria-label={`移除條件：${c.text}`}>
        <Icon name={c.icon} size={14} /><span class="ellipsis">{c.text}</span><Icon name="close" size={13} />
      </button>
    {/each}
    {#if chips.length > 1}<button class="all" onclick={() => lib.go({})}>清除全部</button>{/if}
  </div>
{/if}

<style>
  .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .chip { display: flex; align-items: center; gap: 6px; min-height: 26px; max-width: 320px; padding: 1px 8px; border: 1px solid var(--line); border-radius: 6px; background: var(--panel); font-size: 13px; }
  .chip:hover { border-color: var(--muted); }
  .chip :global(svg) { color: var(--muted); }
  .all { min-height: 26px; padding: 0 6px; color: var(--accent); font-size: 13px; }
  .all:hover { text-decoration: underline; }
</style>
