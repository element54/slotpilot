<script lang="ts" generics="V extends ViewApi">
  // The place of a race view in the frame (ViewPage.svelte): an element the
  // frame owns, in which the view is mounted through its interface
  // (lib/views/host.ts, `ViewHosting`). The element is `display: contents`,
  // so the view lays itself out as a child of the page, as before. Another
  // module or interface unmounts the view and mounts the next; leaving the
  // frame's tree (a screen of the frame covers the view) unmounts it. A
  // plugin's view is mounted once its module came. A view that fails to
  // load or mount leaves the message that it cannot be shown.
  import { untrack } from 'svelte';
  import type { Translate } from '../lib/i18n';
  import { ViewHosting, type HostState, type HostedModule } from '../lib/views/host';
  import type { ViewApi } from '../lib/views/viewApi';

  let {
    module,
    view,
    t,
  }: {
    module: HostedModule<V>;
    view: V;
    t: Translate;
  } = $props();

  let target: HTMLElement;
  let state = $state<HostState>('empty');
  let hosting: ViewHosting<V> | null = null;

  $effect(() => {
    const shown = module;
    const given = view;
    // What the view reads while it mounts is its own to follow.
    untrack(() => {
      hosting ??= new ViewHosting<V>(target, (next) => (state = next));
      hosting.show(shown, given);
    });
  });
  $effect(() => () => hosting?.clear());
</script>

<div class="view-host" bind:this={target}></div>
{#if state === 'failed'}
  <p class="view-message">{t('view.failed')}</p>
{/if}

<style>
  .view-host {
    display: contents;
  }
</style>
