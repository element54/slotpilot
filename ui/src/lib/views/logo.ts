// The one logo of a race view: the track profile's, else the logo of the
// display's theme, else SlotPilot's, in the version for the colour scheme
// (light lettering on dark pages, dark lettering on light ones). One that
// does not load gives way to the next (RaceLogo.svelte). The display may
// hide it (the link's or preset's `track_logo`). The block `logo` puts the
// layout's own image first (lib/blocks/logo.ts). See
// docs/development/views.md, "The logo".

/** SlotPilot's logo for pages in `scheme`. */
export function slotpilotLogo(scheme: 'light' | 'dark'): string {
  return scheme === 'dark' ? '/logo-dark.svg' : '/logo-light.svg';
}

/** The logos a race view tries in turn: the track's (`track`), the
 * theme's (`theme`), then SlotPilot's; an empty or missing address is
 * left out. */
export function viewLogos(
  track: string | null,
  theme: string | null,
  scheme: 'light' | 'dark',
): string[] {
  return [track, theme, slotpilotLogo(scheme)].filter(
    (address): address is string => address !== null && address !== '',
  );
}

/** The logo a race view shows: the first of `viewLogos`; `null` when the
 * display hides it (`show` false). */
export function shownLogo(
  show: boolean,
  track: string | null,
  theme: string | null,
  scheme: 'light' | 'dark',
): string | null {
  return show ? viewLogos(track, theme, scheme)[0] : null;
}
