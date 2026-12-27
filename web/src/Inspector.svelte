<script lang="ts">
  import Icon from './Icon.svelte'
  import Stars from './Stars.svelte'
  import { api, bytes, clock, count, kindName, when, type Batch, type Detail } from './api'
  import { lib } from './lib.svelte'

  let d = $state.raw<Detail | null>(null)
  let tag = $state('')

  const many = $derived(lib.selected.size)
  const only = $derived(many === 1 ? [...lib.selected][0] : null)

  $effect(() => {
    void lib.revision
    const id = only
    // 預覽產生完成後，尺寸等資料才會出現
    void (id != null && lib.item(lib.cursor)?.thumb)
    if (id == null) {
      d = null
      return
    }
    let stale = false
    api<Detail>(`/assets/${id}`)
      .then((r) => { if (!stale) d = r })
      .catch((e) => { if (!stale) { d = null; lib.fail(e) } })
    return () => { stale = true }
  })

  function addTags() {
    const names = tag.split(/[,，、]/).map((t) => t.trim()).filter(Boolean)
    tag = ''
    if (names.length) void lib.batch(lib.selected, { add_tags: names })
  }
  /** 欄位失焦且內容有變才儲存 */
  function save(field: 'note' | 'author' | 'origin_url' | 'license' | 'license_expires') {
    return (e: Event) => {
      const v = (e.currentTarget as HTMLInputElement).value
      if (d && v !== (d[field] ?? '')) void lib.batch([d.id], { [field]: v } as Batch)
    }
  }
  const act = (what: 'open' | 'reveal') => d && api(`/assets/${d.id}/${what}`, 'POST').catch((e) => lib.fail(e))
  async function forget() {
    const ids = [...lib.selected]
    if (!confirm(`移除 ${count(ids.length)} 筆紀錄？標籤與備註會一併清除。`)) return
    if (await lib.run(() => api('/assets/forget', 'POST', { ids }), '已移除紀錄')) lib.selected = new Set()
  }

  const NAMES: Record<string, string> = {
    camera: '相機', lens: '鏡頭', aperture: '光圈', shutter: '快門', iso: 'ISO', focal: '焦距', fps: '影格率',
    video_codec: '影像編碼', audio_codec: '音訊編碼', sample_rate: '取樣率', channels: '聲道', bitrate: '位元率',
    title: '標題', artist: '演出者', album: '專輯', color_mode: '色彩模式', bit_depth: '位元深度', pages: '頁數',
    glyphs: '字符數', preview: '預覽來源',
  }
  function show(k: string, v: string | number): string {
    if (k === 'bitrate') return `${Math.round(Number(v) / 1000)} kbps`
    if (k === 'sample_rate') return `${Number(v) / 1000} kHz`
    return String(v)
  }
  const link = $derived(d && /^https?:\/\//i.test(d.origin_url) ? d.origin_url : '')
  const expired = $derived(!!d?.license_expires && d.license_expires < new Date().toLocaleDateString('sv'))
</script>

{#snippet tagInput()}
  <input type="text" list="all-tags" placeholder="輸入標籤後按 Enter" aria-label="加入標籤" bind:value={tag}
    onkeydown={(e) => e.key === 'Enter' && !e.isComposing && addTags()} />
{/snippet}
{#snippet collect()}
  {#if lib.facets.collections.length}
    <select aria-label="加入收藏集" value="" onchange={(e) => {
      const id = Number(e.currentTarget.value)
      e.currentTarget.value = ''
      if (id) void lib.batch(lib.selected, { add_to: id }, '已加入收藏集')
    }}>
      <option value="">加入收藏集…</option>
      {#each lib.facets.collections as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
    </select>
  {:else}
    <p class="muted small">在左側新增收藏集後就能加入</p>
  {/if}
{/snippet}

<aside aria-label="詳細資料">
  <datalist id="all-tags">{#each lib.facets.tags as t (t.id)}<option value={t.name}></option>{/each}</datalist>

  {#if many > 1}
    <h2>已選 {count(many)} 個素材</h2>
    <p class="muted small">以下變更會套用到所有選取的素材。</p>
    {#if lib.filter.view === 'missing'}
      <button class="btn" onclick={forget}>移除這些紀錄</button>
    {/if}
    <div class="field"><span>評分</span><Stars value={0} onset={(rating) => lib.batch(lib.selected, { rating }, '已更新評分')} /></div>
    <div class="field"><span>標籤</span>{@render tagInput()}</div>
    {#if lib.facets.tags.length}
      <select aria-label="移除標籤" value="" onchange={(e) => {
        const id = Number(e.currentTarget.value)
        e.currentTarget.value = ''
        if (id) void lib.batch(lib.selected, { remove_tags: [id] }, '已移除標籤')
      }}>
        <option value="">移除標籤…</option>
        {#each lib.facets.tags as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
      </select>
    {/if}
    <div class="field"><span>收藏集</span>{@render collect()}</div>
    {#if lib.filter.collection != null}
      <button class="btn" onclick={() => lib.batch(lib.selected, { remove_from: lib.filter.collection! }, '已移出收藏集')}>移出目前的收藏集</button>
    {/if}
  {:else if d}
    {#if d.thumb === 1 && d.print}
      <button class="hero" aria-label="放大檢視" onclick={() => (lib.opened = true)}><img src={`/api/thumbs/${d.print}`} alt="" /></button>
    {/if}
    <h2 class="name">{d.name}</h2>
    {#if d.status === 'missing'}
      <p class="alert">原位置已找不到這個檔案。檔案移回，或移到其他已加入的資料夾，就會自動恢復。</p>
      <button class="btn" onclick={forget}>移除這筆紀錄</button>
    {:else}
      <div class="acts">
        <button class="btn" onclick={() => act('open')}>開啟</button>
        <button class="btn" onclick={() => act('reveal')}>在檔案總管顯示</button>
      </div>
    {/if}
    {#if d.error}<p class="alert">無法產生預覽：{d.error}</p>{/if}

    {#key d.id}
      <div class="field"><span>評分</span><Stars value={d.rating} onset={(rating) => lib.batch([d!.id], { rating })} /></div>
      <div class="field"><span>標籤</span>
        {#if d.tags.length}
          <ul class="chips">
            {#each d.tags as t (t.id)}
              <li><button onclick={() => lib.go({ tags: [t.id] })}>{t.name}</button><button class="x" aria-label={`移除標籤 ${t.name}`} onclick={() => lib.batch([d!.id], { remove_tags: [t.id] })}><Icon name="close" /></button></li>
            {/each}
          </ul>
        {/if}
        {@render tagInput()}
      </div>
      <div class="field"><span>收藏集</span>
        {#if d.collections.length}
          <ul class="chips">
            {#each d.collections as c (c.id)}
              <li><button onclick={() => lib.go({ collection: c.id })}>{c.name}</button><button class="x" aria-label={`移出收藏集 ${c.name}`} onclick={() => lib.batch([d!.id], { remove_from: c.id })}><Icon name="close" /></button></li>
            {/each}
          </ul>
        {/if}
        {@render collect()}
      </div>
      <label class="field"><span>備註</span><textarea value={d.note} onchange={save('note')}></textarea></label>
      <label class="field"><span>作者</span><input type="text" value={d.author} onchange={save('author')} /></label>
      <label class="field"><span>來源網址</span><input type="url" value={d.origin_url} onchange={save('origin_url')} placeholder="https://" /></label>
      {#if link}<a href={link} target="_blank" rel="noreferrer noopener">開啟來源網頁</a>{/if}
      <label class="field"><span>授權</span><input type="text" list="licenses" value={d.license} onchange={save('license')} /></label>
      <datalist id="licenses">{#each ['自有', 'CC0', 'CC BY 4.0', 'CC BY-SA 4.0', 'CC BY-NC 4.0', '商用授權', '僅限編輯用途'] as l (l)}<option value={l}></option>{/each}</datalist>
      <label class="field"><span>授權到期日{#if expired}<b class="late">已過期</b>{/if}</span><input type="date" value={d.license_expires ?? ''} onchange={save('license_expires')} /></label>
    {/key}

    <dl>
      <dt>類型</dt><dd>{kindName(d.kind)}（{d.ext.toUpperCase()}）</dd>
      <dt>大小</dt><dd class="num">{bytes(d.size)}</dd>
      {#if d.width}<dt>尺寸</dt><dd class="num">{d.width} × {d.height}{d.ext === 'pdf' || d.ext === 'ai' ? ' pt' : ''}</dd>{/if}
      {#if d.duration}<dt>長度</dt><dd class="num">{clock(d.duration)}</dd>{/if}
      <dt>{d.dated_at === d.mtime ? '修改時間' : '拍攝時間'}</dt><dd class="num">{when(d.dated_at)}</dd>
      <dt>加入時間</dt><dd class="num">{when(d.added_at)}</dd>
      {#each Object.entries(d.meta) as [k, v] (k)}<dt>{NAMES[k] ?? k}</dt><dd>{show(k, v)}</dd>{/each}
      {#if d.copies}<dt>相同內容</dt><dd>另有 {count(d.copies)} 個檔案</dd>{/if}
      <dt>位置</dt><dd class="path">{d.path}</dd>
    </dl>
  {:else if !many}
    <p class="muted">選取素材後，這裡會顯示詳細資料。</p>
    <p class="muted small">按空白鍵放大檢視，按 1 到 5 評分，按 Ctrl+A 全選。</p>
  {/if}
</aside>

<style>
  aside { background: var(--panel); border-left: 1px solid var(--line); overflow-y: auto; padding: 14px; display: flex; flex-direction: column; gap: 12px; align-items: stretch; }
  aside > * { flex: none; }
  p { margin: 0; }
  .small { font-size: 12px; }
  .hero { background: var(--check); border-radius: 5px; overflow: hidden; cursor: zoom-in; }
  .hero img { display: block; width: 100%; max-height: 220px; object-fit: contain; }
  .name { overflow-wrap: anywhere; font-size: 14px; }
  .acts { display: flex; gap: 6px; }
  .acts .btn { flex: 1; padding-inline: 6px; }
  .field { display: grid; gap: 4px; justify-items: stretch; }
  .field > span { color: var(--muted); font-size: 12px; }
  .late { color: var(--danger); margin-left: 6px; }
  .alert { color: var(--danger); font-size: 13px; overflow-wrap: anywhere; }
  .chips { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; gap: 5px; }
  .chips li { display: flex; align-items: center; background: var(--raised); border: 1px solid var(--line); border-radius: 4px; padding-left: 7px; max-width: 100%; }
  .chips button:first-child { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .x { width: 22px; height: 22px; display: grid; place-items: center; color: var(--muted); flex: none; }
  .x:hover { color: var(--text); }
  .x :global(svg) { width: 11px; }
  a { color: var(--accent); font-size: 13px; }
  dl { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 4px 12px; margin: 0; padding-top: 12px; border-top: 1px solid var(--line); font-size: 12px; }
  dt { color: var(--muted); }
  dd { margin: 0; overflow-wrap: anywhere; }
  .path { user-select: all; }
</style>
