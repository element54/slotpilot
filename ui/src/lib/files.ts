// Choosing files in the browser (FilePicker.svelte).

/** Whether the browser lets a whole folder be chosen; those on phones
 * mostly do not. */
export const canPickFolders = (): boolean =>
  typeof HTMLInputElement !== 'undefined' &&
  'webkitdirectory' in HTMLInputElement.prototype &&
  !matchMedia('(pointer: coarse) and (hover: none)').matches;
