// An image (a car's) or a sound (a winner melody) chosen in a form, sent
// only when the form is saved: kept as it is, replaced by a new one, or
// removed.

export type ImageChange =
  { kind: 'keep' } | { kind: 'new'; image: Blob; url: string } | { kind: 'remove' };

export const keepImage: ImageChange = { kind: 'keep' };

/** What the form shows: the saved image (`saved`, its address), the one
 * chosen, or none once it is removed. */
export function shownImage(saved: string | null, change: ImageChange): string | null {
  if (change.kind === 'new') return change.url;
  if (change.kind === 'remove') return null;
  return saved;
}

/** Sends the change once the record is saved; `hadImage` says whether it
 * had one before, so removing none sends nothing. */
export async function applyImageChange(
  change: ImageChange,
  hadImage: boolean,
  target: { upload: (image: Blob) => Promise<unknown>; remove: () => Promise<unknown> },
): Promise<void> {
  if (change.kind === 'new') await target.upload(change.image);
  else if (change.kind === 'remove' && hadImage) await target.remove();
}
