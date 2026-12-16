<script lang="ts">
  // The sound of a display in the view chooser: whether it plays at all,
  // the winners' own melodies, and per race event its announcement and its
  // tone, in groups that open and close, each with what is on and
  // switches for the whole group; above them switches for all
  // announcements and all tones (on, off, the defaults).
  import HelpTip from '../HelpTip.svelte';
  import type { Translate } from '../lib/i18n';
  import { toggleSay, type SayKind } from '../lib/views/say';
  import { toggleTone, type ToneKind } from '../lib/views/signals';
  import {
    bulkSay,
    bulkTones,
    sayKindOf,
    soundCounts,
    soundGroups,
    switchEvents,
    toneKindOf,
    totalCounts,
    type BulkChoice,
    type Count,
    type SoundEvent,
    type SoundGroupId,
  } from '../lib/views/soundGroups';

  let {
    t,
    legend,
    sound = $bindable(),
    ownSounds = $bindable(),
    say = $bindable(),
    tones = $bindable(),
    voiceHint,
  }: {
    t: Translate;
    /** The section's heading. */
    legend: string;
    sound: boolean;
    ownSounds: boolean;
    say: SayKind[];
    tones: ToneKind[];
    /** What to say about the speech of the display right now, if anything. */
    voiceHint: string | null;
  } = $props();

  /** The groups shown open; the first one at first. */
  let opened = $state<SoundGroupId[]>([soundGroups[0].id]);

  const choice = $derived({ say, tones });
  const total = $derived(totalCounts(choice));
  const bulks: BulkChoice[] = ['all', 'none', 'default'];
  const bulkLabel = (bulk: BulkChoice) =>
    t(
      bulk === 'all'
        ? 'view.sound_all_on'
        : bulk === 'none'
          ? 'view.sound_all_off'
          : 'view.sound_default',
    );
  const countText = (count: Count) => `${count.on}/${count.of}`;
  /** "Announcements 5/7 · Tones 3/4", without tones where the group has none. */
  const groupCountText = (counts: { say: Count; tones: Count }) =>
    [
      `${t('view.sound_says')} ${countText(counts.say)}`,
      ...(counts.tones.of > 0 ? [`${t('view.sound_tones')} ${countText(counts.tones)}`] : []),
    ].join(' · ');

  function toggleOpen(id: SoundGroupId) {
    opened = opened.includes(id) ? opened.filter((open) => open !== id) : [...opened, id];
  }

  function switchGroup(events: readonly SoundEvent[], on: boolean) {
    const next = switchEvents(choice, events, on);
    say = next.say;
    tones = next.tones;
  }

  const eventLabel = (event: SoundEvent) =>
    t(event === 'start_lights' ? 'view.tone.start_lights' : `view.say.${event}`);
</script>

<fieldset class="sound">
  <legend>{legend}</legend>
  <label class="check">
    <input type="checkbox" bind:checked={sound} />
    {t('view.sound_on_display')}
  </label>
  {#if sound}
    <div class="with-help">
      <label class="check">
        <input type="checkbox" bind:checked={ownSounds} />
        {t('view.own_sounds')}
      </label>
      <HelpTip {t} topic={t('view.own_sounds')} text={t('view.own_sounds_hint')} />
    </div>
    {#if voiceHint !== null}
      <p class="hint">{voiceHint}</p>
    {/if}

    <div class="bulk">
      {#each [{ kind: 'say', label: t('view.sound_says'), count: total.say }, { kind: 'tones', label: t('view.sound_tones'), count: total.tones }] as row (row.kind)}
        <div class="bulk-row" role="group" aria-label={row.label}>
          <strong>{row.label}</strong>
          <span class="count">{countText(row.count)}</span>
          {#each bulks as bulk (bulk)}
            <button
              type="button"
              class="small"
              aria-label={`${row.label}: ${bulkLabel(bulk)}`}
              onclick={() => {
                if (row.kind === 'say') say = bulkSay(bulk);
                else tones = bulkTones(bulk);
              }}
            >
              {bulkLabel(bulk)}
            </button>
          {/each}
        </div>
      {/each}
    </div>

    {#each soundGroups as group (group.id)}
      {@const name = t(`view.sound_group.${group.id}`)}
      {@const counts = soundCounts(group.events, choice)}
      {@const open = opened.includes(group.id)}
      <div class="group">
        <div class="group-head">
          <button
            type="button"
            class="toggle"
            aria-expanded={open}
            aria-controls={`sound-group-${group.id}`}
            onclick={() => toggleOpen(group.id)}
          >
            {name}
          </button>
          <span class="count">{groupCountText(counts)}</span>
          <span class="buttons">
            <button
              type="button"
              class="small"
              aria-label={`${name}: ${t('view.sound_all_on')}`}
              onclick={() => switchGroup(group.events, true)}
            >
              {t('view.sound_all_on')}
            </button>
            <button
              type="button"
              class="small"
              aria-label={`${name}: ${t('view.sound_all_off')}`}
              onclick={() => switchGroup(group.events, false)}
            >
              {t('view.sound_all_off')}
            </button>
          </span>
        </div>
        {#if open}
          <div class="table-frame compact" id={`sound-group-${group.id}`}>
            <table class="events">
              <thead>
                <tr>
                  <th scope="col">{t('view.say')}</th>
                  <th scope="col" class="mark">{t('view.say.speech')}</th>
                  <th scope="col" class="mark">{t('view.say.tone')}</th>
                </tr>
              </thead>
              <tbody>
                {#each group.events as event (event)}
                  {@const label = eventLabel(event)}
                  {@const sayKind = sayKindOf(event)}
                  {@const toneKind = toneKindOf(event)}
                  <tr>
                    <th scope="row">{label}</th>
                    <td class="mark">
                      {#if sayKind !== null}
                        <input
                          type="checkbox"
                          aria-label={`${label}: ${t('view.say.speech')}`}
                          checked={say.includes(sayKind)}
                          onchange={() => (say = toggleSay(say, sayKind))}
                        />
                      {/if}
                    </td>
                    <td class="mark">
                      {#if toneKind !== null}
                        <input
                          type="checkbox"
                          aria-label={`${label}: ${t('view.say.tone')}`}
                          checked={tones.includes(toneKind)}
                          onchange={() => (tones = toggleTone(tones, toneKind))}
                        />
                      {/if}
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
      </div>
    {/each}
  {/if}
</fieldset>

<style>
  .bulk {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 24px;
    padding: 8px 12px;
    border-radius: 10px;
    background: var(--bg);
  }

  .bulk-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .count {
    color: var(--muted);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }

  .bulk-row .count {
    margin-right: 4px;
  }

  .group {
    border: 1px solid var(--border);
    border-radius: 10px;
  }

  .group-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
    padding: 4px 10px;
  }

  .toggle {
    flex: 1 1 180px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 0;
    border: none;
    background: none;
    font-weight: 600;
    text-align: left;
  }

  /* An arrow that points down while open, as in the side menu. */
  .toggle::before {
    content: '';
    flex: none;
    width: 0;
    height: 0;
    border-top: 5px solid transparent;
    border-bottom: 5px solid transparent;
    border-left: 6px solid currentColor;
    transition: transform 0.15s;
  }

  .toggle[aria-expanded='true']::before {
    transform: rotate(90deg);
  }

  .group .table-frame {
    margin: 0 10px 10px;
  }

  .events tbody th {
    color: inherit;
    font-weight: normal;
    white-space: normal;
  }

  .events .mark {
    width: 80px;
    text-align: center;
  }

  .events input {
    cursor: pointer;
  }
</style>
