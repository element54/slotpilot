// Changing something on a list page: do it, then load the list again,
// whether it worked or not, so the page shows what the service holds.

export interface ChangeOutcome {
  /** Whether the change itself worked. */
  ok: boolean;
  /** Why the change, else the reload, failed; `null` if neither did. */
  error: string | null;
}

/** Runs `work`, then `reload`; `failed` turns an error into its text. */
export async function changeThenReload(
  work: () => Promise<unknown>,
  reload: () => unknown,
  failed: (reason: unknown) => string,
): Promise<ChangeOutcome> {
  let error: string | null = null;
  let ok = true;
  try {
    await work();
  } catch (reason) {
    error = failed(reason);
    ok = false;
  }
  try {
    await reload();
  } catch (reason) {
    error ??= failed(reason);
  }
  return { ok, error };
}
