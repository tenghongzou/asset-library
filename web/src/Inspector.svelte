<script lang="ts">
  import Icon, { kindIcon } from './Icon.svelte'
  import Stars from './Stars.svelte'
  import { tick } from 'svelte'
  import { api, bytes, clock, count, kindName, when, type Batch, type Detail, type Named } from './api'
  import { lib } from './lib.svelte'

  let { hero = true }: { hero?: boolean } = $props()
  let d = $state.raw<Detail | null>(null)
  let tag = $state('')

  const many = $derived(lib.selected.size)
  const only = $derived(many === 1 ? [...lib.selected][0] : null)

  $effect(() => {
    void lib.revision
    const id = only
    // 預覽產生完成後，尺寸等資料才會出現
    void (id != null && lib.current?.thumb)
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

  /** 多選時，選取的素材用到的標籤 */
  let used = $state.raw<Named[]>([])
  $effect(() => {
    void lib.revision
    if (many < 2) {
      used = []
      return
    }
    let stale = false
    api<Named[]>('/assets/tags', 'POST', { ids: [...lib.selected] })
      .then((r) => { if (!stale) used = r })
      .catch((e) => { if (!stale) lib.fail(e) })
    return () => { stale = true }
  })

  function addTags() {
    const names = tag.split(/[,，、]/).map((t) => t.trim()).filter(Boolean)
    tag = ''
    if (names.length) void lib.tag(lib.selected, names)
  }
  /** 欄位失焦且內容有變才儲存 */
  function save(field: 'note' | 'author' | 'origin_url' | 'license' | 'license_expires') {
    return (e: Event) => {
      const v = (e.currentTarget as HTMLInputElement).value
      if (d && v !== (d[field] ?? '')) void lib.batch([d.id], { [field]: v } as Batch)
    }
  }
  /** 籤條移除後，焦點移到同一欄位的輸入框，鍵盤操作才不會中斷 */
  async function drop(e: MouseEvent, change: Batch) {
    const field = (e.currentTarget as HTMLElement).closest('.field')
    await lib.batch(lib.selected, change)
    await tick()
    field?.querySelector<HTMLElement>('input, select')?.focus()
  }
  /** 整批改作者或授權：按下套用才送出 */
  async function applyMore(e: Event) {
    e.preventDefault()
    const form = e.currentTarget as HTMLFormElement
    const change = Object.fromEntries([...new FormData(form)].filter(([, v]) => String(v).trim())) as Batch
    if (!Object.keys(change).length) return lib.say('請先填寫要套用的欄位')
    if (await lib.batch(lib.selected, change, `已更新 ${count(many)} 個素材`)) form.reset()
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
  <select aria-label="加入收藏集" value="" onchange={(e) => {
    const v = e.currentTarget.value
    e.currentTarget.value = ''
    if (v === 'new') void lib.newCollection(lib.selected)
    else if (v) void lib.batch(lib.selected, { add_to: Number(v) }, '已加入收藏集')
  }}>
    <option value="">加入收藏集…</option>
    {#each lib.facets.collections as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
    <option value="new">＋ 新增收藏集並加入…</option>
  </select>
{/snippet}

<aside aria-label="詳細資料">
  <datalist id="licenses">{#each ['自有', 'CC0', 'CC BY 4.0', 'CC BY-SA 4.0', 'CC BY-NC 4.0', '商用授權', '僅限編輯用途'] as l (l)}<option value={l}></option>{/each}</datalist>
  <datalist id="all-tags">{#each lib.facets.tags as t (t.id)}<option value={t.name}></option>{/each}</datalist>

  {#if many > 1}
    <h2 class="name">已選 {count(many)} 個素材</h2>
    <p class="muted small">以下變更會套用到所有選取的素材。</p>
    {#if lib.filter.view === 'missing'}
      <button class="btn" onclick={() => lib.forget(lib.selected)}><Icon name="unlink" />移除這些紀錄…</button>
    {/if}
    <section>
      <div class="field"><span>評分</span><div class="line"><Stars value={0} onset={(rating) => lib.rate(lib.selected, rating)} /><button class="link" onclick={() => lib.rate(lib.selected, 0)}>清除評分</button></div></div>
      <div class="field"><span>標籤</span>
        {#if used.length}
          <ul class="chips">
            {#each used as t (t.id)}
              <li><span class="ellipsis">{t.name}</span><span class="muted small num">{t.count === many ? '全部' : count(t.count)}</span><button class="x" title="從選取的素材移除" aria-label={`從選取的素材移除標籤 ${t.name}`} onclick={(e) => drop(e, { remove_tags: [t.id] })}><Icon name="close" size={13} /></button></li>
            {/each}
          </ul>
        {/if}
        {@render tagInput()}
      </div>
      <div class="field"><span>收藏集</span>{@render collect()}</div>
      {#if lib.filter.collection != null}
        <button class="btn" onclick={() => lib.batch(lib.selected, { remove_from: lib.filter.collection! }, '已移出收藏集')}><Icon name="collectionMinus" />移出目前的收藏集</button>
      {/if}
    </section>
    <details>
      <summary>來源與授權</summary>
      <form onsubmit={applyMore}>
        <p class="muted small">只會套用有填寫的欄位，並覆蓋原本的內容。</p>
        <label class="field"><span>作者</span><input type="text" name="author" /></label>
        <label class="field"><span>來源網址</span><input type="url" name="origin_url" placeholder="https://" /></label>
        <label class="field"><span>授權</span><input type="text" name="license" list="licenses" /></label>
        <label class="field"><span>授權到期日</span><input type="date" name="license_expires" /></label>
        <button class="btn">套用到 {count(many)} 個素材</button>
      </form>
    </details>
  {:else if d}
    {#if hero && d.thumb === 1 && d.print}
      <button class="hero" aria-label="放大檢視" onclick={() => (lib.opened = true)}><img src={`/api/thumbs/${d.print}`} alt="" /></button>
    {/if}
    <h2 class="name">{d.name}</h2>
    {#if d.status === 'missing'}
      <p class="alert">原位置已找不到這個檔案。檔案移回，或移到其他已加入的資料夾，就會自動恢復。</p>
      <button class="btn" onclick={() => lib.forget([d!.id])}><Icon name="unlink" />移除這筆紀錄…</button>
    {:else}
      <div class="acts">
        <button class="btn" onclick={() => lib.open(d!.id, 'open')}><Icon name="open" />用預設程式開啟</button>
        <button class="btn" title="在檔案總管顯示" aria-label="在檔案總管顯示" onclick={() => lib.open(d!.id, 'reveal')}><Icon name="reveal" /></button>
      </div>
    {/if}
    {#if d.error}<p class="alert">無法產生預覽：{d.error}</p>{/if}

    {#key d.id}
      <section>
      <div class="field"><span>評分</span><Stars value={d.rating} onset={(rating) => lib.rate([d!.id], rating)} /></div>
      <div class="field"><span>標籤</span>
        {#if d.tags.length}
          <ul class="chips">
            {#each d.tags as t (t.id)}
              <li><button onclick={() => lib.go({ tags: [t.id] })}>{t.name}</button><button class="x" aria-label={`移除標籤 ${t.name}`} onclick={(e) => drop(e, { remove_tags: [t.id] })}><Icon name="close" size={13} /></button></li>
            {/each}
          </ul>
        {/if}
        {@render tagInput()}
      </div>
      <div class="field"><span>收藏集</span>
        {#if d.collections.length}
          <ul class="chips">
            {#each d.collections as c (c.id)}
              <li><button onclick={() => lib.go({ collection: c.id })}>{c.name}</button><button class="x" aria-label={`移出收藏集 ${c.name}`} onclick={(e) => drop(e, { remove_from: c.id })}><Icon name="close" size={13} /></button></li>
            {/each}
          </ul>
        {/if}
        {@render collect()}
      </div>
      <label class="field"><span>備註</span><textarea value={d.note} onchange={save('note')}></textarea></label>
      </section>
      <section>
        <h3>來源與授權</h3>
      <label class="field"><span>作者</span><input type="text" value={d.author} onchange={save('author')} /></label>
      <label class="field"><span>來源網址</span><input type="url" value={d.origin_url} onchange={save('origin_url')} placeholder="https://" /></label>
      {#if link}<a href={link} target="_blank" rel="noreferrer noopener">開啟來源網頁</a>{/if}
      <label class="field"><span>授權</span><input type="text" list="licenses" value={d.license} onchange={save('license')} /></label>
      <label class="field"><span>授權到期日{#if expired}<b class="late">已過期</b>{/if}</span><input type="date" value={d.license_expires ?? ''} onchange={save('license_expires')} /></label>
      </section>
    {/key}

    <section>
    <h3>檔案資訊</h3>
    <dl>
      <dt>類型</dt><dd class="line"><Icon name={kindIcon(d.kind)} size={14} />{kindName(d.kind)}（{d.ext.toUpperCase()}）</dd>
      <dt>大小</dt><dd class="num">{bytes(d.size)}</dd>
      {#if d.width}<dt>尺寸</dt><dd class="num">{d.width} × {d.height}{d.ext === 'pdf' || d.ext === 'ai' ? ' pt' : ''}</dd>{/if}
      {#if d.duration}<dt>長度</dt><dd class="num">{clock(d.duration)}</dd>{/if}
      <dt>{d.dated_at === d.mtime ? '修改時間' : '拍攝時間'}</dt><dd class="num">{when(d.dated_at)}</dd>
      <dt>加入時間</dt><dd class="num">{when(d.added_at)}</dd>
      {#each Object.entries(d.meta) as [k, v] (k)}<dt>{NAMES[k] ?? k}</dt><dd>{show(k, v)}</dd>{/each}
      {#if d.copies}<dt>相同內容</dt><dd>另有 {count(d.copies)} 個檔案</dd>{/if}
      <dt>位置</dt><dd class="path">{d.path}</dd>
    </dl>
    </section>
  {:else if !many}
    <p class="muted">選取素材後，這裡會顯示詳細資料。</p>
    <p class="muted small">在素材上按右鍵可以看到更多操作。</p>
    <button class="btn" onclick={() => (lib.help = true)}><Icon name="help" />快速鍵</button>
  {/if}
</aside>

<style>
  aside { background: var(--panel); border-left: 1px solid var(--line); overflow-y: auto; padding: 14px; display: flex; flex-direction: column; gap: 12px; align-items: stretch; min-width: 0; }
  aside > * { flex: none; }
  p { margin: 0; }
  section, form { display: grid; gap: 10px; }
  section + section, details { margin-top: 8px; padding-top: 14px; border-top: 1px solid var(--line); }
  h3 { margin: 0; font-size: 12px; font-weight: 600; color: var(--muted); }
  summary { cursor: pointer; min-height: 24px; }
  form { padding-top: 8px; }
  .line { display: flex; align-items: center; gap: 6px; }
  .link { color: var(--accent); min-height: 24px; font-size: 13px; margin-left: auto; }
  .link:hover { text-decoration: underline; }
  .small { font-size: 12px; }
  .hero { background: var(--check); border-radius: 5px; overflow: hidden; cursor: zoom-in; }
  .hero img { display: block; width: 100%; max-height: 220px; object-fit: contain; }
  .name { overflow-wrap: anywhere; font-size: 15px; }
  .acts { display: flex; gap: 6px; }
  .acts .btn:first-child { flex: 1; }
  .acts .btn:last-child { width: 32px; padding: 0; }
  .field { display: grid; gap: 4px; justify-items: stretch; }
  .field > span { color: var(--muted); font-size: 12px; }
  .late { color: var(--danger); margin-left: 6px; }
  .alert { color: var(--danger); font-size: 13px; overflow-wrap: anywhere; }
  .chips { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; gap: 5px; }
  .chips li { display: flex; align-items: center; background: var(--raised); border: 1px solid var(--line); border-radius: 6px; padding-left: 8px; gap: 5px; max-width: 100%; font-size: 13px; }
  .chips button:first-child { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .x { width: 24px; height: 26px; display: grid; place-items: center; color: var(--muted); flex: none; }
  .x:hover { color: var(--text); }
  a { color: var(--accent); font-size: 13px; }
  dl { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 4px 12px; margin: 0; font-size: 12px; }
  dt { color: var(--muted); }
  dd { margin: 0; overflow-wrap: anywhere; }
  .path { user-select: all; }
</style>
