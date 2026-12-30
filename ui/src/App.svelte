<script lang="ts">
  import { confirmDialog, confirmLeaving } from './lib/confirm';
  import { warnBeforeUnload } from './lib/leaveGuard';
  import AfterStart from './AfterStart.svelte';
  import RaceCommands from './RaceCommands.svelte';
  import RacePage from './RacePage.svelte';
  import StatusDot from './StatusDot.svelte';
  import StopBehindDialog from './StopBehindDialog.svelte';
  import { blockedBy, giveCommand, offeredCommands, sensorBounceNotices } from './lib/raceControl';
  import { StartHold } from './lib/startHold.svelte';
  import { RunNameField } from './lib/runName.svelte';
  import { untrack } from 'svelte';
  import AboutPage from './AboutPage.svelte';
  import AccountPage from './AccountPage.svelte';
  import AnalysisPage from './AnalysisPage.svelte';
  import AuthForm from './AuthForm.svelte';
  import HandbookLink from './HandbookLink.svelte';
  import { raceDaysHelp, type HelpTab } from './lib/help';
  import WeatherBanner from './WeatherBanner.svelte';
  import Logo from './Logo.svelte';
  import RecordsPage from './RecordsPage.svelte';
  import StatisticsPage from './StatisticsPage.svelte';
  import RaceDaysPage from './RaceDaysPage.svelte';
  import ProfilesPage from './ProfilesPage.svelte';
  import ResultsPage from './ResultsPage.svelte';
  import ReplayBar from './ReplayBar.svelte';
  import { replayMayStart, replayTitle } from './lib/replay';
  import CommandLogPage from './CommandLogPage.svelte';
  import LapLogPage from './LapLogPage.svelte';
  import EventLogPage from './EventLogPage.svelte';
  import { analysisUrl } from './lib/analysis';
  import { resultFromSearch, logUrl } from './lib/eventLog';
  import RosterPage from './RosterPage.svelte';
  import TeamsPage from './TeamsPage.svelte';
  import SideMenu from './SideMenu.svelte';
  import TrackTestPage from './TrackTestPage.svelte';
  import OsrpDevicesPage from './OsrpDevicesPage.svelte';
  import BackupPage from './BackupPage.svelte';
  import DataImportPage from './DataImportPage.svelte';
  import ServicePage from './ServicePage.svelte';
  import ConnectorTestPage from './ConnectorTestPage.svelte';
  import BrowserSettingsPage from './BrowserSettingsPage.svelte';
  import NetworkSettingsPage from './NetworkSettingsPage.svelte';
  import ResultSettingsPage from './ResultSettingsPage.svelte';
  import SlideshowSettingsPage from './SlideshowSettingsPage.svelte';
  import SignupsPage from './SignupsPage.svelte';
  import LoginSettingsPage from './LoginSettingsPage.svelte';
  import UsersPage from './UsersPage.svelte';
  import TokensPage from './TokensPage.svelte';
  import ExtensionsPage from './ExtensionsPage.svelte';
  import SpeechSettingsPage from './SpeechSettingsPage.svelte';
  import ViewChooser from './views/ViewChooser.svelte';
  import { Api, type Me } from './lib/api';
  import { Latest } from './lib/latest';
  import { announcementText } from './lib/announcements';
  import { turnsOf } from './lib/meeting';
  import { chaosSwitchNotice, stateBadge } from './lib/commands';
  import { leftOutNotice } from './lib/field';
  import Menu from '@lucide/svelte/icons/menu';
  import Play from '@lucide/svelte/icons/play';
  import Trash from '@lucide/svelte/icons/trash';
  import { isCountingDown } from './lib/startLights';
  import { darkLightsNotice, nextStartMode, nextStartOccasion } from './lib/startModes';
  import { controlUnitNotices, controlUnitText } from './lib/controlUnit';
  import type { RaceFile } from './lib/profiles';
  import { Connection, serviceUrl } from './lib/connection.svelte';
  import { appearance } from './lib/appearance/state.svelte';
  import { viewPackages } from './lib/views/packages.svelte';
  import { runningClock } from './lib/views/runningClock.svelte';
  import { menuPresets } from './lib/menuPresets.svelte';
  import { formatRaceClock, formatWhen } from './lib/format';
  import { translate, type Language, type MessageKey, type Params } from './lib/i18n';
  import { browserLanguage, browserScheme } from './lib/look';
  import { laneLabel } from './lib/lanes';
  import {
    initialMenuOpen,
    LITTLE_ROOM_FOR_MENU,
    isWidePage,
    pageAllowed,
    pageUrl,
    placeFromPath,
    sameEditor,
    extensionTabs,
    raceDayTabs,
    type Editor,
    type ExtensionTab,
    type Page,
    type RaceDayTab,
    type Tab,
  } from './lib/menu';
  import { can, roleOf } from './lib/permissions';
  import { DayEnd, openEvening } from './lib/evening';
  import { offProblems } from './lib/raceDay';
  import { backupNoticeKey } from './lib/backup';
  import { PrepareSender, prepareItems } from './lib/prepare';
  import { SimKeys } from './lib/simkeys';
  import {
    connected,
    controllerNotice,
    mainDevice,
    onControlUnit,
    simulated,
  } from './lib/controller';
  import {
    blocksStart,
    clockNotices,
    configNotice,
    powerBypassNotices,
    deviceLabel,
    deviceLevel,
    missingDevices,
    missingDevicesNotices,
    updatingNotice,
  } from './lib/deviceStatus';
  import { deviceTestFrom } from './lib/connectorTest';
  import { shortcutFor, usesKey } from './lib/shortcuts';
  import { sessionTitle } from './lib/session';
  import { isRace, type Announcement, type ClientMessage, type Snapshot } from './lib/protocol';
  import type { ColorScheme } from './lib/theme';
  import { displayName } from './lib/probe';
  import { chooserDraft } from './lib/views/route';

  const connection = new Connection(serviceUrl(window.location), displayName(null, null));
  connection.display = connection.page;
  const api = new Api();

  /** The login of this browser; `null` until the service answered. */
  let me = $state<Me | null>(null);
  const startPlace = placeFromPath(window.location.pathname);
  /** The page shown, chosen in the side menu; links name it by its path. */
  let page = $state<Page>(startPlace.page);
  /** A device of a track profile handed to the connector test in the
   * address (the track profile editor opens it so), read before the
   * address loses its query. */
  const deviceTest =
    startPlace.page === 'connector_test' ? deviceTestFrom(window.location.search) : null;
  /** The view settings a link to the view chooser chose already, read
   * before the address loses its query. */
  const chooserStart = chooserDraft(
    startPlace.page === 'view_chooser' ? window.location.search : '',
  );
  /** The form a list page shows instead of its table (`null`: the table);
   * it has a path of its own too. */
  let editor = $state<Editor | null>(startPlace.editor);
  /** The tab of a page with tabs in its path, as the path names it
   * (`undefined`: the page's own path, which shows its first tab). */
  let tab = $state<Tab | undefined>(startPlace.tab);
  /** The tab a page with tabs not in its path reports open, for the "?"
   * link; that of the others comes from the path. */
  let reportedTab = $state<HelpTab | null>(null);
  // A tab is always one of its page: both come from the path together.
  const raceDayTab = $derived((tab as RaceDayTab | undefined) ?? raceDayTabs[0]);
  const extensionTab = $derived((tab as ExtensionTab | undefined) ?? extensionTabs[0]);
  const helpTab = $derived<HelpTab | null>(
    page === 'extensions'
      ? { place: 'extensions', tab: extensionTab }
      : page === 'race_days'
        ? raceDaysHelp(raceDayTab, editor)
        : reportedTab,
  );
  /** The saved result the log page shows (`null`: the run under way), or
   * the analysis (`null`: none, so the results open instead). */
  let shownResult = $state<number | null>(resultFromSearch(window.location.search));
  const role = $derived(roleOf(me));
  /** Logged in, not only race control open to everyone. */
  const loggedIn = $derived(me?.state === 'logged_in');

  $effect(() => {
    // After a logout or a change of role, leave pages no longer allowed.
    if (me !== null && !pageAllowed(page, role, loggedIn)) {
      page = 'race';
      editor = null;
    }
  });

  $effect(() => {
    // The analysis needs a saved result; without one, the results open.
    if (page === 'analysis' && shownResult === null) page = 'results';
  });

  /** The state of the history's entry shown, to put it back when the
   * browser's back or forward button is taken back. */
  let entryState: unknown = history.state;

  /** The address of what is shown, so a reload or a link opens it again. */
  function address(): string {
    return page === 'log'
      ? logUrl(shownResult)
      : page === 'analysis' && shownResult !== null
        ? analysisUrl(shownResult)
        : pageUrl(page, editor, tab);
  }

  $effect(() => {
    // Whatever moved the app on its own (a logout, a page not allowed)
    // takes the place of the address.
    const shown = address();
    if (shown !== window.location.pathname + window.location.search) {
      history.replaceState(null, '', shown);
      entryState = null;
    }
  });

  /** Shows `next` and its form as a new entry of the browser's history, so
   * its back button returns. `fromList`: the form opens from the table of
   * its page, which closing it then goes back to. Asks first if a form
   * shown has changes not saved (lib/leaveGuard.ts). */
  async function go(next: Page, nextEditor: Editor | null, fromList = false, nextTab?: Tab) {
    if (!(await confirmLeaving(t))) return;
    page = next;
    editor = nextEditor;
    tab = nextTab;
    entryState = fromList ? { fromList: true } : null;
    history.pushState(entryState, '', address());
    // What opens anew is seen from its top, however long the page before.
    window.scrollTo(0, 0);
  }

  /** The browser went back or forward: show what its address names, unless
   * a form shown has changes not saved and the answer is to stay; then its
   * address comes back. */
  async function arrived() {
    if (!(await confirmLeaving(t))) {
      history.pushState(entryState, '', address());
      return;
    }
    entryState = history.state;
    const place = placeFromPath(window.location.pathname);
    page = place.page;
    editor = place.editor;
    tab = place.tab;
    shownResult = resultFromSearch(window.location.search);
  }

  function openEditor(next: Editor, nextTab = tab) {
    if (nextTab !== tab || !sameEditor(editor, next)) void go(page, next, true, nextTab);
  }

  /** Back to the table: the way it came if the form opened from it, so the
   * history keeps no form that was closed. */
  function closeEditor() {
    if (editor === null) return;
    const state: unknown = history.state;
    if (typeof state === 'object' && state !== null && 'fromList' in state) history.back();
    else editor = null;
  }

  async function refreshLogin() {
    try {
      me = await api.me();
    } catch {
      // The service is unreachable: keep the last state; the live
      // connection shows that it is lost.
    }
  }
  void refreshLogin();

  /** Narrow screens show the open menu over the page. */
  const narrow = window.matchMedia('(max-width: 800px)');
  let menuOpen = $state(
    initialMenuOpen(localStorage.getItem('menu'), !window.matchMedia(LITTLE_ROOM_FOR_MENU).matches),
  );

  function toggleMenu() {
    menuOpen = !menuOpen;
    localStorage.setItem('menu', menuOpen ? 'open' : 'closed');
  }

  function open(next: Page) {
    // The menu opens the log of the run under way.
    const same = next === page && editor === null && (page !== 'log' || shownResult === null);
    shownResult = null;
    if (!same) void go(next, null);
    // On a narrow screen the menu covers the page: get it out of the way.
    if (narrow.matches) menuOpen = false;
  }

  /** The login changed: the live connection carries the login it was
   * opened with, so open a new one. */
  function loginChanged(next: Me) {
    me = next;
    page = 'race';
    editor = null;
    connection.reconnect();
  }

  async function logout() {
    if (!(await confirmLeaving(t))) return;
    try {
      await api.logout();
    } finally {
      loginChanged({ state: 'logged_out', open_race_control: false });
      void refreshLogin();
    }
  }

  /** The login may have changed elsewhere (expired, own role or user
   * changed): ask the service and open a new live connection. */
  async function recheckLogin() {
    await refreshLogin();
    connection.reconnect();
  }

  $effect(() => {
    // No user exists (any more, after restoring a backup without one, or
    // the service did not answer at first): only the setup may open, and
    // loading the page again shows it.
    if (me?.state === 'setup') window.location.reload();
  });

  $effect(() => {
    // A refused change may mean the login has expired.
    if (connection.error === 'unauthorized') void refreshLogin();
  });

  let language = $state<Language>(browserLanguage());
  let theme = $state<ColorScheme>(browserScheme());

  $effect(() => {
    document.documentElement.lang = language;
    localStorage.setItem('language', language);
  });
  $effect(() => {
    document.documentElement.dataset.theme = theme;
    localStorage.setItem('theme', theme);
  });

  const t = (key: MessageKey, params?: Params) => translate(language, key, params);

  const snapshot = $derived(connection.snapshot);
  /** The race clock, running on between the snapshots. */
  const clockNow = runningClock(() => snapshot);
  /** What changes rarely: speech settings, the controller, a run to
   * recover, the mini race, penalty rules and the profile lists. */
  const status = $derived(connection.status);
  // A theme chosen, changed or deleted: the status's revision of the look
  // changes, and the page takes the new look at once.
  $effect(() => appearance.follow(status?.appearance.revision));
  // A layout made, changed, switched or deleted: the views of packages
  // are loaded again.
  $effect(() => viewPackages.follow(status?.views_revision));
  $effect(() => menuPresets.follow(status?.presets_revision));
  /** The devices of the chosen track profile and how each is connected. */
  const devices = $derived(status?.devices ?? []);
  /** The main device, whose clock times the race: starting and simulated
   * passes depend on it. */
  const controller = $derived(mainDevice(devices));
  /** The device whose details race control opened from its dot. */
  let openedDevice = $state<string | null>(null);

  // Race control tells the service which announcements to prepare ahead:
  // those without times for the drivers on the track.
  const prepareSender = new PrepareSender((items) => api.prepareSpeech(items));
  /** What the list depends on; it changes rarely, snapshots often. */
  const prepareKey = $derived(
    snapshot === null
      ? null
      : JSON.stringify([
          snapshot.kind,
          snapshot.fuel_reminders,
          snapshot.track.shared_chaos,
          status?.speech,
          snapshot.track.lanes.map((lane) => [
            lane.name,
            lane.driver?.name,
            lane.driver?.spoken_name,
          ]),
        ]),
  );
  $effect(() => {
    if (prepareKey === null || !can(role, 'prepare_speech')) return;
    untrack(() => {
      const speech = status?.speech ?? null;
      if (snapshot === null || speech === null) return;
      prepareSender.update(
        prepareItems(snapshot.track.lanes, snapshot.kind, speech, snapshot.fuel_reminders, {
          tireReminders: snapshot.tires?.reminders ?? null,
          rain: snapshot.weather !== undefined,
          knockout: snapshot.knockout !== undefined,
          sharedChaos: snapshot.track.shared_chaos,
        }),
      );
    });
  });
  const laneCount = $derived(snapshot?.track.lanes.length ?? 0);
  /** Whether a run is under way, so a clock still being matched no longer
   * holds anything back and is only warned of. */
  const running = $derived(snapshot?.state === 'running');
  /** The devices not connected or still matching their clocks: those a run
   * cannot start or resume without, and those it goes on without. */
  const deviceNotices = $derived(missingDevicesNotices(devices, t, running));
  /** Whether devices a run cannot start without are not connected (rather
   * than only matching their clocks), for the state badge. */
  const devicesAbsent = $derived(missingDevices(devices).blocking.length > 0);
  /** Whether a device is gone because its firmware is being updated. */
  const deviceUpdating = $derived(updatingNotice(devices, t) !== null);
  /** The devices whose times are not closely on the main device's clock. */
  const deviceClockNotices = $derived(clockNotices(devices, running, t));
  /** What race control is told while chaos switches are on. */
  const switchNotice = $derived(chaosSwitchNotice(snapshot?.chaos_switches ?? [], lane, t));
  const withoutLaneNotice = $derived(snapshot && leftOutNotice(snapshot, t));
  /** The next start race control is told of before it: a race or heat, a
   * qualifying run or a mini race. */
  const nextOccasion = $derived(
    snapshot && can(role, 'control_race') ? nextStartOccasion(snapshot) : null,
  );
  /** The race profile whose start mode the next start has, read again on
   * every page change, as it may just have been edited. */
  const nextRaceId = $derived(
    nextOccasion === 'race' || nextOccasion === 'qualifying'
      ? (snapshot?.race_profile.id ?? null)
      : null,
  );
  let nextRace = $state<{ id: string; file: RaceFile } | null>(null);
  const nextRaceRequests = new Latest();
  $effect(() => {
    const id = nextRaceId;
    void page;
    if (id === null) {
      nextRaceRequests.drop();
      return;
    }
    const current = nextRaceRequests.begin();
    api.race(id).then(
      (profile) => {
        if (current()) nextRace = { id, file: profile.profile };
      },
      () => {
        // Without it race control is just not told which lights stay dark.
        if (current()) nextRace = null;
      },
    );
  });
  /** Which start lights at the track stay dark at the next start. */
  const darkNotice = $derived(
    nextOccasion === null || !status
      ? null
      : darkLightsNotice(
          nextStartMode(
            nextOccasion,
            nextRace !== null && nextRace.id === nextRaceId ? nextRace.file : null,
            status.mini,
            onControlUnit(devices),
          ),
          devices,
          t,
        ),
  );
  /** Lanes whose start/finish sensor bounces, for race control only. */
  const bounceNotices = $derived(sensorBounceNotices(snapshot?.sensor_bounce ?? [], t));
  /** Simulated passes and chaos buttons, only while the simulator is the
   * controller. */
  const canSimulate = $derived(can(role, 'simulate') && simulated(controller));
  /** The start lights count down: setup is closed, a pause calls it off. */
  const countingDown = $derived(isCountingDown(snapshot?.start_lights ?? null));

  /** What the standings call a lane: its driver, else the lane's name. */
  function lane(index: number): string {
    return laneLabel(snapshot?.track.lanes ?? [], index, t);
  }

  /** Race events shown as short notices, newest last. */
  const ANNOUNCEMENT_SHOWN_MS = 5_000;
  const ANNOUNCEMENTS_SHOWN = 4;
  let notices = $state<{ id: number; text: string }[]>([]);
  let nextNotice = 0;
  const groups = () => snapshot !== null && turnsOf(snapshot) === 'groups';

  function announce(events: Announcement[]) {
    for (const event of events) {
      const text = announcementText(event, lane, t, language, undefined, snapshot?.kind, groups());
      if (text === null) continue;
      const id = nextNotice++;
      notices = [...notices, { id, text }].slice(-ANNOUNCEMENTS_SHOWN);
      setTimeout(
        () => (notices = notices.filter((notice) => notice.id !== id)),
        ANNOUNCEMENT_SHOWN_MS,
      );
    }
  }
  connection.onannouncements = announce;

  /** Whether the bar with the command buttons shows, on the race page for
   * race control; it takes the state and the race clock from the header. */
  const controls = $derived(page === 'race' && snapshot !== null && can(role, 'control_race'));
  /** How high that bar is: what is scrolled to stays clear of it. */
  let controlsHeight = $state(0);
  /** Whether the short notices have a line of their own in that bar: from
   * the start on, where race control has buttons and fields all over the
   * page that a notice floating over it would cover. */
  const noticesInBar = $derived(controls && snapshot?.state !== 'setup');
  /** Whether race control's bar of the replay on every display shows: on
   * the race page and the results while one plays. */
  const replayBar = $derived(
    connection.replay?.scope === 'all' &&
      can(role, 'replay_all') &&
      (page === 'race' || page === 'results'),
  );

  const simKeys = new SimKeys();

  /** The name of the next run, as the field in setup has it: shared with
   * every browser by the service, which names the run a start begins with
   * it, keeps it for a restart and empties it once the next run is set up. */
  const runName = new RunNameField((message) => connection.send(message));
  $effect(() => {
    if (!snapshot) return;
    const shared = snapshot.next_run_name ?? null;
    untrack(() => runName.follow(shared));
  });
  /** A name sent while the page had no connection was dropped: sent again
   * once it has one. */
  $effect(() => {
    if (connection.connected && can(role, 'name_runs')) untrack(() => runName.connected());
  });
  /** What shows after a start, beside the start button. */
  let afterStart = $state<AfterStart>();
  /** Sends a command, after the name of the next run still being typed, so
   * a start right after typing takes it. */
  const send = (message: ClientMessage) => {
    hold.gave(message.type);
    runName.commit();
    connection.send(message);
    if (message.type === 'start') afterStart?.startGiven();
  };
  /** The name of the run under way, for race control's bar; read again
   * whenever the state of the run changes or a run was renamed here
   * (`renamed`). */
  let liveName = $state<string | null>(null);
  let renamed = $state(0);
  const liveState = $derived(
    controls && snapshot && snapshot.state !== 'setup' ? snapshot.state : null,
  );
  $effect(() => {
    void renamed;
    if (liveState === null) {
      liveName = null;
      return;
    }
    let current = true;
    api.run().then(
      (live) => {
        if (current) liveName = live.name;
      },
      () => {
        if (current) liveName = null;
      },
    );
    return () => {
      current = false;
    };
  });

  /** The Enter that confirms the metre laps or ends a heat starts no other,
   * nor a second click on leaving a result what is set up next. */
  const hold = new StartHold();
  $effect(() => {
    const state = snapshot?.state ?? null;
    untrack(() => hold.follow(state));
  });
  $effect(() => () => hold.stop());
  // Who closed the race day here sees it on its page.
  const dayEnd = new DayEnd();
  $effect(() => {
    const closed = dayEnd.follow(snapshot);
    if (closed === null) return;
    const day = { kind: 'view', id: String(closed) } as const;
    untrack(() => void go('race_days', day, false, 'dates'));
  });

  /** The list of keyboard shortcuts, opened with `?`. */
  let helpOpen = $state(false);

  function onkeydown(event: KeyboardEvent) {
    if (!snapshot || page !== 'race' || event.ctrlKey || event.metaKey) return;
    if (helpOpen || usesKey(event.target as HTMLElement | null, event.key)) return;
    const points = snapshot.track.lanes.map((lane) => lane.refuel);
    const simulated = simKeys.keyDown(event, points, canSimulate);
    if (simulated) {
      if (simulated.prevent) event.preventDefault();
      if (simulated.message) connection.send(simulated.message);
      return;
    }
    if (!can(role, 'control_race')) return;
    const offered = offeredCommands(snapshot).filter(
      (command) => blockedBy(command, snapshot, devices, t) === null,
    );
    const shortcut = shortcutFor(event.key, offered);
    if (shortcut === null) return;
    event.preventDefault();
    if (shortcut === 'help') helpOpen = true;
    else if (shortcut !== 'start' || !hold.held) void giveCommand(shortcut, snapshot, send, t);
  }
