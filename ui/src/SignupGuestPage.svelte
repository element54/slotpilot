<script lang="ts">
  // The page a guest's phone opens from the sign-up's QR code
  // (`/signup?key=…`), without a login: name, spoken name, a photo from the
  // camera and the car (one of the list, or a new one with a photo). The
  // phone keeps every sign-up it made (`localStorage`) and shows what
  // became of each: waiting, confirmed (with a button to the phone view)
  // or not taken. One the service forgot (decided ones go after a while)
  // is dropped without a word.
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import Hourglass from '@lucide/svelte/icons/hourglass';
  import Send from '@lucide/svelte/icons/send';
  import Smartphone from '@lucide/svelte/icons/smartphone';
  import UserPlus from '@lucide/svelte/icons/user-plus';
  import CircleX from '@lucide/svelte/icons/circle-x';
  import ImageUpload from './ImageUpload.svelte';
  import Logo from './Logo.svelte';
  import { Api, ApiError, apiErrorText, type SignupCarChoice } from './lib/api';
  import { translate, type MessageKey, type Params } from './lib/i18n';
  import { limitParams } from './lib/limits';
  import { browserLanguage, browserScheme, showPageIn } from './lib/look';
  import { CAMERA_ACCEPT } from './lib/photo';
  import { poll } from './lib/poll';
  import {
    afterStatusFailure,
    draftProblems,
    emptyDraft,
    keep,
    KEPT_KEY,
    MAX_NAME_CHARS,
    MAX_SPOKEN_CHARS,
    phoneViewLink,
    readKept,
    signupInput,
    stillWaiting,
    type KeptSignup,
    type KeptState,
  } from './lib/signup';

  interface Props {
    /** The key of the link; `null` without one. */
    key: string | null;
  }

  let { key }: Props = $props();

  const api = new Api();
  const language = browserLanguage();
  showPageIn(language, browserScheme());
  const t = (k: MessageKey, params?: Params) => translate(language, k, params);

  let formState = $state<'loading' | 'open' | 'closed' | 'failed'>('loading');
  let cars = $state<SignupCarChoice[]>([]);
  let kept = $state<KeptSignup[]>(readKept(localStorage.getItem(KEPT_KEY)));
  let states = $state<Record<string, KeptState>>({});
  let adding = $state(false);

  let draft = $state(emptyDraft());
  let photo = $state<Blob | null>(null);
  let carPhoto = $state<Blob | null>(null);
  let photoUrl = $state<string | null>(null);
  let carPhotoUrl = $state<string | null>(null);
  let preparing = $state(false);
  let tried = $state(false);
  let sending = $state(false);
  let error = $state<string | null>(null);

  const problems = $derived(draftProblems(draft));
  const showForm = $derived(formState === 'open' && (kept.length === 0 || adding));

  async function loadForm() {
    if (key === null) {
      formState = 'closed';
      return;
    }
    try {
      const form = await api.signupForm(key);
      cars = form.cars;
      formState = 'open';
    } catch (failure) {
      formState =
        failure instanceof ApiError && failure.code === 'signup_closed' ? 'closed' : 'failed';
    }
  }

  async function loadStates() {
    for (const item of [...kept]) {
      try {
        states[item.token] = (await api.signupStatus(item.token)).state;
      } catch (failure) {
        const left = afterStatusFailure(kept, item.token, failure);
        if (left !== kept) {
          kept = left;
          localStorage.setItem(KEPT_KEY, JSON.stringify(kept));
          delete states[item.token];
        }
      }
    }
  }

  void loadForm();

  // While a sign-up waits, ask now and then whether race control decided.
  $effect(() => {
    if (kept.length === 0) return;
    const waiting = Object.keys(states).length < kept.length || stillWaiting(Object.values(states));
    if (!waiting) return;
    return poll(loadStates, 5000);
  });

  function preview(blob: Blob | null, old: string | null): string | null {
    if (old) URL.revokeObjectURL(old);
    return blob ? URL.createObjectURL(blob) : null;
  }

  function setPhoto(blob: Blob | null) {
    photo = blob;
    photoUrl = preview(blob, photoUrl);
  }

  function setCarPhoto(blob: Blob | null) {
    carPhoto = blob;
    carPhotoUrl = preview(blob, carPhotoUrl);
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    tried = true;
    if (problems.length > 0 || key === null || sending || preparing) return;
    sending = true;
    error = null;
    try {
      const signed = await api.signUp(
        key,
        signupInput(draft),
        photo,
        draft.car === 'new' ? carPhoto : null,
      );
      kept = keep(kept, { token: signed.token, name: signed.signup.name });
      localStorage.setItem(KEPT_KEY, JSON.stringify(kept));
      states[signed.token] = signed.signup.state;
      draft = emptyDraft();
      setPhoto(null);
      setCarPhoto(null);
      tried = false;
      adding = false;
    } catch (failure) {
      error = apiErrorText(failure, t);
      if (failure instanceof ApiError && failure.code === 'signup_closed') formState = 'closed';
    } finally {
      sending = false;
    }
  }

  function stateText(state: KeptState | undefined): string {
    switch (state) {
      case 'accepted':
        return t('signup.guest.accepted');
      case 'rejected':
        return t('signup.guest.rejected');
      default:
        return t('signup.guest.pending');
    }
  }
