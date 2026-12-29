<script lang="ts">
  // The name of an OSRP device on its page: shown, or being changed. Every
  // device can be asked to take a name (OSRP `NAME`); one that cannot
  // store any says so. Nothing changes while a run is under way.
  import HelpTip from './HelpTip.svelte';
  import IconButton from './IconButton.svelte';
  import type { Api, ControllerDevice } from './lib/api';
  import { deviceNameProblem, nameFailureText } from './lib/controllerPage';
  import type { Translate } from './lib/i18n';
  import { limitParams } from './lib/limits';
  import Notice from './Notice.svelte';
  import { fail, ok, type Outcome } from './lib/notice';
  import Check from '@lucide/svelte/icons/check';
  import TextCursorInput from '@lucide/svelte/icons/text-cursor-input';
  import X from '@lucide/svelte/icons/x';

  interface Props {
    api: Api;
    t: Translate;
    device: ControllerDevice;
    /** The device's link; `null` for the track profile's main device. */
    link: string | null;
    mayChange: boolean;
    /** The name typed and not saved yet; `null` while none is. */
    draft: string | null;
    /** Called once the device took a name, to read it afresh. */
    onnamed: () => Promise<void>;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let {
    api,
    t,
    device,
    link,
    mayChange,
    draft = $bindable(),
    onnamed,
    onloginchange,
  }: Props = $props();

  let busy = $state(false);
  let message = $state<Outcome | null>(null);
  const problem = $derived(draft === null ? null : deviceNameProblem(draft));

  function start() {
    draft = device.name;
    message = null;
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (draft === null || problem !== null) return;
    busy = true;
    message = null;
    try {
      await api.nameController(draft.trim(), link);
      draft = null;
      message = ok(t('controller_page.name_saved'));
      await onnamed();
    } catch (error) {
      message = fail(nameFailureText(error, t, onloginchange));
    } finally {
      busy = false;
    }
  }
</script>

<dt>
  {t('controller_page.name')}<HelpTip
    {t}
    topic={t('controller_page.name')}
    text={t('controller_page.name_hint')}
  />
</dt>
<dd class="name-field">
  {#if draft !== null}
    <form class="rename" onsubmit={save}>
      <input
        bind:value={draft}
        aria-label={t('controller_page.name')}
        aria-invalid={problem !== null}
        autocomplete="off"
        spellcheck="false"
      />
      <IconButton
        icon={Check}
        label={t('controller_page.name_save')}
        submit
        primary
        disabled={problem !== null || busy || !mayChange}
      />
      <IconButton
        icon={X}
        label={t('controller_page.name_cancel')}
        onclick={() => (draft = null)}
      />
    </form>
    {#if problem !== null}
      <span class="error" role="alert">
        {t(`controller_page.name_${problem}`, limitParams)}
      </span>
    {/if}
  {:else}
    <span class="rename">
      {device.name || '–'}
      <IconButton
        icon={TextCursorInput}
        label={t('controller_page.rename')}
        disabled={!mayChange}
        onclick={start}
      />
    </span>
  {/if}
  <Notice notice={message} />
</dd>

<style>
  .name-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .rename {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .rename input {
    flex: 1;
    min-width: 12rem;
    max-width: 24rem;
  }

  .rename input[aria-invalid='true'] {
    border-color: var(--fuel-empty);
  }
</style>
