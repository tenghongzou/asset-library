<script module lang="ts">
  // 圖示來自 Lucide（ISC 授權），只打包用到的
  import library_ from '@lucide/svelte/icons/library'
  import tagx_ from '@lucide/svelte/icons/tag-x'
  import broken_ from '@lucide/svelte/icons/image-off'
  import lost_ from '@lucide/svelte/icons/file-question-mark'
  import folder_ from '@lucide/svelte/icons/folder'
  import folderOpen_ from '@lucide/svelte/icons/folder-open'
  import folderPlus_ from '@lucide/svelte/icons/folder-plus'
  import drive_ from '@lucide/svelte/icons/hard-drive'
  import parent_ from '@lucide/svelte/icons/corner-left-up'
  import collection_ from '@lucide/svelte/icons/bookmark'
  import collectionPlus_ from '@lucide/svelte/icons/bookmark-plus'
  import collectionMinus_ from '@lucide/svelte/icons/bookmark-minus'
  import tag_ from '@lucide/svelte/icons/tag'
  import image_ from '@lucide/svelte/icons/image'
  import video_ from '@lucide/svelte/icons/film'
  import audio_ from '@lucide/svelte/icons/audio-lines'
  import design_ from '@lucide/svelte/icons/pen-tool'
  import font_ from '@lucide/svelte/icons/type'
  import model3d_ from '@lucide/svelte/icons/box'
  import search_ from '@lucide/svelte/icons/search'
  import star_ from '@lucide/svelte/icons/star'
  import up_ from '@lucide/svelte/icons/arrow-up-narrow-wide'
  import down_ from '@lucide/svelte/icons/arrow-down-wide-narrow'
  import plus_ from '@lucide/svelte/icons/plus'
  import close_ from '@lucide/svelte/icons/x'
  import check_ from '@lucide/svelte/icons/check'
  import edit_ from '@lucide/svelte/icons/pencil'
  import trash_ from '@lucide/svelte/icons/trash'
  import unlink_ from '@lucide/svelte/icons/link-broken'
  import refresh_ from '@lucide/svelte/icons/refresh-cw'
  import retry_ from '@lucide/svelte/icons/rotate-cw'
  import right_ from '@lucide/svelte/icons/chevron-right'
  import left_ from '@lucide/svelte/icons/chevron-left'
  import open_ from '@lucide/svelte/icons/external-link'
  import reveal_ from '@lucide/svelte/icons/folder-search'
  import zoom_ from '@lucide/svelte/icons/maximize-2'
  import wait_ from '@lucide/svelte/icons/loader-circle'
  import cloud_ from '@lucide/svelte/icons/cloud'
  import warn_ from '@lucide/svelte/icons/triangle-exclamation-point'
  import copy_ from '@lucide/svelte/icons/copy'
  import details_ from '@lucide/svelte/icons/panel-right'
  import menu_ from '@lucide/svelte/icons/menu'
  import help_ from '@lucide/svelte/icons/keyboard'

  const icons = {
    library: library_, tagx: tagx_, broken: broken_, lost: lost_, folder: folder_, folderOpen: folderOpen_,
    folderPlus: folderPlus_, drive: drive_, parent: parent_, collection: collection_, collectionPlus: collectionPlus_, collectionMinus: collectionMinus_,
    tag: tag_, image: image_, video: video_, audio: audio_, design: design_, font: font_,
    model3d: model3d_, search: search_, star: star_, up: up_, down: down_, plus: plus_,
    close: close_, check: check_, edit: edit_, trash: trash_, unlink: unlink_, refresh: refresh_,
    retry: retry_, right: right_, left: left_, open: open_, reveal: reveal_, zoom: zoom_,
    wait: wait_, cloud: cloud_, warn: warn_, copy: copy_, details: details_, menu: menu_,
    help: help_,
  }
  export type IconName = keyof typeof icons
  /** 素材類型的代號就是圖示名稱 */
  export const kindIcon = (kind: string): IconName => (kind in icons ? (kind as IconName) : 'library')
</script>

<script lang="ts">
  let { name, size = 16, fill = false }: { name: IconName; size?: number; fill?: boolean } = $props()
  const Glyph = $derived(icons[name])
</script>

<Glyph {size} strokeWidth={size > 24 ? 1.5 : 2} fill={fill ? 'currentColor' : 'none'} aria-hidden="true" />
