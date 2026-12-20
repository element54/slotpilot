<script lang="ts">
  // The block `signup-qr`: the QR codes of the guests' sign-up as the slide
  // show shows them (SignupPoster.svelte), sized to the field, while race
  // control has the sign-up open (lib/blocks/signupQr.ts). What the codes
  // carry is read (`load`, without a login) when the block mounts and
  // whenever the status says they changed (`signupReadKey`), and again a
  // while after a read that failed (`followSignup`); while the sign-up is
  // closed, or cannot be read, the field stays empty. A preview shows an
  // example.
  import type { FormValues } from '../../lib/form/described';
  import type { MessageKey, Params } from '../../lib/i18n';
  import type { Status } from '../../lib/protocol';
  import {
    followSignup,
    signupReadKey,
    signupShown,
    signupWanted,
    type SignupSight,
  } from '../../lib/blocks/signupQr';
  import SignupPoster from '../../SignupPoster.svelte';

  let {
    status,
    preview,
    options,
    load,
    t,
  }: {
    status: Status | null;
    preview: boolean;
    options: Readonly<FormValues>;
    /** Reads the codes of the opening and the address of the links. */
    load: () => Promise<SignupSight>;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const wanted = $derived(signupWanted(status, preview));
  const readKey = $derived(signupReadKey(status, preview));
  let sight = $state<SignupSight | null>(null);
  $effect(() => {
    if (readKey === null) return;
    return followSignup(load, (read) => {
      sight = read;
    });
  });

  const shown = $derived(signupShown(wanted, sight?.signup ?? null, options));
  const base = $derived(sight?.origin ?? window.location.origin);
</script>

<div class="signup-block" class:pair={shown?.wifiName != null}>
  {#if shown !== null}
    <SignupPoster {t} key={shown.key} {base} wifiName={shown.wifiName} />
  {/if}
</div>

<style>
  .signup-block {
    flex: 1;
    min-width: 0;
    min-height: 0;
    container-type: size;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    color: var(--fg);
    font-size: min(6cqh, calc(20 * var(--v)));
    --poster-gap: 6%;
    --poster-code: min(80%, 62cqh);
  }

  .pair {
    --poster-code: min(42%, 62cqh);
  }
</style>
