import { mount } from 'svelte';
import './app.css';
import App from './App.svelte';
import { parseRoute } from './lib/views/route';
import PresetView from './views/PresetView.svelte';
import ViewPage from './views/ViewPage.svelte';
import SetupPage from './SetupPage.svelte';
import SignupGuestPage from './SignupGuestPage.svelte';
import DesignSamplePage from './DesignSamplePage.svelte';
import { Api } from './lib/api';
import { needsSetup } from './lib/setup';
import { prepareDocument } from './lib/look';
import { appearance } from './lib/appearance/state.svelte';
import { printInLight } from './lib/print';

const target = document.getElementById('app')!;
const route = parseRoute(window.location.pathname, window.location.search);

/** Opens what the address names: a link to `/view/<design>` a read-only
 * race view (with `preview=1` as a preview in a frame), `/preset/<slug>`
 * one saved in the service, `/signup` the guests' sign-up page,
 * `/design-sample` the sample page of the interface that previews show;
 * any other, the app of race control, which has `/view` alone as the page
 * that builds such links. */
function open() {
  switch (route.page) {
    case 'view':
      return mount(ViewPage, {
        target,
        props: {
          settings: route.settings,
          replay: route.replay ?? null,
          preview: route.preview ?? false,
        },
      });
    case 'preset':
      return mount(PresetView, { target, props: { slug: route.slug } });
    case 'signup':
      return mount(SignupGuestPage, { target, props: { key: route.key } });
    case 'design-sample':
      return mount(DesignSamplePage, { target, props: { mode: route.mode } });
    default:
      return mount(App, { target });
  }
}

/** Opens the setup of the first administrator, a page of the interface
 * whatever the address. */
function setUp() {
  prepareDocument({ page: 'control' });
  return mount(SetupPage, { target });
}

// The area and colour scheme of the page the address names, set before any
// page mounts, already while the service is asked whether it still needs
// its setup.
prepareDocument(route);

// Paper is white: every page prints in the light colour scheme, whatever
// the screen shows (and, its style being for the screen only, without a
// theme). Installed once, before any page mounts.
printInLight(window, document);

// Until the first administrator exists, nothing but their setup opens.
// The look of the pages (the theme of each area) is asked for at the same
// time and written into the page before it mounts, so its first frame
// has it, and so is the theme a race view's link names for the display
// (`theme=<id>`; a preset's comes with the preset, PresetView.svelte);
// it waits at most `DEADLINE_MS`, then the page opens in the standard or
// the installation's theme and takes the theme when it comes.
const api = new Api();
void Promise.allSettled([
  needsSetup(() => api.me()),
  appearance.start(),
  appearance.showOwnTheme(route.page === 'view' ? route.settings.theme : null),
]).then(([setup]) => (setup.status === 'fulfilled' && setup.value ? setUp() : open()));