</script>

<main class="signup-guest">
  <Logo height="44px" />
  <h1>{t('signup.guest.title')}</h1>

  {#each [...kept].reverse() as item (item.token)}
    {@const state = states[item.token]}
    <section class="panel kept" data-state={state ?? 'pending'}>
      <div class="kept-head">
        {#if state === 'accepted'}<CircleCheck />{:else if state === 'rejected'}<CircleX
          />{:else}<Hourglass />{/if}
        <div>
          <strong>{item.name}</strong>
          <p role="status">{stateText(state)}</p>
        </div>
      </div>
      {#if state === 'accepted'}
        <a class="button primary" href={phoneViewLink()}>
          <Smartphone />{t('signup.guest.phone_view')}
        </a>
      {/if}
    </section>
  {/each}

  {#if formState === 'loading'}
    <p class="muted" role="status">{t('state.loading')}</p>
  {:else if formState === 'closed'}
    <p class="warning">{t('signup.guest.closed')}</p>
  {:else if formState === 'failed'}
    <p class="error" role="alert">{t('signup.guest.unreachable')}</p>
  {:else if !showForm}
    <button type="button" onclick={() => (adding = true)}>
      <UserPlus />{t('signup.guest.another')}
    </button>
  {/if}

  {#if showForm}
    <form class="panel form" onsubmit={submit} novalidate>
      <p>{t('signup.guest.intro')}</p>
      <fieldset class="plain" disabled={sending}>
        <legend>{t('signup.guest.you')}</legend>
        <label>
          <span>{t('signup.guest.first_name')}</span>
          <input
            bind:value={draft.firstName}
            autocomplete="given-name"
            maxlength={MAX_NAME_CHARS + 10}
            aria-invalid={tried && problems.includes('first_name')}
          />
        </label>
        {#if tried && problems.includes('first_name')}
          <p class="error">{t('signup.guest.need_first_name')}</p>
        {/if}
        <label>
          <span>{t('signup.guest.last_name')}</span>
          <input
            bind:value={draft.lastName}
            autocomplete="family-name"
            maxlength={MAX_NAME_CHARS + 10}
          />
        </label>
        <label>
          <span>{t('signup.guest.spoken_name')}</span>
          <input bind:value={draft.spokenName} maxlength={MAX_SPOKEN_CHARS + 10} />
          <small class="hint">{t('signup.guest.spoken_hint')}</small>
        </label>
        <ImageUpload
          {t}
          image={photoUrl}
          fallback={t('signup.guest.no_photo')}
          chooseLabel={t('signup.guest.take_photo')}
          removeLabel={t('signup.guest.remove_photo')}
          accept={CAMERA_ACCEPT}
          capture="user"
          disabled={sending}
          onpick={setPhoto}
          onremove={() => setPhoto(null)}
          onerror={(text) => (error = text)}
          onbusy={(busy) => (preparing = busy)}
        />
      </fieldset>

      <fieldset class="plain" disabled={sending}>
        <legend>{t('signup.guest.car')}</legend>
        <div class="car-choice" role="radiogroup">
          <label class="check">
            <input type="radio" bind:group={draft.car} value="new" />{t('signup.guest.car_new')}
          </label>
          {#if cars.length > 0}
            <label class="check">
              <input type="radio" bind:group={draft.car} value="saved" />{t(
                'signup.guest.car_saved',
              )}
            </label>
          {/if}
          <label class="check">
            <input type="radio" bind:group={draft.car} value="none" />{t('signup.guest.car_none')}
          </label>
        </div>
        {#if draft.car === 'saved'}
          <label>
            <span>{t('signup.guest.car_pick')}</span>
            <select bind:value={draft.savedCar}>
              <option value="">—</option>
              {#each cars as car (car.id)}
                <option value={String(car.id)}>{car.name}</option>
              {/each}
            </select>
          </label>
          {#if tried && problems.includes('saved_car')}
            <p class="error">{t('signup.guest.need_saved_car')}</p>
          {/if}
        {:else if draft.car === 'new'}
          <label>
            <span>{t('signup.guest.maker')}</span>
            <input bind:value={draft.maker} maxlength={MAX_NAME_CHARS + 10} />
          </label>
          <label>
            <span>{t('signup.guest.model')}</span>
            <input bind:value={draft.model} maxlength={MAX_NAME_CHARS + 10} />
          </label>
          {#if tried && problems.includes('new_car')}
            <p class="error">{t('signup.guest.need_new_car')}</p>
          {/if}
          <ImageUpload
            {t}
            image={carPhotoUrl}
            fallback={t('signup.guest.no_photo')}
            chooseLabel={t('signup.guest.take_car_photo')}
            removeLabel={t('signup.guest.remove_photo')}
            accept={CAMERA_ACCEPT}
            capture="environment"
            disabled={sending}
            onpick={setCarPhoto}
            onremove={() => setCarPhoto(null)}
            onerror={(text) => (error = text)}
            onbusy={(busy) => (preparing = busy)}
          />
        {/if}
      </fieldset>

      {#if tried && problems.includes('too_long')}
        <p class="error">{t('signup.guest.too_long', limitParams)}</p>
      {/if}
      {#if error}
        <p class="error" role="alert">{error}</p>
      {/if}
      <div class="buttons">
        {#if kept.length > 0}
          <button type="button" onclick={() => (adding = false)}>{t('action.cancel')}</button>
        {/if}
        <button class="primary" type="submit" disabled={sending || preparing}>
          <Send />{sending ? t('signup.guest.sending') : t('signup.guest.send')}
        </button>
      </div>
    </form>
  {/if}
</main>

<style>
  .signup-guest {
    max-width: 480px;
    margin: 0 auto;
    padding: 24px 16px 48px;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 16px;
  }

  .signup-guest > :global(.logo) {
    align-self: center;
  }

  h1 {
    margin: 0;
    text-align: center;
    font-size: var(--text-2xl);
  }

  .kept {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .kept-head {
    display: flex;
    gap: 12px;
    align-items: center;
  }

  .kept-head > :global(svg) {
    flex: none;
    width: 32px;
    height: 32px;
    color: var(--muted);
  }

  .kept[data-state='accepted'] .kept-head > :global(svg) {
    color: var(--running-dot);
  }

  .kept[data-state='rejected'] .kept-head > :global(svg) {
    color: var(--button-danger);
  }

  .kept-head p {
    margin: 2px 0 0;
  }

  .car-choice {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  form input,
  form select {
    font-size: 16px;
  }

  .buttons {
    justify-content: flex-end;
  }
</style>
