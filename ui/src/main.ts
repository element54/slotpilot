import { mount } from 'svelte';
import './app.css';
import App from './App.svelte';
import { parseRoute } from './lib/views/route';
import PresetView from './views/PresetView.svelte';
import ViewChooser from './views/ViewChooser.svelte';
import ViewPage from './views/ViewPage.svelte';
import SetupPage from './SetupPage.svelte';
import { Api } from './lib/api';
import { needsSetup } from './lib/setup';

const target = document.getElementById('app')!;
const route = parseRoute(window.location.pathname, window.location.search);

/** Opens what the address names: a link to `/view/<design>` a read-only
 * race view, `/preset/<slug>` one saved in the service, `/view` alone the
 * page that builds such links; any other, race control. */
function open() {
  return route.page === 'view'
    ? mount(ViewPage, { target, props: { settings: route.settings } })
    : route.page === 'preset'
      ? mount(PresetView, { target, props: { slug: route.slug } })
      : route.page === 'chooser'
        ? mount(ViewChooser, { target, props: { initial: route.settings } })
        : mount(App, { target });
}

// Until the first administrator exists, nothing but their setup opens.
const api = new Api();
void needsSetup(() => api.me()).then((setup) => (setup ? mount(SetupPage, { target }) : open()));
