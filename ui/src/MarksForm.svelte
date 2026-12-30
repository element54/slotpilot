<script lang="ts">
  // Fields for how far cars got along the track, in marks: the metre laps
  // that count, and below them, visibly optional, where cars stand that go
  // on in their driver's next heat. It knows nothing of the page around it:
  // what it asks for comes in as fields (lib/markEntry.ts), what was
  // entered goes out as `onconfirm`, so a panel and a dialog show the same.
  // Enter goes on to the next field and confirms from the last: what is
  // confirmed too soon often cannot be changed.
  import Check from '@lucide/svelte/icons/check';
  import type { MarkField } from './lib/markEntry';
  import type { Translate } from './lib/i18n';
  import { metreLapMarks, metreLapProblem } from './lib/metreLaps';

  interface Props {
    fields: readonly MarkField[];
    /** Fields that may stay empty and count for nothing. */
    optional?: readonly MarkField[];
    /** What stands above `optional` where both are shown. */
    optionalTitle?: string;
    /** How many marks a lap has; `null`: any number is taken. */
    perLap: number | null;
    confirmLabel: string;
    /** Nothing to confirm while every field is as it began. */
    onlyChanges?: boolean;
    /** What it confirms cannot be undone: the button is red. */
    danger?: boolean;
    /** The marks of `fields`, then of `optional`; `null` for an empty one. */
    onconfirm: (marks: (number | null)[]) => void;
    /** With it, the form has a button to cancel. */
    oncancel?: () => void;
    /** Its text, if not "Cancel". */
    cancelLabel?: string;
    t: Translate;
  }

  let {
    fields,
    optional = [],
    optionalTitle,
    perLap,
    confirmLabel,
    onlyChanges = false,
    danger = false,
    onconfirm,
    oncancel,
    cancelLabel,
    t,
  }: Props = $props();

  const id = $props.id();

  const all = $derived([...fields, ...optional]);
  /** What was typed, by the field's key; else it shows what it starts with. */
  let typed = $state<Record<string, string>>({});
  const shown = (field: MarkField) => typed[field.key] ?? String(field.initial ?? '');
  const problem = (field: MarkField) => metreLapProblem(shown(field), perLap);
  const problems = $derived(all.map(problem));
  const marks = $derived(metreLapMarks(all.map(shown), all.length, perLap));
  const changed = $derived(
    marks !== null && marks.some((mark, index) => mark !== all[index].initial),
  );

  /** Enter in any field but the last goes on to the next. */
  function onkeydown(event: KeyboardEvent & { currentTarget: HTMLInputElement }) {
    if (event.key !== 'Enter' || event.isComposing) return;
    const inputs = [...(event.currentTarget.form?.querySelectorAll('input') ?? [])];
    const next = inputs[inputs.indexOf(event.currentTarget) + 1];
    if (next === undefined) return;
    event.preventDefault();
    next.focus();
    next.select();
  }

  function confirm(event: SubmitEvent) {
    event.preventDefault();
    if (marks !== null && (changed || !onlyChanges)) onconfirm(marks);
  }
</script>

{#snippet row(field: MarkField, counts: boolean)}
  <label class:colored={field.color !== undefined} style:--lane-color={field.color}>
    <span class="who">
      <span><strong>{field.name}</strong> {field.detail}</span>
      {#if field.note && typed[field.key] === undefined}
        <span class="note" id="{id}-{field.key}">{field.note}</span>
      {/if}
    </span>
    <input
      type="text"
      inputmode="numeric"
      autocomplete="off"
      enterkeyhint={field.key === all.at(-1)?.key ? 'done' : 'next'}
      {onkeydown}
      placeholder={counts ? '0' : '–'}
      aria-label="{t(
        counts ? 'metre_lap.field' : 'positions.field',
      )} – {field.name} · {field.detail}"
      aria-invalid={problem(field) !== null || undefined}
      aria-describedby={field.note && typed[field.key] === undefined
        ? `${id}-${field.key}`
        : undefined}
      bind:value={() => shown(field), (text) => (typed[field.key] = text)}
    />
  </label>
{/snippet}

<form onsubmit={confirm}>
  {#each fields as field (field.key)}{@render row(field, true)}{/each}
  {#if optional.length > 0}
    <fieldset class:apart={fields.length > 0}>
      {#if optionalTitle}<legend>{optionalTitle}</legend>{/if}
      {#each optional as field (field.key)}{@render row(field, false)}{/each}
    </fieldset>
  {/if}
  {#if problems.includes('invalid')}
    <p class="error" role="alert">{t('metre_lap.invalid')}</p>
  {/if}
  {#if perLap !== null && problems.includes('too_large')}
    <p class="error" role="alert">
      {t('metre_lap.too_large', { count: perLap, largest: perLap - 1 })}
    </p>
  {/if}
  <div class="buttons">
    {#if oncancel}
      <button type="button" onclick={oncancel}>{cancelLabel ?? t('action.cancel')}</button>
    {/if}
    <button
      class:primary={!danger}
      class:danger
      disabled={marks === null || (onlyChanges && !changed)}
    >
      <Check />{confirmLabel}
    </button>
  </div>
</form>

<style>
  form,
  fieldset {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  fieldset {
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }

  fieldset.apart {
    margin-top: 6px;
    padding-top: 10px;
    border-top: 1px dashed var(--border);
  }

  legend {
    float: left;
    padding: 0;
    color: var(--muted);
    font-size: var(--text-sm);
  }

  label {
    display: flex;
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    color: var(--text);
    font-weight: 400;
  }

  label.colored {
    padding-left: 10px;
    border-left: 8px solid var(--lane-color);
  }

  .who {
    display: flex;
    flex-direction: column;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .note {
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .buttons {
    justify-content: end;
  }

  input {
    flex: none;
    box-sizing: border-box;
    width: 6em;
    text-align: right;
  }
</style>
