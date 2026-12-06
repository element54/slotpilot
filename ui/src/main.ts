import { mount } from 'svelte'
import './app.css'
import App from './App.svelte'
import { parseRoute } from './lib/views/route'
import PresetView from './views/PresetView.svelte'
import ViewChooser from './views/ViewChooser.svelte'
import ViewPage from './views/ViewPage.svelte'

const target = document.getElementById('app')!
const route = parseRoute(window.location.search)

// A link with `?view=…` opens a read-only race view, `?preset=…` one saved
// in the service, `?view` alone the page that builds such links; without
// them, race control.
const app =
  route.page === 'view'
    ? mount(ViewPage, { target, props: { settings: route.settings } })
    : route.page === 'preset'
      ? mount(PresetView, { target, props: { slug: route.slug } })
      : route.page === 'chooser'
        ? mount(ViewChooser, { target, props: { initial: route.settings } })
        : mount(App, { target })

export default app
