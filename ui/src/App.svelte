<script lang="ts">
  import { confirmDialog, confirmLeaving } from './lib/confirm';
  import { warnBeforeUnload } from './lib/leaveGuard';
  import RaceCommands from './RaceCommands.svelte';
  import StatusDot from './StatusDot.svelte';
  import {
    blockedBy,
    giveCommand,
    inHeats,
    offeredCommands,
    sensorBounceNotices,
  } from './lib/raceControl';
  import { RunNameField } from './lib/runName.svelte';
  import { untrack } from 'svelte';
  import AboutPage from './AboutPage.svelte';
  import AccountPage from './AccountPage.svelte';
  import AnalysisPage from './AnalysisPage.svelte';
  import AuthForm from './AuthForm.svelte';
  import Modal from './Modal.svelte';
  import FuelBar from './FuelBar.svelte';
  import HandbookLink from './HandbookLink.svelte';
  import type { HelpTab } from './lib/help';
  import TireBar from './TireBar.svelte';
  import WeatherBanner from './WeatherBanner.svelte';
  import Logo from './Logo.svelte';
  import BracketPanel from './BracketPanel.svelte';
  import HeatPlan from './HeatPlan.svelte';
  import MeetingStandings from './MeetingStandings.svelte';
  import PursuitPreview from './PursuitPreview.svelte';
  import LaneStartMark from './views/LaneStartMark.svelte';
  import PenaltyPanel from './PenaltyPanel.svelte';
  import PickBox from './PickBox.svelte';
  import CorrectionPanel from './CorrectionPanel.svelte';
  import MeetingSetup from './MeetingSetup.svelte';
  import MiniSetup from './MiniSetup.svelte';
  import RecordsPage from './RecordsPage.svelte';
  import StatisticsPage from './StatisticsPage.svelte';
  import SeriesPage from './SeriesPage.svelte';
  import EveningsPage from './EveningsPage.svelte';
  import EveningPanel from './EveningPanel.svelte';
  import SeriesSetup from './SeriesSetup.svelte';
  import ProfilesPage from './ProfilesPage.svelte';
  import ResultsPage from './ResultsPage.svelte';
  import ReplayBar from './ReplayBar.svelte';
  import { replayMayStart, replayTitle } from './lib/replay';
  import CommandLogPage from './CommandLogPage.svelte';
  import EventLogPage from './EventLogPage.svelte';
  import { analysisUrl } from './lib/analysis';
  import { resultFromSearch, logUrl } from './lib/eventLog';
  import RosterPage from './RosterPage.svelte';
  import TeamsPage from './TeamsPage.svelte';
  import LaneAssign from './LaneAssign.svelte';
  import SideMenu from './SideMenu.svelte';
  import TrackTestPage from './TrackTestPage.svelte';
  import OsrpDevicesPage from './OsrpDevicesPage.svelte';
  import BackupPage from './BackupPage.svelte';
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
  import { Api, failureText, type Car, type Driver, type Me, type Team } from './lib/api';
  import { Latest } from './lib/latest';
  import { changeBadge, type Assignment } from './lib/teams';
  import { announcementText } from './lib/announcements';
  import { chaosSwitchNotice, stateBadge } from './lib/commands';
  import Menu from '@lucide/svelte/icons/menu';
  import Play from '@lucide/svelte/icons/play';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import Trash from '@lucide/svelte/icons/trash';
  import X from '@lucide/svelte/icons/x';
  import { isCountingDown, lampsShown, laneCountdown } from './lib/startLights';
  import { darkLightsNotice, nextStartMode, nextStartOccasion } from './lib/startModes';
  import type { RaceFile } from './lib/profiles';
  import StartLightsPanel from './StartLightsPanel.svelte';
  import { Connection, serviceUrl } from './lib/connection.svelte';
  import { appearance } from './lib/appearance/state.svelte';
  import { viewPackages } from './lib/views/packages.svelte';
  import { menuPresets } from './lib/menuPresets.svelte';
  import { formatLapTime, formatRaceClock, formatWhen } from './lib/format';
  import { translate, type Language, type MessageKey, type Params } from './lib/i18n';
  import { browserLanguage, browserScheme } from './lib/look';
  import { laneLabel, laneName } from './lib/lanes';
  import { heatPlanPlace } from './lib/meeting';
  import { penaltyBadges } from './lib/penalties';
  import { idEntries } from './lib/pick';
  import { pitBadge } from './lib/pits';
  import { knockoutStatus, raceMark } from './lib/knockout';
  import {
    initialMenuOpen,
    isWidePage,
    pageAllowed,
    pageUrl,
    placeFromPath,
    sameEditor,
    extensionTabs,
    type Editor,
    type Page,
    type Tab,
  } from './lib/menu';
  import { can, roleOf } from './lib/permissions';
  import { backupNoticeKey } from './lib/backup';
  import { PrepareSender, prepareItems } from './lib/prepare';
  import { SimKeys } from './lib/simkeys';
  import { connected, controllerNotice, mainDevice, simulated } from './lib/controller';
  import {
    blocksStart,
    clockNotices,
    configNotice,
    deviceLabel,
    deviceLevel,
    missingDevices,
    missingDevicesNotices,
  } from './lib/deviceStatus';
  import { deviceTestFrom } from './lib/connectorTest';
  import { shortcutFor, usesKey } from './lib/shortcuts';
  import { gapLabel, sessionTitle } from './lib/session';
  import { offMeanText, spreadText } from './lib/views/standings';
  import {
    isRace,
    usesFuel,
    type Announcement,
    type ClientMessage,
    type SessionKind,
    type Snapshot,
  } from './lib/protocol';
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
   * link; the extensions page's comes from the path. */
  let reportedTab = $state<HelpTab | null>(null);
  const helpTab = $derived<HelpTab | null>(
    page === 'extensions' ? { place: 'extensions', tab: tab ?? extensionTabs[0] } : reportedTab,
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

  function openEditor(next: Editor) {
    if (!sameEditor(editor, next)) void go(page, next, true, tab);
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
  let menuOpen = $state(initialMenuOpen(localStorage.getItem('menu'), !narrow.matches));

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
  /** The devices whose times are not closely on the main device's clock. */
  const deviceClockNotices = $derived(clockNotices(devices, running, t));
  /** What race control is told while chaos switches are on. */
  /** Why the series could not be chosen in setup, until chosen again. */
  let seriesNotice = $state<string | null>(null);
  const switchNotice = $derived(chaosSwitchNotice(snapshot?.chaos_switches ?? [], lane, t));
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
  /** Whether the race is, or will be, driven in heats. */
  const heats = $derived(snapshot !== null && inHeats(snapshot));
  /** The start lights count down: setup is closed, a pause calls it off. */
  const countingDown = $derived(isCountingDown(snapshot?.start_lights ?? null));
  /** Whether race control may hand a team car to another driver now. */
  const changingDrivers = $derived(
    can(role, 'control_race') &&
      !countingDown &&
      (snapshot?.state === 'running' || snapshot?.state === 'paused'),
  );
  /** Whether the standings show tanks: in a race or practice whose profile uses fuel. */
  const withFuel = $derived(snapshot != null && usesFuel(snapshot.kind) && snapshot.fuel);
  /** Whether the standings show tires: as tanks, with tire wear. */
  const withTires = $derived(
    snapshot != null && usesFuel(snapshot.kind) && snapshot.tires !== undefined,
  );

  /** What the standings call a lane: its driver, else the lane's name. */
  function lane(index: number): string {
    return laneLabel(snapshot?.track.lanes ?? [], index, t);
  }

  /** Drivers and cars to choose from for the lanes, loaded for race control
   * when the setup shows. */
  let roster = $state<{ drivers: Driver[]; teams: Team[]; cars: Car[] } | null>(null);
  /** Why the drivers, teams and cars could not be loaded. */
  let rosterError = $state<string | null>(null);
  /** An answer to an earlier request, e.g. from before the setup last
   * closed, may be out of date. */
  const rosterRequests = new Latest();
  const assigning = $derived(
    page === 'race' && snapshot?.state === 'setup' && !countingDown && can(role, 'manage_roster'),
  );
  $effect(() => {
    if (!assigning) {
      rosterRequests.drop();
      roster = null;
      rosterError = null;
      return;
    }
    const current = rosterRequests.begin();
    Promise.all([api.drivers(), api.teams(), api.cars()]).then(
      ([drivers, teams, cars]) => {
        if (!current()) return;
        roster = { drivers, teams, cars };
        rosterError = null;
      },
      (problem: unknown) => {
        if (!current()) return;
        roster = { drivers: [], teams: [], cars: [] };
        rosterError = failureText(problem, t, recheckLogin);
      },
    );
  });

  function assign(index: number, assignment: Assignment) {
    connection.send({ type: 'assign_lane', lane: index, ...assignment });
  }

  const kinds: SessionKind[] = ['practice', 'qualifying', 'race', 'mini'];

  /** Race events shown as short notices, newest last. */
  const ANNOUNCEMENT_SHOWN_MS = 5_000;
  const ANNOUNCEMENTS_SHOWN = 4;
  let notices = $state<{ id: number; text: string }[]>([]);
  let nextNotice = 0;

  function announce(events: Announcement[]) {
    for (const event of events) {
      const text = announcementText(event, lane, t, undefined, snapshot?.kind);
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

  /** Who drives in the current qualifying run, or in the next one. */
  function runLabel(current: Snapshot): string | null {
    if (current.kind !== 'qualifying' || current.qualifying.lane === null) return null;
    if (current.qualifying.run.length === 0 || current.state === 'over') return null;
    const names = current.qualifying.run.map(lane).join(', ');
    const driving = current.state === 'running' || current.state === 'paused';
    return t(driving ? 'qualifying.now' : 'qualifying.next', { names });
  }

  /** Whether the bar with the command buttons shows, on the race page for
   * race control; it takes the state and the race clock from the header. */
  const controls = $derived(page === 'race' && snapshot !== null && can(role, 'control_race'));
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
  /** Sends a command, after the name of the next run still being typed, so
   * a start right after typing takes it. */
  const send = (message: ClientMessage) => {
    runName.commit();
    connection.send(message);
  };
  /** The name of the run under way, for race control's bar; read again
   * whenever the state of the run changes. */
  let liveName = $state<string | null>(null);
  const liveState = $derived(
    controls && snapshot && snapshot.state !== 'setup' ? snapshot.state : null,
  );
  $effect(() => {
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
    const { kind } = snapshot;
    const offered = offeredCommands(snapshot).filter(
      (command) => blockedBy(command, snapshot, devices, t) === null,
    );
    const shortcut = shortcutFor(event.key, offered);
    if (shortcut === null) return;
    event.preventDefault();
    if (shortcut === 'help') helpOpen = true;
    else void giveCommand(shortcut, kind, send, t);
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

{#snippet state(current: Snapshot)}
  {@const badge = stateBadge(current.state, devicesAbsent)}
  <div
    class="state-badge"
    class:running={badge.look === 'running'}
    class:paused={badge.look === 'paused'}
  >
    {t(badge.key)}
  </div>
{/snippet}

{#snippet clock(current: Snapshot)}
  <div class="clock">{formatRaceClock(current.elapsed_ms)}</div>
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

  <main class:wide={isWidePage(page)}>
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
        {#if !controls}{@render clock(snapshot)}{/if}
      {/if}
      <HandbookLink {t} place={page} tab={helpTab} />
    </header>

    {#if controls && snapshot}
      <nav class="controls" aria-label={t('role.race_control')}>
        <div class="now">
          {@render state(snapshot)}
          {@render clock(snapshot)}
          {#if liveName}
            <span class="run-name" title={t('setup.run_name')}>{liveName}</span>
          {/if}
          <WeatherBanner weather={snapshot.weather} {t} />
        </div>
        <RaceCommands {snapshot} {devices} {send} {t}>
          <button
            class="shortcuts-button"
            title={t('shortcuts.title')}
            aria-label={t('shortcuts.title')}
            onclick={() => (helpOpen = true)}
          >
            ?
          </button>
        </RaceCommands>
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
      {#if seriesNotice}
        <p class="notice failed" role="alert">{seriesNotice}</p>
      {/if}
      {#each bounceNotices as bounceNotice (bounceNotice)}
        <p class="notice" role="status">{bounceNotice}</p>
      {/each}
      {#if deviceNotices.blocking}
        <p class="notice failed" role="alert">{deviceNotices.blocking}</p>
      {/if}
      {#if deviceNotices.missing}
        <p class="notice" role="status">{deviceNotices.missing}</p>
      {/if}
      {#if darkNotice}
        <p class="notice" role="status">{darkNotice}</p>
      {/if}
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
        {@const notice = controllerNotice(device, t)}
        {#if notice}
          <!-- A device the run goes on without is only warned of. -->
          {@const alert = notice.alert && blocksStart(device)}
          <p class="notice" class:failed={alert} role={alert ? 'alert' : 'status'}>
            {#if devices.length > 1}<strong>{device.name}:</strong>{/if}
            {notice.text}
            {#if notice.detail}<small class="detail">{notice.detail}</small>{/if}
          </p>
        {:else if openedDevice === device.id}
          <p class="notice device-details" role="status">{deviceLabel(device, t)}</p>
        {/if}
      {/each}
      {#if status?.signups.pending && can(role, 'manage_signups') && page !== 'signups'}
        <p class="notice" role="status">
          {t('signup.notice', { count: status.signups.pending })}
          <a href={pageUrl('signups')}>{t('signup.notice_open')}</a>
        </p>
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
        tab={tab ?? extensionTabs[0]}
        ontab={(next) => {
          if (next !== (tab ?? extensionTabs[0])) void go(page, null, false, next);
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
        speechOutput={status?.speech.output ?? null}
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
        {editor}
        onopen={openEditor}
        onclose={closeEditor}
        ontabshown={(shown) =>
          (reportedTab = shown === null ? null : { place: 'statistics', tab: shown })}
      />
    {:else if page === 'evenings'}
      <EveningsPage
        {api}
        {t}
        {language}
        {role}
        {editor}
        onopen={openEditor}
        onclose={closeEditor}
        onloginchange={recheckLogin}
      />
    {:else if page === 'series'}
      <SeriesPage
        {api}
        {t}
        {language}
        {role}
        {editor}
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
      {#if snapshot?.start_lights && lampsShown(snapshot.start_lights)}
        <div class="start-lights">
          <StartLightsPanel lights={snapshot.start_lights} {t} />
        </div>
      {/if}
      {#if snapshot}
        <EveningPanel
          {api}
          {t}
          {role}
          evening={snapshot.evening ?? null}
          raceState={snapshot.state}
          inSetup={snapshot.state === 'setup' && !countingDown && !status?.recovery}
          onloginchange={recheckLogin}
        />
      {/if}
      {#if snapshot?.state === 'setup' && !countingDown && can(role, 'choose_profiles')}
        <section class="setup fields">
          <label>
            <span>{t('setup.kind')}</span>
            <select
              value={snapshot.kind}
              onchange={(event) =>
                connection.send({
                  type: 'select_kind',
                  kind: event.currentTarget.value as SessionKind,
                })}
            >
              {#each kinds as kind (kind)}
                <option value={kind}>{t(`kind.${kind}`)}</option>
              {/each}
            </select>
          </label>
          <label>
            <span>{t('setup.track')}</span>
            <select
              value={snapshot.track.id}
              onchange={(event) =>
                connection.send({ type: 'select_track', id: event.currentTarget.value })}
            >
              {#each status?.profiles.tracks ?? [] as profile (profile.id)}
                <option value={profile.id}>{profile.name}</option>
              {/each}
            </select>
          </label>
          {#if snapshot.kind === 'mini'}
            {#if status}
              <MiniSetup mini={status.mini} send={(message) => connection.send(message)} {t} />
            {/if}
          {:else}
            <label>
              <span>{t('setup.race')}</span>
              <select
                value={snapshot.race_profile.id}
                onchange={(event) =>
                  connection.send({ type: 'select_race', id: event.currentTarget.value })}
              >
                {#each status?.profiles.races ?? [] as profile (profile.id)}
                  <option value={profile.id}>{profile.name}</option>
                {/each}
              </select>
            </label>
          {/if}
          {#if snapshot.kind !== 'practice' && snapshot.kind !== 'mini'}
            <SeriesSetup
              {api}
              {t}
              choice={snapshot.series_choice ?? null}
              onfailed={(text) => (seriesNotice = text)}
              onloginchange={recheckLogin}
            />
          {/if}
          {#if can(role, 'name_runs')}
            <label>
              <span>{t('setup.run_name')}</span>
              <input
                class="run-name-field"
                value={runName.text}
                oninput={(event) => runName.typed(event.currentTarget.value)}
                onchange={() => runName.commit()}
                maxlength="60"
                placeholder={t('setup.run_name_placeholder')}
              />
            </label>
          {/if}
          <button onclick={() => connection.send({ type: 'reload_profiles' })}>
            <RefreshCw />{t('action.reload_profiles')}
          </button>
        </section>
      {/if}

      {#if assigning && rosterError}
        <!-- The drivers, teams and cars to choose from could not be loaded. -->
        <p class="error" role="alert">{rosterError}</p>
      {/if}
      {#if snapshot?.meeting && heats && assigning && roster}
        <MeetingSetup
          meeting={snapshot.meeting}
          drivers={roster.drivers}
          teams={roster.teams}
          cars={roster.cars}
          send={(message) => connection.send(message)}
          {t}
        />
      {:else if snapshot && assigning && roster}
        <section class="assign">
          <h2 class="section-head">{t('setup.lanes')}</h2>
          {#each snapshot.track.lanes as entry, index (index)}
            <LaneAssign
              lane={entry}
              name={laneName(snapshot.track.lanes, index, t)}
              drivers={roster.drivers}
              teams={roster.teams}
              cars={roster.cars}
              onassign={(assignment) => assign(index, assignment)}
              {t}
            />
          {/each}
          {#if roster.drivers.length === 0 && !rosterError}
            <p class="muted">{t('setup.no_drivers_yet')}</p>
          {/if}
        </section>
      {/if}
      {#if snapshot}
        <PursuitPreview {snapshot} {t} />
      {/if}

      {#if snapshot}
        {@const run = runLabel(snapshot)}
        {@const planPlace = heatPlanPlace(snapshot.state, countingDown)}
        {#if planPlace === 'above'}{@render heatPlan(snapshot)}{/if}
        {@const knockout = snapshot.state === 'over' ? null : knockoutStatus(snapshot.knockout, t)}
        {#if run}
          <p class="run">{run}</p>
        {/if}
        {#if knockout}
          <p class="knockout">{knockout}</p>
        {/if}
        <div class="standings">
          <table>
            <thead>
              <tr>
                <th>{t('column.position')}</th>
                <th>{t('column.lane')}</th>
                <th class="number">{t('column.laps')}</th>
                <th class="number">{t('column.last')}</th>
                <th class="number">{t('column.best')}</th>
                <th class="number">
                  {t(
                    snapshot.standings.some((standing) => standing.consistency)
                      ? 'column.spread'
                      : 'column.gap',
                  )}
                </th>
                {#if withFuel}<th class="fuel">{t('column.fuel')}</th>{/if}
                {#if withTires}<th class="fuel">{t('tires.label')}</th>{/if}
              </tr>
            </thead>
            <tbody>
              {#each snapshot.standings as standing, index (standing.lane)}
                {@const entry = snapshot.track.lanes[standing.lane]}
                {@const countdown = laneCountdown(snapshot, standing.lane)}
                {@const mark = raceMark({
                  ...standing,
                  finished: standing.finished && !standing.disqualified,
                })}
                <tr
                  style:--lane-color={entry?.color}
                  class:disqualified={standing.disqualified || mark === 'out'}
                >
                  <td class="position">{index + 1}</td>
                  <td class="lane">
                    <div class="who">
                      {#if entry?.driver?.photo}
                        <img class="avatar" src={entry.driver.photo} alt="" />
                      {:else if entry?.driver}
                        <span class="avatar">{entry.driver.short_name}</span>
                      {/if}
                      <div>
                        {lane(standing.lane)}
                        {#if mark}<span
                            class="finished"
                            class:danger={mark === 'danger'}
                            class:out={mark === 'out'}
                          >
                            {t(
                              mark === 'danger'
                                ? 'knockout.danger'
                                : mark === 'out'
                                  ? 'knockout.out'
                                  : 'standing.finished',
                            )}
                          </span>{/if}
                        {#if entry?.team}<div class="team">{entry.team.name}</div>{/if}
                        {#if entry?.car}<div class="car">{entry.car.name}</div>{/if}
                        {#if countdown}
                          <div class="lane-start"><LaneStartMark start={countdown} {t} /></div>
                        {/if}
                        {#if entry?.team && changingDrivers}
                          <label class="at-controller">
                            <span>{t('race.at_controller')}</span>
                            <PickBox
                              value={entry.driver ? String(entry.driver.id) : ''}
                              entries={idEntries(entry.drivers ?? [])}
                              label={`${lane(standing.lane)}: ${t('race.at_controller')}`}
                              onchange={(value) =>
                                connection.send({
                                  type: 'change_driver',
                                  lane: standing.lane,
                                  driver: Number(value),
                                })}
                              {t}
                            />
                          </label>
                        {/if}
                      </div>
                    </div>
                  </td>
                  <td class="number laps">{standing.laps}</td>
                  <td class="number">{formatLapTime(standing.last_lap_ms)}</td>
                  <td class="number">{formatLapTime(standing.best_lap_ms)}</td>
                  <td class="number">
                    {#if standing.consistency}
                      {spreadText(standing.consistency)}
                      {#if standing.consistency.last_off_mean_ms !== null}
                        <div class="muted">
                          {t('view.last_off_mean', {
                            time: offMeanText(standing.consistency.last_off_mean_ms),
                          })}
                        </div>
                      {/if}
                    {:else}
                      {gapLabel(standing.gap, t)}
                    {/if}
                    {#if standing.penalty_ms > 0}
                      <div class="penalty">
                        {t('standing.penalty', { time: formatLapTime(standing.penalty_ms) })}
                      </div>
                    {/if}
                    {#each penaltyBadges(standing, t) as badge (badge)}
                      <div class="penalty">{badge}</div>
                    {/each}
                    {#if pitBadge(standing, t)}
                      <div class="pits">{pitBadge(standing, t)}</div>
                    {/if}
                    {#if changeBadge(standing, t)}
                      <div class="pits">{changeBadge(standing, t)}</div>
                    {/if}
                    {#if snapshot.power_cut?.includes(standing.lane)}
                      <div class="penalty">{t('race.power_cut')}</div>
                    {/if}
                  </td>
                  {#if withFuel}
                    <td class="fuel">
                      {#if standing.fuel}<FuelBar fuel={standing.fuel} {t} />{/if}
                    </td>
                  {/if}
                  {#if withTires}
                    <td class="fuel">
                      {#if standing.tires}
                        <TireBar tires={standing.tires} rules={snapshot.tires} {t} />
                      {/if}
                    </td>
                  {/if}
                </tr>
              {/each}
            </tbody>
          </table>
        </div>

        {#if can(role, 'control_race') && helpOpen}
          <Modal title={t('shortcuts.title')} onclose={() => (helpOpen = false)}>
            <dl class="shortcuts">
              <dt><kbd>{t('key.enter')}</kbd></dt>
              <dd>{t('shortcuts.start')}</dd>
              <dt><kbd>{t('key.space')}</kbd></dt>
              <dd>{t('shortcuts.pause_resume')}</dd>
              <dt><kbd>{t('key.escape')}</kbd></dt>
              <dd>{t('shortcuts.pause')}</dd>
              {#if canSimulate}
                <dt><kbd>1</kbd>–<kbd>{laneCount}</kbd></dt>
                <dd>{t('shortcuts.simulate')}</dd>
                <dt><kbd>{t('key.shift')}</kbd>+<kbd>1</kbd>–<kbd>{laneCount}</kbd></dt>
                <dd>{t('shortcuts.simulate_chaos')}</dd>
                <dt><kbd>{t('key.shift')}</kbd>+<kbd>0</kbd></dt>
                <dd>{t('shortcuts.simulate_chaos_general')}</dd>
                <dt><kbd>{t('key.sector_keys')}</kbd></dt>
                <dd>{t('shortcuts.simulate_sector', { lanes: laneCount })}</dd>
                {#if snapshot?.track.lanes.some((lane) => lane.refuel === 'sensor' || lane.refuel === 'zone')}
                  <dt><kbd>{t('key.alt')}</kbd>+<kbd>1</kbd>–<kbd>{laneCount}</kbd></dt>
                  <dd>{t('shortcuts.simulate_refuel')}</dd>
                {/if}
              {/if}
              <dt><kbd>?</kbd></dt>
              <dd>{t('shortcuts.help')}</dd>
            </dl>
            <p class="hint">{t('shortcuts.none_for')}</p>
            <div class="buttons">
              <button type="button" class="primary" onclick={() => (helpOpen = false)}>
                <X />{t('action.close')}
              </button>
            </div>
          </Modal>
        {/if}

        {#if status && can(role, 'give_penalties') && snapshot.state !== 'setup' && !countingDown && snapshot.standings.length > 0}
          <PenaltyPanel
            {snapshot}
            rules={status.penalty_rules}
            name={lane}
            send={(message) => connection.send(message)}
            {t}
          />
        {/if}
        {#if can(role, 'correct_laps') && snapshot.kind !== 'practice' && snapshot.state !== 'setup' && !countingDown && snapshot.standings.length > 0}
          <CorrectionPanel
            {snapshot}
            name={lane}
            send={(message) => connection.send(message)}
            {t}
          />
        {/if}

        {#if planPlace === 'below'}{@render heatPlan(snapshot)}{/if}
        {#if snapshot.meeting && heats}
          <MeetingStandings meeting={snapshot.meeting} {t} />
        {/if}

        {#if canSimulate}
          <p class="hint">{t('hint.simulator', { lanes: laneCount })}</p>
        {/if}
      {/if}
    {/if}

    <ol class="notices" aria-live="polite">
      {#each notices as notice (notice.id)}
        <li>{notice.text}</li>
      {/each}
    </ol>
  </main>
</div>

{#snippet heatPlan(current: Snapshot)}
  {#if current.meeting?.bracket}
    <BracketPanel meeting={current.meeting} state={current.state} {t} />
  {/if}
  {#if current.meeting && heats}
    <HeatPlan
      meeting={current.meeting}
      state={current.state}
      lanes={current.track.lanes}
      tires={current.tires}
      {t}
    />
  {/if}
{/snippet}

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

  .run {
    margin: 0;
    font-size: var(--text-xl);
    font-weight: 600;
  }

  .notices {
    position: fixed;
    right: 24px;
    bottom: 24px;
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 8px;
    align-items: end;
    pointer-events: none;
  }

  .notices li {
    padding: 10px 16px;
    border-radius: 10px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-left: 4px solid var(--accent);
    font-size: var(--text-xl);
    font-weight: 600;
  }

  .clock {
    font-size: 40px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .start-lights {
    display: flex;
    justify-content: center;
    margin: 0 0 16px;
  }

  .setup {
    display: flex;
    align-items: end;
    gap: 16px;
    flex-wrap: wrap;
  }

  .setup select,
  .setup .run-name-field {
    min-width: 220px;
    font-size: var(--text-xl);
  }

  .assign {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .who {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .avatar {
    width: 48px;
    height: 48px;
    flex: none;
    border-radius: 50%;
    object-fit: cover;
    display: grid;
    place-items: center;
    font-size: var(--text-md);
    font-weight: 700;
    background: var(--bg);
    border: 1px solid var(--border);
  }

  .car,
  .team {
    font-size: var(--text-base);
    color: var(--muted);
  }

  .at-controller {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-md);
    margin-top: 4px;
  }

  .at-controller :global(.combo) {
    width: 160px;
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

  /* The standings never reach past main, under the sticky command bar or
     beyond the page: when the window is too narrow for every column even
     with the tighter cells below (a phone), they scroll sideways on their
     own. A container, so the cells can tighten by the room main gives
     them (which the side menu narrows), not by the window. */
  .standings {
    overflow-x: auto;
    container-type: inline-size;
  }

  table {
    width: 100%;
    border-collapse: separate;
    border-spacing: 0 8px;
    font-size: var(--text-3xl);
  }

  th {
    text-align: left;
    color: var(--muted);
    font-size: var(--text-base);
    font-weight: 600;
    padding: 0 16px;
  }

  td {
    background: var(--surface);
    padding: 16px;
  }

  td:first-child {
    border-left: 10px solid var(--lane-color);
    border-radius: 12px 0 0 12px;
  }

  td:last-child {
    border-radius: 0 12px 12px 0;
  }

  tr.disqualified td {
    color: var(--muted);
  }

  .penalty {
    color: var(--highlight);
    font-size: 0.8em;
  }

  .pits {
    color: var(--muted);
    font-size: 0.8em;
  }

  /* Room for the bars: 8em of the table's large type, so that with fuel
     and tires all columns fit main's full width. */
  td.fuel,
  th.fuel {
    min-width: 8em;
  }

  /* Narrower than main's full width (a smaller window, the side menu open):
     tighter cells, so every column still fits at 1280 pixels. */
  @container (width < 1060px) {
    th {
      padding: 0 10px;
    }

    td {
      padding: 16px 10px;
    }
  }

  .number {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .position,
  .laps {
    font-weight: 800;
  }

  .finished {
    margin-left: 12px;
    font-size: var(--text-base);
    color: var(--running-fg);
    background: var(--running-bg);
    padding: 4px 10px;
    border-radius: 999px;
  }

  /* In a knock-out race: in danger of going out next, or out; the colours
     of the race views' marks. */
  .finished.danger {
    color: var(--button-danger-fg);
    background: var(--button-danger);
  }

  .finished.out {
    color: var(--bg);
    background: var(--muted);
  }

  /* In a pursuit race, the lane's countdown to its own green: the start
     mark of the race views (LaneStartMark.svelte), at the size of the
     lines below the name. */
  .lane-start {
    --finish-size: var(--text-base);
    max-width: 14em;
    margin-top: 6px;
  }

  .knockout {
    margin: 0;
    font-size: var(--text-lg);
    font-weight: 600;
    color: var(--highlight);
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
  }

  /* The name of the run under way; a long one is cut short. */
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
  }

  .shortcuts-button {
    min-height: 64px;
    min-width: 64px;
    margin-left: auto;
    font-size: var(--text-3xl);
    font-weight: 700;
    border-radius: 14px;
  }

  .shortcuts {
    margin: 0 0 16px;
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 10px 16px;
    align-items: baseline;
  }

  .shortcuts dt {
    white-space: nowrap;
  }

  .shortcuts dd {
    margin: 0;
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
