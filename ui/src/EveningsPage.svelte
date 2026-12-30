<script lang="ts">
  import { shownName } from './lib/driverNames';
  import { limitParams, limits } from './lib/limits';
  // Race evenings: the list of evenings (the open one first) and of the
  // templates, a form for a template (its sections in order, each practice,
  // qualifying or race under a race profile), and a page per evening with
  // its overview (a row per driver: the place in the final race, pole,
  // best lap, a column per section linking to its result), the plan with
  // what is missing, print, exports and certificates. Everyone reads; race
  // control and administrators keep templates and delete evenings (an
  // evening is begun, driven and finished in race control's setup).
  import HelpTip from './HelpTip.svelte';

  import {
    eveningExportUrl,
    failureText,
    type Api,
    type CertificateTexts,
    type Evening,
    type EveningDetail,
    type EveningTemplate,
    type EveningTemplateInput,
    type Role,
    type SectionKind,
  } from './lib/api';
  import { confirmDelete } from './lib/confirm';
  import {
    cellText,
    eveningCertificatesOf,
    eveningPodiumIndices,
    eveningTexts,
    missingSections,
    placeText,
    sectionTitle,
    templateProblem,
  } from './lib/evening';
  import { formatSeconds, formatWhen } from './lib/format';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { pageUrl, type Editor } from './lib/menu';
  import { EditorFill, ListPage } from './lib/listPage.svelte';
  import { can } from './lib/permissions';
  import type { Snapshot, Status } from './lib/protocol';
  import type { Profile, RaceFile } from './lib/profiles';
  import type { Column } from './lib/table';
  import { withName } from './lib/results';
  import CertificatePrint from './CertificatePrint.svelte';
  import PrintHeader from './PrintHeader.svelte';
  import { appearance } from './lib/appearance/state.svelte';
  import { loadPrintSettings, printTrackLogo, printoutLogos } from './lib/printLogo';
  import type { PrintSettings } from './lib/api';
  import DataTable from './DataTable.svelte';
  import EveningStart from './EveningStart.svelte';
  import IconButton from './IconButton.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import EditorPanel from './EditorPanel.svelte';
  import Notice from './Notice.svelte';
  import { EditorForm } from './lib/editorForm.svelte';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import Award from '@lucide/svelte/icons/award';
  import Eye from '@lucide/svelte/icons/eye';
  import FileBraces from '@lucide/svelte/icons/file-braces';
  import FileSpreadsheet from '@lucide/svelte/icons/file-spreadsheet';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Play from '@lucide/svelte/icons/play';
  import Plus from '@lucide/svelte/icons/plus';
  import Printer from '@lucide/svelte/icons/printer';
  import Trash from '@lucide/svelte/icons/trash';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    role: Role | null;
    editor: Editor | null;
    onopen: (editor: Editor) => void;
    onclose: () => void;
    snapshot: Snapshot | null;
    status: Status | null;
    /** A race day began: on to the race page. */
    onbegun: () => void;
    onloginchange: () => void;
  }

  let {
    api,
    t,
    language,
    role,
    editor,
    onopen,
    onclose,
    snapshot,
    status,
    onbegun,
    onloginchange,
  }: Props = $props();

  const mayEdit = $derived(can(role, 'manage_evenings'));

  let evenings = $state<Evening[]>([]);
  let templates = $state<EveningTemplate[]>([]);
  let races = $state<Profile<RaceFile>[]>([]);

  /** The evening shown (`view`, `certificates`) with its overview. */
  let detail = $state<EveningDetail | null>(null);

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  const shownId = $derived(
    editor !== null && (editor.kind === 'view' || editor.kind === 'certificates')
      ? Number(editor.id)
      : null,
  );

  async function reload() {
    [evenings, templates] = await Promise.all([api.evenings(), api.eveningTemplates()]);
    // An evening not in the list is unknown: its view closes (EditorFill).
    if (shownId !== null && evenings.some((evening) => evening.id === shownId)) {
      detail = await api.evening(shownId);
    }
  }

  /** Everything as the service has it, and what went wrong. */
  const lists = new ListPage(reload, failed);

  /** Where the logos of printouts are served (the chosen track profile's
   * too), read again whenever another one shows; `null` while not known. */
  let printSettings = $state<PrintSettings | null>(null);
  $effect(() => {
    if (shownId === null) return;
    void loadPrintSettings(api).then((settings) => (printSettings = settings));
  });

  // The lists, and the evening shown, whenever another one shows; what
  // the page said stays (an unknown template closes its editor with an
  // error).
  $effect(() => {
    void shownId;
    detail = null;
    void lists.refresh();
  });

  $effect(() => {
    if (!mayEdit) return;
    api.races().then(
      (found) => (races = found),
      () => (races = []),
    );
  });

  const eveningHref = (id: number, kind: 'view' | 'certificates' = 'view') =>
    pageUrl('evenings', { kind, id: String(id) });
  const resultHref = (id: number) => pageUrl('results', { kind: 'view', id: String(id) });

  // ---- the lists ----

  const driven = (evening: Evening) =>
    evening.sections.filter((section) => section.status === 'done').length;

  const eveningColumns = $derived<Column<Evening>[]>([
    { id: 'name', label: t('evening.name'), sort: (row) => row.title },
    {
      id: 'started',
      label: t('evening.started'),
      sort: (row) => row.started_at,
      text: (row) => (row.started_at === null ? '–' : formatWhen(row.started_at, language)),
    },
    {
      id: 'sections',
      label: t('evening.sections'),
      numeric: true,
      text: (row) => `${driven(row)} / ${row.sections.length}`,
    },
    { id: 'actions', label: '' },
  ]);

  const templateColumns = $derived<Column<EveningTemplate>[]>([
    { id: 'name', label: t('evening.name'), sort: (row) => row.name },
    {
      id: 'sections',
      label: t('evening.sections'),
      text: (row) => row.sections.map((section) => t(`kind.${section.kind}`)).join(' · '),
    },
    { id: 'actions', label: '' },
  ]);

  async function removeEvening(evening: Pick<Evening, 'id' | 'title'>) {
    if (!(await confirmDelete(t, evening.title, t('evening.delete_consequence')))) return;
    if (await lists.change(() => api.deleteEvening(evening.id))) onclose();
  }

  async function removeTemplate(template: EveningTemplate) {
    const consequence = t('evening.template_delete_consequence');
    if (!(await confirmDelete(t, template.name, consequence))) return;
    void lists.change(() => api.deleteEveningTemplate(template.id));
  }

  // ---- driving a planned evening ----

  const starting = $derived(
    editor?.kind === 'start' && mayEdit
      ? (evenings.find((evening) => String(evening.id) === editor.id) ?? null)
      : null,
  );

  // ---- the template form ----

  const formOpen = $derived(
    editor !== null && (editor.kind === 'new' || editor.kind === 'edit') && mayEdit,
  );

  let input = $state<EveningTemplateInput>({ name: '', sections: [] });
  /** The form as filled, to ask before its changes are lost. */
  const form = new EditorForm(() => input);
  const editors = new EditorFill({
    form,
    unknown: () => {
      lists.error = t('table.not_found');
      onclose();
    },
  });

  $effect(() => {
    editors.follow(editor, lists.loaded, (shown) => {
      if (shown.kind === 'new') {
        input = { name: '', sections: [{ kind: 'race', race_profile: '' }] };
      } else if (shown.kind === 'edit') {
        const found = templates.find((template) => String(template.id) === shown.id);
        if (found === undefined) return false;
        input = {
          name: found.name,
          sections: found.sections.map((section) => ({ ...section })),
        };
      } else {
        return evenings.some((evening) => String(evening.id) === shown.id);
      }
      return true;
    });
  });

  const kinds: SectionKind[] = ['practice', 'qualifying', 'race'];

  function addSection() {
    const last = input.sections.at(-1);
    input.sections.push({ kind: 'race', race_profile: last?.race_profile ?? '' });
  }

  function move(index: number, by: -1 | 1) {
    const [section] = input.sections.splice(index, 1);
    input.sections.splice(index + by, 0, section);
  }

  async function saveTemplate(): Promise<boolean> {
    const problem = templateProblem(input);
    if (problem !== null) {
      lists.error = t(problem, limitParams);
      return false;
    }
    const body: EveningTemplateInput = { name: input.name.trim(), sections: input.sections };
    const id = editor?.kind === 'edit' ? Number(editor.id) : null;
    return lists.change(() =>
      id === null ? api.createEveningTemplate(body) : api.updateEveningTemplate(id, body),
    );
  }

  // ---- an evening's page ----

  const shown = $derived(detail?.evening ?? null);
  const overview = $derived(detail?.overview ?? null);
  const missing = $derived(
    overview === null
      ? ''
      : missingSections(overview.sections)
          .map((index) => sectionTitle(overview.sections[index], index, t))
          .join(', '),
  );
  const finalTitle = $derived(
    overview === null || overview.final_race === null
      ? null
      : sectionTitle(overview.sections[overview.final_race], overview.final_race, t),
  );

  // ---- certificates ----

  let certificateTexts = $state<CertificateTexts>({
    event: '',
    location: '',
    date: '',
    signature: '',
  });
  $effect(() => {
    if (detail !== null) certificateTexts = eveningTexts(detail, language, t);
  });
  const certificates = $derived(detail === null ? [] : eveningCertificatesOf(detail, language));