</script>

<svelte:window
  {onkeydown}
  onpopstate={arrived}
  onbeforeunload={warnBeforeUnload}
  onkeyup={(event) => {
    const message = simKeys.keyUp(event, laneCount);
    if (message) connection.send(message);
  }}
  onblur={() => simKeys.releaseAll().forEach((message) => connection.send(message))}
/>
{#if controls && snapshot}
  <StopBehindDialog {snapshot} onstop={() => send({ type: 'pause' })} />
{/if}

{#snippet state(current: Snapshot)}
  {@const badge = stateBadge(current.state, devicesAbsent, deviceUpdating, turnsOf(current))}
  <div
    class="state-badge"
    class:running={badge.look === 'running'}
    class:paused={badge.look === 'paused'}
  >
    {t(badge.key)}
  </div>
{/snippet}

{#snippet clock()}
  <div class="clock">{formatRaceClock(clockNow.elapsedMs)}</div>
{/snippet}

{#snippet shortNotices(place: 'in-bar' | 'floating')}
  <ol class="notices {place}" aria-live="polite">
    {#each place === 'in-bar' ? notices.toReversed() : notices as notice (notice.id)}
      <li>{notice.text}</li>
    {/each}
  </ol>
{/snippet}

<div class="shell" class:menu-open={menuOpen}>
  {#if menuOpen}
    <SideMenu
      {t}
      {me}
      {role}
      current={{ page }}
      onpage={open}
      onclose={toggleMenu}
      onlogout={logout}
      {language}
      {theme}
      onlanguage={(next) => (language = next)}
      ontheme={(next) => (theme = next)}
    />
  {/if}

  <main
    class:wide={isWidePage(page)}
    class:race={page === 'race'}
    style:--below-controls="{controlsHeight + 12}px"
  >
    <header>
      {#if !menuOpen}
        <button
          class="icon-only no-print"
          aria-controls="menu"
          aria-expanded="false"
          title={t('nav.menu.open')}
          onclick={toggleMenu}
        >
          <Menu />
          <span class="visually-hidden">{t('nav.menu.open')}</span>
        </button>
      {/if}
      <Logo />
      {#if snapshot}
        <div class="mode">
          {snapshot.track.name} · {sessionTitle(snapshot, t)}
        </div>
        {#if !controls}{@render state(snapshot)}{/if}
        {#if can(role, 'control_race') && snapshot.track.power_relays && connected(controller)}
          <div class="power" class:power-on={snapshot.track_power}>
            <span class="power-dot" aria-hidden="true"></span>
            {t(snapshot.track_power ? 'power.on' : 'power.off')}
          </div>
        {/if}
        {#if can(role, 'control_race') && devices.length > 0}
          <div class="devices" role="group" aria-label={t('devices.title')}>
            {#each devices as device (device.id)}
              {@const label = deviceLabel(device, t)}
              <button
                type="button"
                class="device-dot"
                title={label}
                aria-label={label}
                aria-pressed={openedDevice === device.id}
                onclick={() => (openedDevice = openedDevice === device.id ? null : device.id)}
              >
                <StatusDot level={deviceLevel(device)} {label} />
              </button>
            {/each}
          </div>
        {/if}
        {#if !controls}{@render clock()}{/if}
      {/if}
      <HandbookLink {t} place={page} tab={helpTab} />
    </header>

    {#if controls && snapshot}
      <nav class="controls" aria-label={t('role.race_control')} bind:offsetHeight={controlsHeight}>
        <div class="now">
          {@render state(snapshot)}
          {@render clock()}
          {#if liveName}
            <span class="run-name" title={t('setup.run_name')}>{liveName}</span>
          {/if}
          <WeatherBanner weather={snapshot.weather} {t} />
        </div>
        <RaceCommands
          {snapshot}
          {devices}
          {send}
          locked={hold.held}
          onleave={() => snapshot && dayEnd.leave(snapshot)}
          {t}
        >
          {#snippet besideFirst()}
            <AfterStart bind:this={afterStart} {connection} {t} />
          {/snippet}
          <button
            class="shortcuts-button"
            title={t('shortcuts.title')}
            aria-label={t('shortcuts.title')}
            onclick={() => (helpOpen = true)}
          >
            ?
          </button>
        </RaceCommands>
        {#if noticesInBar}{@render shortNotices('in-bar')}{/if}
      </nav>
    {/if}

    {#if replayBar && connection.replay}
      <section class="panel replay-panel" aria-label={t('replay.controls')}>
        <p class="replay-title">
          {t('replay.running', { name: replayTitle(connection.replay, t) })}
        </p>
        <ReplayBar
          replay={connection.replay}
          {send}
          {t}
          onstop={() => send({ type: 'replay_stop' })}
        />
      </section>
    {/if}

    {#if !connection.connected}
      <p class="notice lost">{t('connection.lost')}</p>
    {/if}
    {#if connection.error}
      <p class="notice" role="alert">{t(`error.${connection.error}`)}</p>
    {/if}
    {#if snapshot && can(role, 'control_race')}
      {#if switchNotice}
        <p class="notice failed" role="alert">{switchNotice}</p>
      {/if}
      {#if withoutLaneNotice}
        <p class="notice failed" role="status">{withoutLaneNotice}</p>
      {/if}
      <!-- The race day's own panel and page say them themselves. -->
      {#if page !== 'race_days' && !(page === 'race' && openEvening(snapshot))}
        {#each offProblems(snapshot.evening, t) as problem (problem)}
          <p class="notice failed" role="alert">{problem}</p>
        {/each}
      {/if}
      {#each bounceNotices as bounceNotice (bounceNotice)}
        <p class="notice" role="status">{bounceNotice}</p>
      {/each}
      {#if deviceNotices.blocking}
        <p class="notice failed" role="alert">{deviceNotices.blocking}</p>
      {/if}
      {#each powerBypassNotices(devices, t) as bypassNotice (bypassNotice)}
        <p class="notice failed" role="alert">{bypassNotice}</p>
      {/each}
      {#if deviceNotices.missing}
        <p class="notice" role="status">{deviceNotices.missing}</p>
      {/if}
      {#if darkNotice}
        <p class="notice" role="status">{darkNotice}</p>
      {/if}
      {#each controlUnitNotices(status?.control_unit, t) as fuelNotice (fuelNotice.text)}
        <p class="notice" class:failed={fuelNotice.warning} role="status">{fuelNotice.text}</p>
      {/each}
      {#if snapshot.pursuit_without_qualifying}
        <p class="notice" role="status">{t('race.pursuit_without_qualifying')}</p>
      {/if}
      {#each deviceClockNotices as clockNotice (clockNotice)}
        <p class="notice" role="status">{clockNotice}</p>
      {/each}
      {#each devices as device (device.id)}
        {@const found = configNotice(device, t)}
        {#if found}<p class="notice" role="status">{found}</p>{/if}
      {/each}
      {#each devices as device (device.id)}
        {@const notice = controllerNotice(device, t, running)}
        {#if notice}
          <!-- A device the run goes on without is only warned of. -->
          {@const alert = notice.alert && blocksStart(device)}
          <p class="notice" class:failed={alert} role={alert ? 'alert' : 'status'}>
            {#if devices.length > 1}<strong>{device.name}:</strong>{/if}
            {notice.text}
            {#if notice.detail}<small class="detail">{notice.detail}</small>{/if}
          </p>
        {:else if openedDevice === device.id}
          <p class="notice device-details" role="status">
            {deviceLabel(device, t)}{#if device.control_unit}
              · {controlUnitText(device.control_unit, t)}{/if}
          </p>
        {/if}
      {/each}
      {#if status?.signups.pending && can(role, 'manage_signups') && page !== 'signups'}
        <p class="notice" role="status">
          {t('signup.notice', { count: status.signups.pending })}
          <a href={pageUrl('signups')}>{t('signup.notice_open')}</a>
        </p>
      {/if}
      {#if status?.lap_log_failing}
        <p class="notice" role="status">{t('lap_log.notice.failing')}</p>
      {/if}
      {#if status?.backup}
        <p class="notice" role="status">
          {t(backupNoticeKey(status.backup))}
          {#if can(role, 'manage_backups')}
            <a href={pageUrl('backup')}>{t('backup.notice.open')}</a>
          {/if}
        </p>
      {/if}
    {/if}
    {#if status?.recovery && can(role, 'control_race')}
      {@const recovery = status.recovery}
      <section class="recovery" role="alert">
        <strong>{t('recovery.title')}</strong>
        <p>
          {t(recovery.kind === 'mini' ? 'recovery.text_mini' : 'recovery.text', {
            kind: t(`kind.${recovery.kind}`),
            track: recovery.track,
            race: recovery.race_profile,
            when: formatWhen(recovery.started_at, language),
            clock: formatRaceClock(recovery.elapsed_ms),
          })}
        </p>
        <div class="recovery-actions">
          <button onclick={() => connection.send({ type: 'recover_run' })}>
            <Play />{t('recovery.continue')}
          </button>
          <button
            onclick={async () => {
              const yes = await confirmDialog(t, t('recovery.confirm_discard'), {
                confirm: t('recovery.discard'),
                danger: true,
              });
              if (yes) connection.send({ type: 'discard_recovery' });
            }}
          >
            <Trash />{t('recovery.discard')}
          </button>
        </div>
      </section>
    {/if}

    {#if page === 'login' && me?.state === 'logged_out'}
      <AuthForm mode="login" {api} {t} ondone={loginChanged} />
    {:else if page === 'account' && me?.state === 'logged_in'}
      <AccountPage {api} user={me.user} {t} onloginchange={recheckLogin} />
    {:else if page === 'users' && me?.state === 'logged_in'}
      <UsersPage
        {api}
        user={me.user}
        {t}
        {editor}
        onopen={openEditor}
        onclose={closeEditor}
        onloginchange={recheckLogin}
      />
    {:else if page === 'api_tokens' && me?.state === 'logged_in'}
      <TokensPage
        {api}
        {t}
        {language}
        {editor}
        onopen={openEditor}
        onclose={closeEditor}
        onloginchange={recheckLogin}
      />
    {:else if page === 'extensions' && me?.state === 'logged_in'}
      <ExtensionsPage
        {api}
        {t}
        {language}
        tab={extensionTab}
        ontab={(next) => {
          if (next !== extensionTab) void go(page, null, false, next);
        }}
        {editor}
        onopen={openEditor}
        onclose={closeEditor}
        track={snapshot === null ? null : { id: snapshot.track.id, logo: snapshot.track.logo }}
        onloginchange={recheckLogin}
      />
    {:else if page === 'signups' && role !== null}
      <SignupsPage {api} {t} {language} {role} onloginchange={recheckLogin} />
    {:else if page === 'slideshow' && role !== null}
      <SlideshowSettingsPage {api} {t} onloginchange={recheckLogin} />
    {:else if page === 'lap_log' && role !== null}
      <LapLogPage {api} {t} {language} {role} onloginchange={recheckLogin} />
    {:else if page === 'command_log' && role !== null}
      <CommandLogPage {api} {t} {language} {role} onloginchange={recheckLogin} />
    {:else if page === 'login_settings' && me?.state === 'logged_in'}
      <LoginSettingsPage {api} {t} onloginchange={recheckLogin} />
    {:else if (page === 'drivers' || page === 'cars') && role !== null}
      {#key page}
        <RosterPage
          kind={page}
          {api}
          {t}
          {language}
          {editor}
          onopen={openEditor}
          onclose={closeEditor}
          onloginchange={recheckLogin}
        />
      {/key}
    {:else if page === 'teams' && role !== null}
      <TeamsPage
        {api}
        {t}
        {editor}
        onopen={openEditor}
        onclose={closeEditor}
        onloginchange={recheckLogin}
      />
    {:else if page === 'browser_settings' && me?.state === 'logged_in'}
      <BrowserSettingsPage {api} {t} onloginchange={recheckLogin} />
    {:else if page === 'network_settings' && me?.state === 'logged_in'}
      <NetworkSettingsPage {api} {t} onloginchange={recheckLogin} />
    {:else if page === 'result_settings' && me?.state === 'logged_in'}
      <ResultSettingsPage {api} {t} onloginchange={recheckLogin} />
    {:else if page === 'speech_settings' && me?.state === 'logged_in'}
      <SpeechSettingsPage
        {api}
        {t}
        {language}
        onloginchange={recheckLogin}
        ontabshown={(shown) => (reportedTab = { place: 'speech_settings', tab: shown })}
      />
    {:else if page === 'osrp_devices' && me?.state === 'logged_in'}
      <OsrpDevicesPage
        {api}
        {t}
        {editor}
        onopen={openEditor}
        onclose={closeEditor}
        onloginchange={recheckLogin}
      />
    {:else if page === 'track_test' && me?.state === 'logged_in'}
      <TrackTestPage {api} {t} onloginchange={recheckLogin} />
    {:else if page === 'connector_test' && me?.state === 'logged_in'}
      <ConnectorTestPage {api} {t} onloginchange={recheckLogin} test={deviceTest} />
    {:else if page === 'backup' && me?.state === 'logged_in'}
      <BackupPage
        {api}
        {t}
        {language}
        inSetup={snapshot?.state === 'setup' && !countingDown && !status?.recovery}
        onloginchange={recheckLogin}
        ontabshown={(shown) => (reportedTab = { place: 'backup', tab: shown })}
      />
    {:else if page === 'data_import' && me?.state === 'logged_in'}
      <DataImportPage
        {api}
        {t}
        {language}
        {editor}
        onopen={openEditor}
        onclose={closeEditor}
        inSetup={snapshot ? snapshot.state === 'setup' && !countingDown && !status?.recovery : null}
        onloginchange={recheckLogin}
      />
    {:else if page === 'service' && me?.state === 'logged_in'}
      <ServicePage {api} {t} {language} onloginchange={recheckLogin} />
    {:else if page === 'about'}
      <AboutPage {api} {t} />
    {:else if page === 'view_chooser'}
      <ViewChooser
        {api}
        {t}
        {language}
        {me}
        trackLanes={snapshot?.track.lanes ?? []}
        speech={status?.speech ?? null}
        initial={chooserStart}
        onpage={open}
      />
    {:else if page === 'records'}
      <RecordsPage {api} {t} {language} chosenTrack={snapshot?.track.id ?? null} />
    {:else if page === 'statistics'}
      <StatisticsPage
        {api}
        {t}
        {language}
        {role}
        {editor}
        onopen={openEditor}
        onclose={closeEditor}
        ontabshown={(shown) =>
          (reportedTab = shown === null ? null : { place: 'statistics', tab: shown })}
      />
    {:else if page === 'race_days'}
      <RaceDaysPage
        {api}
        {t}
        {language}
        {role}
        tab={raceDayTab}
        ontab={(next) => {
          if (next !== raceDayTab) void go(page, null, false, next);
        }}
        {editor}
        snapshot={snapshot ?? null}
        {status}
        inSetup={snapshot ? snapshot.state === 'setup' && !countingDown && !status?.recovery : null}
        onrace={() => void go('race', null)}
        onopen={openEditor}
        onclose={closeEditor}
        onloginchange={recheckLogin}
      />
    {:else if page === 'results'}
      <ResultsPage
        {api}
        {t}
        {language}
        {role}
        {editor}
        onopen={openEditor}
        onclose={closeEditor}
        onloginchange={recheckLogin}
        replayAllowed={replayMayStart(snapshot ?? null)}
        {send}
        onrunnamed={() => renamed++}
      />
    {:else if page === 'analysis' && shownResult !== null}
      {#key shownResult}
        <AnalysisPage {api} snapshot={snapshot ?? null} resultId={shownResult} {language} {t} />
      {/key}
    {:else if page === 'log'}
      {#key shownResult}
        <EventLogPage {api} {t} {language} snapshot={snapshot ?? null} resultId={shownResult} />
      {/key}
    {:else if (page === 'race_profiles' || page === 'track_profiles') && role !== null}
      {#key page}
        <ProfilesPage
          {api}
          {t}
          {language}
          kind={page === 'track_profiles' ? 'tracks' : 'races'}
          {editor}
          onopen={openEditor}
          onclose={closeEditor}
          onloginchange={recheckLogin}
          chosenTrack={snapshot?.track.id ?? null}
          devices={status?.devices}
          ontabshown={(shown) =>
            (reportedTab = shown === null ? null : { place: 'track_profiles', tab: shown })}
        />
      {/key}
    {:else}
      <RacePage
        {api}
        {connection}
        {t}
        {language}
        {role}
        {page}
        {snapshot}
        {status}
        {countingDown}
        {canSimulate}
        {laneCount}
        {lane}
        {runName}
        bind:helpOpen
        onloginchange={recheckLogin}
      />
    {/if}

    {#if !noticesInBar}{@render shortNotices('floating')}{/if}
  </main>
</div>

<style>
  .shell {
    display: flex;
    align-items: start;
    min-height: 100vh;
  }

  main {
    flex: 1;
    min-width: 0;
    max-width: 1100px;
    margin: 0 auto;
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 24px;
  }

  /* List pages: their tables use the whole width. */
  main.wide {
    max-width: none;
  }

  /* Race control's page: setup's two columns and the standings use a wide
     screen, but stay together on a very wide one. */
  main.race {
    max-width: 1640px;
  }

  header {
    display: flex;
    align-items: center;
    gap: 20px;
    flex-wrap: wrap;
  }

  /* The "?" to the handbook stands at the end of the header. */
  header > :global(.handbook-link) {
    margin-inline-start: auto;
  }

  .mode {
    color: var(--muted);
    font-size: var(--text-xl);
  }

  .power {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
    font-weight: 600;
  }

  .power-dot {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--faint);
  }

  .power-on {
    color: var(--running-fg);
  }

  .power-on .power-dot {
    background: var(--running-dot);
  }

  .notices {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    gap: 8px;
  }

  .notices li {
    background: var(--surface);
    border: 1px solid var(--border);
    border-left: 4px solid var(--accent);
    font-weight: 600;
  }

  .notices.floating {
    position: fixed;
    right: 24px;
    bottom: 24px;
    flex-direction: column;
    align-items: end;
    pointer-events: none;
  }

  .notices.floating li {
    padding: 10px 16px;
    border-radius: 10px;
    font-size: var(--text-xl);
  }

  /* In race control's bar: one line that keeps its height while it is
     empty, so nothing below moves, the newest first; what does not fit
     beside it is reached by scrolling the line sideways. */
  .notices.in-bar {
    flex: 1 0 100%;
    min-width: 0;
    height: 28px;
    overflow: auto hidden;
    scrollbar-width: none;
  }

  .notices.in-bar li {
    flex: none;
    box-sizing: border-box;
    height: 28px;
    padding: 0 10px;
    border-radius: 8px;
    font-size: var(--text-md);
    line-height: 26px;
    white-space: nowrap;
  }

  .clock {
    font-size: 40px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .replay-panel {
    margin: 12px 0;
  }

  .replay-title {
    margin: 0 0 8px;
    font-weight: 600;
  }

  .notice {
    margin: 0;
    padding: 12px 16px;
    border-radius: 12px;
    background: var(--paused-bg);
    color: var(--paused-fg);
  }

  /* In sight however far the page is scrolled: no command goes out. */
  .notice.lost {
    position: sticky;
    top: 8px;
    z-index: 3;
  }

  .notice.device-details {
    background: var(--surface);
    color: inherit;
  }

  .devices {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }

  /* A dot per device, as small as the dot itself plus room to hit it. */
  .device-dot {
    display: inline-flex;
    padding: 6px;
    border: none;
    border-radius: 999px;
    background: none;
    min-height: 0;
  }

  .device-dot[aria-pressed='true'] {
    background: var(--surface);
  }

  .notice.failed {
    border-left: 6px solid var(--button-danger);
    font-weight: 600;
  }

  .notice .detail {
    display: block;
    margin-top: 4px;
    font-weight: 400;
    font-family: monospace;
  }

  /* Always in reach at the top of the window, however long the page. */
  .controls {
    position: sticky;
    top: 0;
    z-index: 2;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px 24px;
    padding: 12px 0;
    background: var(--bg);
    border-bottom: 1px solid var(--border);
  }

  .now {
    display: flex;
    align-items: center;
    gap: 16px;
    min-width: 0;
  }

  /* The name of the run under way; a long one is cut short, on a phone and
     in a low window it wraps instead (below). */
  .run-name {
    font-weight: 600;
    max-width: 20em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .controls > :global(.commands) {
    flex: 1 1 auto;
  }

  @media (max-width: 640px) {
    .controls {
      gap: 8px;
      padding: 8px 0;
    }

    .controls .clock {
      font-size: 28px;
    }

    .controls .shortcuts-button {
      display: none;
    }

    /* Narrow enough for two beside each other. */
    .controls :global(.command) {
      padding-inline: 8px;
      font-size: var(--text-base);
    }
  }

  /* On a phone and in a low window the name stands in small type below the
     state and the clock, whole. */
  @media (max-width: 640px), (max-height: 640px) {
    .now {
      flex-wrap: wrap;
      gap: 2px 16px;
    }

    .run-name {
      flex: 0 1 100%;
      max-width: none;
      overflow-wrap: anywhere;
      white-space: normal;
      font-size: var(--text-sm);
      line-height: 1.2;
    }
  }

  /* A laptop: the buttons of a pause in one row too. */
  @media (max-height: 760px) and (min-width: 641px) {
    .controls :global(.command) {
      padding-inline: 12px;
    }
  }

  /* A low window: the bar in one row where it fits, so that most of the
     window is left for the page. */
  @media (max-height: 640px) {
    .controls {
      gap: 6px 16px;
      padding: 6px 0;
    }

    .controls .clock {
      font-size: 28px;
      line-height: 1.1;
    }

    .controls > :global(.commands) {
      gap: 8px;
    }

    .controls :global(.command) {
      flex: 0 1 auto;
      flex-direction: row;
      gap: 8px;
      min-width: 0;
      min-height: 44px;
      padding: 6px 10px;
      font-size: var(--text-lg);
    }

    .shortcuts-button {
      min-width: 44px;
      min-height: 44px;
      padding: 6px 12px;
      font-size: var(--text-xl);
    }
  }

  @media (max-height: 640px) and (min-width: 641px) {
    .now {
      flex: 1 1 180px;
    }

    .controls > :global(.commands) {
      flex: 0 1 auto;
    }
  }

  /* A phone on its side: the page's head smaller too, and no button for
     the keys of a keyboard, as upright. */
  @media (max-height: 500px) {
    main {
      gap: 12px;
      padding-block: 12px;
    }

    .controls :global(.command) {
      font-size: var(--text-md);
    }

    .shortcuts-button {
      display: none;
    }

    .notices.in-bar,
    .notices.in-bar li {
      height: 22px;
      font-size: var(--text-sm);
      line-height: 20px;
    }
  }

  .shortcuts-button {
    min-height: 64px;
    min-width: 64px;
    margin-left: auto;
    font-size: var(--text-3xl);
    font-weight: 700;
    border-radius: 14px;
  }

  .recovery {
    padding: 0.75rem 1rem;
    border: 2px solid var(--paused-fg);
    border-radius: 6px;
    background: var(--paused-bg);
    color: var(--paused-fg);
  }

  .recovery p {
    margin: 0.4rem 0;
  }

  .recovery-actions {
    display: flex;
    gap: 0.5rem;
  }
</style>
