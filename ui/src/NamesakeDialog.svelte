<script lang="ts">
  // Asks who is meant by a name typed in setup that a driver has already:
  // one of them, or somebody else, who becomes a new guest and may get a
  // birth date to tell them apart. Opened by `askNamesake` in
  // lib/confirm.ts.
  import { untrack } from 'svelte';
  import Modal from './Modal.svelte';
  import { EARLIEST_BIRTH_DATE, latestBirthDate } from './lib/birthDate';
  import type { Namesake, NamesakeAnswer } from './lib/guests';
  import type { MessageKey, Params } from './lib/i18n';
  import Check from '@lucide/svelte/icons/check';

  let {
    name,
    namesakes,
    onanswer,
    t,
  }: {
    name: string;
    namesakes: Namesake[];
    /** `null`: neither, the field stays as it was. */
    onanswer: (answer: NamesakeAnswer | null) => void;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const id = $props.id();
  const NEW = 'new';
  let choice = $state(
    untrack(() => String(namesakes.find((namesake) => !namesake.taken)?.id ?? NEW)),
  );
  let birthDate = $state('');
  let list = $state<HTMLElement | null>(null);

  function answer(event: SubmitEvent) {
    event.preventDefault();
    onanswer(choice === NEW ? { birth_date: birthDate || null } : { driver: Number(choice) });
  }
</script>

<Modal
  title={t('guest.exists_title', { name })}
  describedby={`${id}-text`}
  onclose={() => onanswer(null)}
  initialFocus={() => list?.querySelector<HTMLElement>('input:checked')}
>
  <form onsubmit={answer}>
    <p id={`${id}-text`}>{t('guest.exists')}</p>
    <div
      class="choices"
      role="radiogroup"
      aria-label={t('guest.exists_title', { name })}
      bind:this={list}
    >
      {#each namesakes as namesake (namesake.id)}
        <label>
          <input
            type="radio"
            name={`${id}-who`}
            value={String(namesake.id)}
            disabled={namesake.taken}
            bind:group={choice}
          />
          <span>
            <strong>{namesake.name}</strong>
            <span class="detail">{namesake.detail}</span>
          </span>
        </label>
      {/each}
      <label>
        <input type="radio" name={`${id}-who`} value={NEW} bind:group={choice} />
        <span>
          <strong>{t('guest.new')}</strong>
          <span class="detail">{t('guest.new_detail')}</span>
        </span>
      </label>
    </div>
    {#if choice === NEW}
      <label class="date">
        <span>{t('guest.birth_date')}</span>
        <input
          type="date"
          min={EARLIEST_BIRTH_DATE}
          max={latestBirthDate()}
          bind:value={birthDate}
        />
      </label>
    {/if}
    <div class="buttons">
      <button type="button" onclick={() => onanswer(null)}>{t('action.cancel')}</button>
      <button type="submit" class="primary"><Check />{t('guest.take')}</button>
    </div>
  </form>
</Modal>

<style>
  form,
  .choices {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  p {
    margin: 0;
  }

  .choices label {
    display: flex;
    align-items: baseline;
    gap: 8px;
    cursor: pointer;
  }

  .choices label:has(:disabled) {
    color: var(--muted);
    cursor: default;
  }

  .detail {
    display: block;
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .date {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
</style>