</script>

<Notice notice={lists.message} overEditor={formOpen} />

{#snippet newTemplate()}
  <button class="primary" onclick={() => onopen({ kind: 'new' })}>
    <Plus />{t('evening.template_new')}
  </button>
{/snippet}

{#if starting !== null}
  <EveningStart
    {api}
    {t}
    {language}
    day={starting}
    {snapshot}
    {status}
    {onbegun}
    onback={onclose}
    {onloginchange}
  />
{:else if editor === null || (!formOpen && editor.kind !== 'view' && editor.kind !== 'certificates')}
  <section class="list-page">
    <h2>{t('evening.title')}</h2>
    <DataTable
      rows={evenings}
      columns={eveningColumns}
      key={(row) => row.id}
      {t}
      label={t('evening.title')}
      empty={t('evening.none')}
      loading={!lists.loaded && lists.error === null}
      rowOpen={(evening) => onopen({ kind: 'view', id: String(evening.id) })}
      search={false}
    >
      {#snippet cell(evening, column)}
        {#if column.id === 'name'}
          <a
            class="title"
            href={eveningHref(evening.id)}
            onclick={(event) => {
              event.preventDefault();
              onopen({ kind: 'view', id: String(evening.id) });
            }}
          >
            {evening.title}
          </a>
          {#if evening.status === 'under_way'}
            <span class="state-badge">{t('evening.open_badge')}</span>
          {/if}
        {:else if column.text}
          {column.text(evening)}
        {:else}
          <div class="row-actions">
            {#if mayEdit && evening.status === 'planned'}
              <button onclick={() => onopen({ kind: 'start', id: String(evening.id) })}>
                <Play />{t('race_day.drive')}
              </button>
            {/if}
            <IconButton
              icon={Eye}
              label={t('evening.open')}
              onclick={() => onopen({ kind: 'view', id: String(evening.id) })}
            />
            {#if mayEdit}
              <DeleteButton label={t('evening.delete')} onclick={() => removeEvening(evening)} />
            {/if}
          </div>
        {/if}
      {/snippet}
    </DataTable>

    <h3>{t('evening.templates')}</h3>
    <DataTable
      rows={templates}
      columns={templateColumns}
      key={(row) => row.id}
      {t}
      label={t('evening.templates')}
      empty={t('evening.templates_none')}
      loading={!lists.loaded && lists.error === null}
      toolbar={mayEdit ? newTemplate : undefined}
      rowOpen={mayEdit
        ? (template) => onopen({ kind: 'edit', id: String(template.id) })
        : undefined}
      search={false}
    >
      {#snippet cell(template, column)}
        {#if column.id === 'name'}
          {template.name}
        {:else if column.text}
          {column.text(template)}
        {:else if mayEdit}
          <div class="row-actions">
            <IconButton
              icon={Pencil}
              label={t('evening.template_edit')}
              onclick={() => onopen({ kind: 'edit', id: String(template.id) })}
            />
            <DeleteButton
              label={t('evening.template_delete')}
              onclick={() => removeTemplate(template)}
            />
          </div>
        {/if}
      {/snippet}
    </DataTable>
  </section>
{:else if formOpen}
  <EditorPanel
    {t}
    title={editor?.kind === 'new' ? t('evening.template_new') : t('evening.template_edit')}
    {form}
    onsave={saveTemplate}
    onback={onclose}
  >
    <label>
      <span>{t('evening.name')}</span>
      <input
        bind:value={input.name}
        required
        maxlength={limits.evening_name_chars}
        autocomplete="off"
      />
    </label>
    <fieldset>
      <legend>{t('evening.sections')}<HelpTip {t} text={t('evening.template_hint')} /></legend>
      <ol class="sections">
        {#each input.sections as section, index (index)}
          <li class="inline-fields">
            <select bind:value={section.kind} aria-label={t('evening.section_kind')}>
              {#each kinds as kind (kind)}
                <option value={kind}>{t(`kind.${kind}`)}</option>
              {/each}
            </select>
            <select
              bind:value={section.race_profile}
              aria-label={t('evening.section_profile')}
              required
            >
              <option value="" disabled>{t('evening.section_profile')}</option>
              {#each races as race (race.id)}
                <option value={race.id}>{race.profile.name}</option>
              {/each}
              {#if section.race_profile !== '' && !races.some((race) => race.id === section.race_profile)}
                <option value={section.race_profile}>{section.race_profile}</option>
              {/if}
            </select>
            <span class="row-actions">
              <IconButton
                icon={ArrowUp}
                label={t('evening.move_up')}
                disabled={index === 0}
                onclick={() => move(index, -1)}
              />
              <IconButton
                icon={ArrowDown}
                label={t('evening.move_down')}
                disabled={index === input.sections.length - 1}
                onclick={() => move(index, 1)}
              />
              <DeleteButton
                label={t('evening.remove_section')}
                disabled={input.sections.length === 1}
                onclick={() => input.sections.splice(index, 1)}
              />
            </span>
          </li>
        {/each}
      </ol>
      <div class="buttons">
        <button
          type="button"
          onclick={addSection}
          disabled={input.sections.length >= limits.evening_sections}
        >
          <Plus />{t('evening.add_section')}
        </button>
      </div>
    </fieldset>
  </EditorPanel>
{:else if editor?.kind === 'certificates' && detail !== null}
  <CertificatePrint
    {api}
    {t}
    {language}
    {role}
    title={detail.evening.title}
    {certificates}
    podium={() => eveningPodiumIndices(detail!)}
    key={detail.evening.id}
    bind:texts={certificateTexts}
    subtitle={finalTitle ?? ''}
    trackLogo={printTrackLogo(printSettings)}
    onkeep={() => {}}
    onreset={() => detail && (certificateTexts = eveningTexts(detail, language, t))}
    resetDisabled={false}
    hint={t('certificates.not_saved')}
    onback={() => onopen({ kind: 'view', id: String(detail!.evening.id) })}
    onfailed={(problem) => (lists.error = failed(problem))}
  />
{:else if shown !== null && overview !== null}
  <section class="evening">
    <div class="actions no-print">
      <button onclick={onclose}><ArrowLeft />{t('table.back')}</button>
      <button onclick={() => window.print()}><Printer />{t('results.print')}</button>
      <a
        class="button"
        href={eveningHref(shown.id, 'certificates')}
        onclick={(event) => {
          event.preventDefault();
          onopen({ kind: 'certificates', id: String(shown!.id) });
        }}
      >
        <Award />{t('results.certificates')}
      </a>
      <a class="button" href={eveningExportUrl(shown.id, 'json')} download>
        <FileBraces />{t('results.export_json')}
      </a>
      <a class="button" href={eveningExportUrl(shown.id, 'csv')} download>
        <FileSpreadsheet />{t('results.export_csv')}
      </a>
      {#if mayEdit}
        <button class="danger" onclick={() => removeEvening(shown!)}>
          <Trash />{t('evening.delete')}
        </button>
      {/if}
    </div>

    <article class="sheet">
      <PrintHeader
        {t}
        logos={printoutLogos(
          printSettings,
          printTrackLogo(printSettings),
          appearance.logo('display', 'light'),
        )}
      />
      <h2>
        {shown.title}
        {#if shown.status !== 'planned'}
          <span class="state-badge">
            {shown.status === 'under_way' ? t('evening.open_badge') : t('evening.finished')}
          </span>
        {/if}
      </h2>
      <dl class="facts">
        {#if shown.started_at !== null}
          <dt>{t('evening.started')}</dt>
          <dd>{formatWhen(shown.started_at, language)}</dd>
        {/if}
        {#if shown.finished_at !== null}
          <dt>{t('evening.finished')}</dt>
          <dd>{formatWhen(shown.finished_at, language)}</dd>
        {/if}
      </dl>
      {#if missing !== ''}
        <p><strong>{t('evening.missing', { sections: missing })}</strong></p>
      {/if}

      <h3>{t('evening.overview')}</h3>
      {#if overview.rows.length === 0}
        <p class="muted">{t('evening.no_rows')}</p>
      {:else}
        {#if overview.final_race === null}
          <p class="muted">{t('evening.no_race')}</p>
        {:else if !overview.final_decided}
          <p class="hint">{t('evening.final_open')}</p>
        {/if}
        <div class="table-frame">
          <table class="overview">
            <thead>
              <tr>
                <th class="num">{t('evening.column.place')}</th>
                <th>{t('evening.column.name')}</th>
                <th class="num">{t('evening.column.best')}</th>
                {#each overview.sections as section, index (index)}
                  <th class="num" class:final={index === overview.final_race}>
                    {#if section.result !== null}
                      <a class="title" href={resultHref(section.result)}>
                        {sectionTitle(section, index, t)}
                      </a>
                    {:else}
                      <span class="muted">{sectionTitle(section, index, t)}</span>
                    {/if}
                  </th>
                {/each}
              </tr>
            </thead>
            <tbody>
              {#each overview.rows as row (row.competitor.key)}
                <tr>
                  <td class="num total">{placeText(row, t)}</td>
                  <td>
                    {shownName(row.competitor)}
                    {#if row.pole}
                      <span class="mark" title={t('evening.pole_mark')}>
                        {t('evening.column.pole')}
                      </span>
                    {/if}
                  </td>
                  <td class="num" class:fastest={row.fastest_lap}>
                    <span title={row.fastest_lap ? t('evening.fastest_mark') : undefined}>
                      {formatSeconds(row.best_lap_s)}
                    </span>
                  </td>
                  {#each row.cells as cell, index (index)}
                    <td class="num" class:final={index === overview.final_race}>
                      {cellText(cell, overview.sections[index].kind, t)}
                    </td>
                  {/each}
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        <p class="hint">{t('evening.legend')}</p>
      {/if}

      <h3>{t('evening.plan')}</h3>
      <ol class="plan">
        {#each overview.sections as section, index (index)}
          <li>
            <strong>{sectionTitle(section, index, t)}</strong>
            <span class="state-badge" class:muted={section.status !== 'done'}>
              {t(`evening.status.${section.status}`)}
            </span>
            {#if section.result !== null}
              <a class="title" href={resultHref(section.result)}>
                {withName(section.name, formatWhen(section.started_at ?? '', language), t)}
              </a>
            {:else if section.status === 'done'}
              <span class="muted">{t('evening.result_gone')}</span>
            {/if}
          </li>
        {/each}
      </ol>
    </article>
  </section>
{/if}

<style>
  .evening {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  .danger {
    margin-left: auto;
  }

  .sheet > dl {
    margin-block: 1em;
  }

  .overview .total {
    font-weight: 700;
  }

  .overview .final {
    font-weight: 600;
  }

  .overview .fastest {
    color: var(--fastest);
    font-weight: 700;
  }

  .mark {
    margin-left: 0.5em;
    font-size: 0.8em;
    font-weight: 700;
    color: var(--accent);
  }

  .sections,
  .plan {
    margin: 0;
    padding-left: 1.5em;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .sections li,
  .plan li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }

  /* The race profiles take the rest of the line, so the buttons of all
     sections line up. */
  .sections select:last-of-type {
    flex: 1 1 14em;
    min-width: 0;
  }

  @media print {
    .no-print {
      display: none;
    }

    .sheet table {
      break-inside: avoid;
    }
  }
</style>
