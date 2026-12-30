<script lang="ts">
  // A race view for a display, read-only without a login. Race control gets
  // its command buttons over the view, or at the bottom of the winner screen
  // or a heat's finish screen, folded to the pause during a run, a dialog for
  // the metre laps once the time is up, and its shortcuts always; on the
  // chaos button the buttons take the button's place, without shortcuts.
  // Colour scheme and language come from the link, else from this browser;
  // neither is saved, so a view does not change the settings of race control.
  // A theme the link or preset names (`theme=<id>`) takes the display's
  // place of the installation's; main.ts and PresetView.svelte load it
  // before the view mounts, and a new revision of the look loads it again.
  // With sound, the view asks for a click first (browsers block audio until
  // then) and then plays the chosen tones and speaks the chosen events of its
  // lanes and of the race, the tone first (at the end of a run the winner's
  // own melody instead of the fanfare, unless switched off); the first
  // entry of the speech settings that can speaks, a voice of the service or
  // the browser. The side menu is there but
  // closed, its button showing only while the mouse moves or the screen is
  // touched; arrow keys and swipes move on to the next design. The chaos
  // button shows only the race's state and the button or race control's: no
  // lanes, race sounds or winner screen; it opens with a tap to arm it. The
  // chaos button and the phone view warn when the connection is lost: the
  // screen red, and (once armed or touched; on the phone only while a run
  // is under way) an alarm tone and vibration, whatever the sound settings
  // say. The bracket's design shows only the tournament bracket, with race
  // control's buttons at its bottom.
  // A replay of a saved run takes the race's place: race control's on every
  // display, or the display's own when its link says `replay=<id>`; it
  // says so at the top, with its speed, and race control's buttons give way
  // to the replay's bar (on every display only for race control, then
  // while the mouse moves or it is paused); sound only at 1×.
  // As a preview in a frame (`preview=1`, PreviewFrame.svelte) the view
  // acts on nothing (lib/views/preview.ts): no login, keys, swipes, chaos,
  // sound or slide show, no menu, replay notice or bar, and its link stays
  // as it is; it shows the theme the page around it sends (lib/preview.ts).
  // The layout editor's preview (`LAYOUT_DRAFT_VIEW` with `preview=1`)
  // draws the draft the page around its frame sends (`listenForLayouts`) as
  // a view of its own, and tells it where it drew the grid and the blocks.
  // A link or preset naming a view of a package the page does not have yet
  // (`settings.pending`) shows the message of a lost connection until the
  // views of packages are there, then that view, or else, for a link, the
  // chooser (`onunknown`) and, for a preset, the first view; its link keeps
  // the id and own settings as they came meanwhile. A new revision of the
  // views of packages draws a layout shown anew.
  import { untrack } from 'svelte';
  import { announcementText } from '../lib/announcements';
  import { Api, type Me } from '../lib/api';
  import { entrantName, turnsOf } from '../lib/meeting';
  import { waitingForLane } from '../lib/field';
  import { browserAwakeEnv, keepAwake } from '../lib/keepAwake';
  import { Connection, serviceUrl } from '../lib/connection.svelte';
  import { appearance } from '../lib/appearance/state.svelte';
  import { listenForLayouts, listenForThemes, sendBlocks } from '../lib/preview';
  import {
    drawsLayoutDraft,
    keepsAwake,
    mayArm,
    openedLink,
    soundAtStart,
    speaks,
    viewAsksMetreLaps,
    viewDrawAgain,
    viewChangesDrivers,
    viewKeyAction,
    viewLink,
    viewNotesPositions,
    viewRole,
    controlRole,
    viewShowsCommands,
    viewShowsSlideshow,
    viewSwipe,
  } from '../lib/views/preview';
  import { labelText, translate, type Language, type MessageKey, type Params } from '../lib/i18n';
  import { browserLanguage, browserScheme, showPageIn } from '../lib/look';
  import { laneLabel, laneSpokenLabel } from '../lib/lanes';
  import { roleOf } from '../lib/permissions';
  import type { Announcement, ClientMessage } from '../lib/protocol';
  import {
    blobSound,
    browserSound,
    browserSynth,
    SpeechQueue,
    type QueuedClip,
    unlockBrowserSpeech,
  } from '../lib/speech';
  import { EntrySpeaker } from '../lib/speechEntries';
  import { lampsShown, lightsSize, startUnderWay, StartTones } from '../lib/startLights';
  import { alertTone, lightsBeep, toneClip, unlockAudio } from '../lib/tones';
  import {
    ALARM_VIBRATION,
    alarmAudible,
    ARMED_VIBRATION,
    ConnectionAlarm,
    RESTORED_VIBRATION,
    warnsOfLostConnection,
  } from '../lib/views/connectionAlarm';
  import { melodyClip } from '../lib/melody';
  import type { ColorScheme } from '../lib/theme';
  import type { LogEntry } from '../lib/views/events';
  import {
    eventSound,
    heardEvents,
    type QueuedEvent,
    type ViewSoundMakers,
  } from '../lib/views/announce';
  import { PHONE_LANES_KEY, lanesToPick, rememberedLanes } from '../lib/views/phone';
  import { resolvePending, toggleLane, type ViewSettings } from '../lib/views/route';
  import { viewPackages } from '../lib/views/packages.svelte';
  import { giveCommand } from '../lib/raceControl';
  import { resultScreen } from '../lib/views/heatScreen';
  import { runSlideshow, sleep, type Slide } from '../lib/views/slideshow';
  import { hasRainEffect } from '../lib/views/rain';
  import { ghostRuns, hasGhost, type GhostSetup } from '../lib/views/ghost';
  import type { DisplayAddress, GhostLaps, LayoutDetail } from '../lib/api';
  import { linkBase } from '../lib/displayAddress';
  import { supersedes } from '../lib/views/supersede';
  import { shownLanes } from '../lib/views/standings';
  import { stepDesign, swipesFrom } from '../lib/views/switch';
  import { layoutDraftEntry, type ViewId } from '../lib/views/directory';
  import {
    heardLog,
    laneChoiceOf,
    replayBarStays,
    roomAbove,
    shownDesign,
    shownEntry,
    shownScreen,
    viewRoom,
    viewSource,
    type ViewRoom,
  } from '../lib/views/host';
  import { ViewContext } from '../lib/views/viewContext.svelte';
  import { foldedCommands } from '../lib/views/raceCommands';
  import { MetreLapPrompt } from '../lib/views/metreLapDialog.svelte';
  import { openModals } from '../lib/modals.svelte';
  import { driverChangeLanes, isChangeDue } from '../lib/driverChange';
  import { StartHold } from '../lib/startHold.svelte';
  import { releaseFocus, usesKey } from '../lib/shortcuts';
  import BracketScreen from './BracketScreen.svelte';
  import ClosedDayScreen from './ClosedDayScreen.svelte';
  import DriversDialog from './DriversDialog.svelte';
  import EveningScreen from './EveningScreen.svelte';
  import ArmScreen from './ArmScreen.svelte';
  import LostWarning from './LostWarning.svelte';
  import DriverChangeDialog from './DriverChangeDialog.svelte';
  import MetreLapDialog from './MetreLapDialog.svelte';
  import HeatScreen from './HeatScreen.svelte';
  import PositionsDialog from './PositionsDialog.svelte';
  import RainOverlay from './RainOverlay.svelte';
  import SlideshowScreen from './SlideshowScreen.svelte';
  import ViewCommands from './ViewCommands.svelte';
  import ViewHost from './ViewHost.svelte';
  import { layoutDraftModule, viewModule } from './builtinViews';
  import WinnerScreen from './WinnerScreen.svelte';
  import SideMenu from '../SideMenu.svelte';
  import { menuPresets } from '../lib/menuPresets.svelte';
  import StartLightsPanel from '../StartLightsPanel.svelte';
  import StopBehindDialog from '../StopBehindDialog.svelte';
  import { displayName } from '../lib/probe';
  import { can } from '../lib/permissions';
  import {
    replayJumped,
    replayLinkKey,
    replayLinkPosition,
    replaySocketQuery,
    replaySounds,
  } from '../lib/replay';
  import ReplayBar from '../ReplayBar.svelte';
  import Menu from '@lucide/svelte/icons/menu';

  let {
    settings: initial,
    replay: ownReplay = null,
    preview: asPreview = false,
    onunknown = null,
  }: {
    settings: ViewSettings;
    /** The saved result this display replays for itself; `null`: the race. */
    replay?: number | null;
    /** Whether the view is a preview in a frame, which acts on nothing. */
    preview?: boolean;
    /** Opens the chooser in place of the page, for a link to a view no
     * package has (`settings.pending`); `null`: the first view shows, as
     * for a preset. */
    onunknown?: (() => void) | null;
  } = $props();
  /** Fixed for the page's life. */
  const preview = untrack(() => asPreview);
  /** Fixed for the page's life, as its connection is. */
  const ownResult = untrack(() => ownReplay);
  /** Where the display's own replay stood when its link was last written:
   * a reload goes on there. */
  const ownStart =
    ownResult === null
      ? null
      : replayLinkPosition(new URLSearchParams(window.location.search), ownResult);

  /** The settings shown: those of the link, until the design, language or
   * colour scheme is changed here; the address follows them. */
  let settings = $state(untrack(() => $state.snapshot(initial)));

  function change(next: Partial<ViewSettings>) {
    settings = { ...settings, ...next };
    writeLink();
  }

  /** Writes the view's link anew: its settings and, for its own replay,
   * where that stands. */
  function writeLink() {
    const position = connection.replay?.scope === 'own' ? connection.replay : null;
    const link = viewLink(preview, $state.snapshot(settings), ownResult, position);
    if (link !== null) history.replaceState(null, '', link);
  }

  // A link by an older name of the view shows the view's id in the address
  // bar from the start, for bookmarks and copies of the address.
  const opened = openedLink(preview, window.location.pathname, window.location.search);
  if (opened !== null) history.replaceState(null, '', opened);

  function showDesign(design: ViewId) {
    menuOpen = false;
    if (design !== settings.design) change({ design, pending: false });
  }

  // A view pending is decided once the views of packages are there.
  $effect(() => {
    if (!settings.pending || !viewPackages.loaded) return;
    untrack(() => {
      const unknown = onunknown;
      const resolved = resolvePending(
        $state.snapshot(settings),
        unknown === null ? 'first' : 'chooser',
      );
      if (resolved === null) unknown?.();
      else settings = resolved;
    });
  });

  const language = $derived(settings.language ?? browserLanguage());
  const mode = $derived(settings.mode ?? browserScheme());
  $effect(() => showPageIn(language, mode));
  // Shown already when the view mounts; the same id again changes nothing.
  void appearance.showOwnTheme(untrack(() => settings.theme));
  /** Changes with the colour scheme and the display's theme, for the
   * rain to read its colours again. */
  const rainLook = $derived(
    `${mode} ${appearance.themes.display?.id ?? ''} ${appearance.revision ?? ''} ${appearance.previews}`,
  );
  // A preview shows the theme the page around its frame sends.
  $effect(() =>
    preview
      ? listenForThemes('display', (theme) => appearance.showPreview('display', theme))
      : undefined,
  );

  const t = (key: MessageKey, params?: Params) => translate(language, key, params);

  /** Whether the view is the layout editor's draft. */
  const drafting = $derived(drawsLayoutDraft(preview, settings.design));
  /** The draft the layout editor sent last; `null` before the first. */
  let draft = $state.raw<LayoutDetail | null>(null);
  $effect(() => (drafting ? listenForLayouts((layout) => (draft = layout)) : undefined));
  /** The entry of the draft, as a package's layout. */
  const draftEntry = $derived(drafting && draft !== null ? layoutDraftEntry(draft) : null);

  /** What the view shown is and can do: for a layout switched off or
   * deleted the TV big screen, which the frame then asks in full (slide
   * show, rain, ghost, keys, the next design), not the id of the link. */
  const entry = $derived(shownEntry(settings.design, draftEntry));
  /** The id of the view shown; the link's while it is pending. */
  const shownId = $derived(shownDesign(settings.design, settings.pending, entry));
  /** Whether the design shows lanes and plays sounds. */
  const withLanes = $derived(entry.lanes);

  // A view that picks its lanes (the phone) shows those of the link, else
  // those the driver chose on this display before; with neither, it asks.
  let remembered = $state(localStorage.getItem(PHONE_LANES_KEY));
  let picking = $state(false);
  const laneChoice = $derived(laneChoiceOf(entry, settings.lanes, remembered, preview, picking));
  /** Whether the lanes may be chosen on the display. */
  const canChoose = $derived(laneChoice.canChoose);
  const choosing = $derived(laneChoice.choosing);
  const chosenLanes = $derived(laneChoice.lanes);

  const connection = new Connection(
    serviceUrl(window.location),
    untrack(() => displayName(settings.design, chosenLanes)),
    undefined,
    undefined,
    (self) => (ownResult === null ? '' : replaySocketQuery(ownResult, self.replay ?? ownStart)),
  );
  // The display's own replay keeps where it stands in the link, so that a
  // reload goes on there: every few seconds while it plays, and at once
  // when it is paused, played, sped up or slowed down, or jumps.
  let linkKey = '';
  $effect(() => {
    const shown = connection.replay;
    if (ownResult === null || shown === null || shown.scope !== 'own') return;
    const key = replayLinkKey(shown, connection.replayMoves);
    if (key === linkKey) return;
    linkKey = key;
    untrack(writeLink);
  });
  /** The replay shown, if any: this display's own, else race control's. */
  const replay = $derived(connection.replay);
  /** What the view shows: the replay's moment, else the race. */
  const snapshot = $derived(
    replay ? replay.snapshot : ownResult === null ? connection.snapshot : null,
  );
  $effect(() => {
    connection.page = displayName(settings.design, chosenLanes);
    // A preview is no display: it answers no probes.
    connection.display = preview ? null : connection.page;
  });

  /** Where the logo of the track is served, if this display shows its
   * logo (the track's, else the theme's, else SlotPilot's). */
  const trackLogo = $derived(settings.logo ? (snapshot?.track.logo ?? null) : null);

  const lanes = $derived(shownLanes(chosenLanes, snapshot?.track.lanes.length ?? 0));
  /** The lanes ticked in the picker; `null`: all. */
  let picked = $state<number[] | null>([]);

  function pickLanes() {
    picked = lanesToPick(laneChoice.choice, snapshot?.track.lanes.length ?? 0);
    picking = true;
  }

  function savePicked() {
    remembered = rememberedLanes(picked);
    localStorage.setItem(PHONE_LANES_KEY, remembered);
    picking = false;
  }

  // The menu shows what the login may open; race control logged in on the
  // phone may pause and resume; chaos is for everyone.
  const api = new Api();
  let me = $state<Me | null>(null);
  const role = $derived(viewRole(preview, roleOf(me)));
  /** The same for race control's buttons, dialogs and keys, which this
   * display may do without. */
  const staff = $derived(controlRole(role, shownId, settings.controls));
  function refreshLogin() {
    api.me().then(
      (next) => (me = next),
      () => (me = null),
    );
  }
  refreshLogin();

  async function logout() {
    try {
      await api.logout();
    } finally {
      refreshLogin();
      connection.reconnect();
    }
  }

  /** The screen that covers the design after a run or a heat, if this
   * display shows it. */
  const result = $derived(settings.winner ? resultScreen(snapshot) : null);

  /** Whether the side menu is open; a display starts with it closed. */
  let menuOpen = $state(false);
  /** Whether the menu button shows: for a while after the mouse moved or
   * the screen was touched. */
  const BUTTON_SHOWN_MS = 3_000;
  let awake = $state(false);
  let sleepTimer: ReturnType<typeof setTimeout> | undefined;
  function wake() {
    awake = true;
    clearTimeout(sleepTimer);
    sleepTimer = setTimeout(() => (awake = false), BUTTON_SHOWN_MS);
  }

  /** Whether the page may sound and vibrate, for the warning of a lost
   * connection: since the tap that armed a view armed first (`arming`, the
   * chaos button), or on other designs since the first touch or key
   * anywhere (browsers allow it only after one). It lasts for the page's
   * life. */
  let armed = $state(false);
  function arm(confirm: boolean) {
    if (!mayArm(preview)) return;
    unlockAudio();
    armed = true;
    if (confirm) {
      alertTone('armed');
      navigator.vibrate?.(ARMED_VIBRATION);
    }
  }
  /** Arms on the first touch or key, but on a view armed first, which has
   * its own screen for it. */
  function armByTouch() {
    if (!armed && !entry.arming) arm(false);
  }

  /** Whether the page warns that its connection is lost. */
  let lostShown = $state(false);
  const alarm = new ConnectionAlarm(
    {
      show: (lost) => (lostShown = lost),
      alarm: () => {
        alertTone('lost');
        navigator.vibrate?.(ALARM_VIBRATION);
      },
      restored: () => {
        alertTone('restored');
        navigator.vibrate?.(RESTORED_VIBRATION);
      },
    },
    { watching: false, connected: false, armed: false, audible: false },
  );
  $effect(() => {
    alarm.update({
      watching: warnsOfLostConnection(shownId),
      connected: connection.connected,
      armed,
      // As the race stood when last heard of, not a replay's.
      audible: alarmAudible(shownId, connection.snapshot),
    });
  });
  $effect(() => () => alarm.stop());

  // Every race view keeps its screen on while it shows (lib/keepAwake.ts):
  // a display should not go to sleep, nor a phone, which cannot warn of a
  // lost connection with its screen off.
  $effect(() => (keepsAwake(preview) ? keepAwake(browserAwakeEnv()) : undefined));

  const devices = $derived(connection.status?.devices ?? []);
  // A theme chosen, changed or deleted: the status's revision of the look
  // changes, and the view takes the new look at once.
  $effect(() => appearance.follow(connection.status?.appearance.revision));
  // A layout made, changed, switched or deleted: the views of packages
  // are loaded again, and a layout shown is drawn anew.
  $effect(() => viewPackages.follow(connection.status?.views_revision));
  $effect(() => menuPresets.follow(connection.status?.presets_revision));
  const recovery = $derived(connection.status?.recovery != null);
  const trackName = (id: string) =>
    connection.status?.profiles.tracks.find((track) => track.id === id)?.name ?? id;
  const send = (message: ClientMessage) => {
    hold.gave(message.type);
    connection.send(message);
  };

  /** Whether this display shows the slide show now: switched on for a
   * design that has it, and race control idle in setup; a race day closed
   * shows in its place until something else is set up. */
  const idle = $derived(
    result !== 'day' &&
      viewShowsSlideshow({
        preview,
        slideshow: settings.slideshow,
        design: shownId,
        choosing,
        replay: replay !== null,
        snapshot,
        recovery,
      }),
  );
  /** What the ghost drives against, if this display shows it now: in a
   * driver view during practice and qualifying, never in a replay (the
   * saved laps would include the replayed run itself and later ones). */
  const ghostSource = $derived(
    settings.ghost !== 'off' &&
      (draftEntry?.ghost ?? hasGhost(shownId)) &&
      replay === null &&
      snapshot !== null &&
      ghostRuns(snapshot.kind)
      ? settings.ghost
      : null,
  );
  /** The saved laps of the track, loaded again when the track or the
   * run's state changes, as after a result was saved. */
  let ghostLaps = $state<{ track: string; laps: GhostLaps } | null>(null);
  const ghostKey = $derived(
    ghostSource !== null && snapshot ? `${snapshot.track.id}\n${snapshot.state}` : null,
  );
  $effect(() => {
    if (ghostKey === null) return;
    const track = untrack(() => snapshot?.track.id);
    if (track === undefined) return;
    let current = true;
    api.ghostLaps(track).then(
      (laps) => {
        if (current) ghostLaps = { track, laps };
      },
      () => {},
    );
    return () => {
      current = false;
    };
  });
  const ghost: GhostSetup | null = $derived(
    ghostSource === null
      ? null
      : {
          source: ghostSource,
          laps:
            ghostLaps !== null && ghostLaps.track === snapshot?.track.id ? ghostLaps.laps : null,
        },
  );

  /** Where phones reach the service, for the sign-up slide's link
   * (lib/displayAddress.ts). */
  let display = $state<DisplayAddress | null>(null);
  $effect(() => {
    api.displayAddress().then(
      (answer) => (display = answer),
      () => (display = null),
    );
  });
  const linkOrigin = $derived(linkBase(window.location, display).origin);

  /** The slide on show; `null`: the design. */
  let slide = $state<Slide | null>(null);
  $effect(() => {
    if (!idle) return;
    const controller = new AbortController();
    void runSlideshow(
      {
        // Read when asked, not followed: the slides change after a round.
        load: () => api.slideshow(untrack(() => snapshot?.track.id)),
        show: (next) => (slide = next),
        sleep,
      },
      controller.signal,
    );
    return () => {
      controller.abort();
      slide = null;
    };
  });
  let overlayHeight = $state(0);
  /** How far the notice of a lost connection stands from the window's top. */
  const OFFLINE_TOP = 16;
  /** The start lights the frame shows over the view; `null`: none, or a
   * block of the layout shows them. */
  const frameLights = $derived.by(() => {
    const lights = snapshot?.start_lights;
    if (!lights || !lampsShown(lights) || !settings.startLights || settings.pending) return null;
    return !choosing && withLanes && entry.startLights === 'frame' && lanes.length > 0
      ? lights
      : null;
  });
  let lightsPanel = $state<HTMLElement | null>(null);
  let lightsHeight = $state(0);
  let noticePanel = $state<HTMLElement | null>(null);
  let noticeHeight = $state(0);
  let offlineHeight = $state(0);
  let replayBarHeight = $state(0);
  /** Where the small lamps of a pause and the replay's notice, side by side
   * at the top of the window, end; 0: neither shows. */
  let aboveEnd = $state(0);
  $effect(() => {
    const small = frameLights !== null && lightsSize(frameLights) === 'compact';
    // Followed, but read anew below: when the lamps have just become small,
    // this is still the large ones' height.
    void [lightsHeight, noticeHeight];
    const ends = [small ? lightsPanel : null, noticePanel].map((panel) =>
      panel ? panel.offsetTop + panel.offsetHeight : 0,
    );
    aboveEnd = Math.max(...ends);
  });
  /** Whether the display says that its connection is lost, over the view. */
  const offline = $derived(snapshot !== null && !connection.connected);
  /** Where it says so: below the lamps and the replay's notice; the phone
   * view has the lamps above its title and keeps it at the top. */
  const offlineTop = $derived(
    Math.max(OFFLINE_TOP, entry.shape === 'phone' ? 0 : roomAbove(aboveEnd)),
  );
  /** What the view leaves free at the top and the bottom, as set last. */
  let room: ViewRoom = { top: 0, bottom: 0 };
  /** The phone view leaves the height of the buttons or the replay's bar
   * free at its end, within the window where it can (PhoneView.svelte); the
   * other views built in end above them and begin below the lamps and the
   * notices (`--room-below`, `--room-above`, layoutRoots.css). */
  $effect(() => {
    const bar = replayBar && replay !== null && replayBarStays(replay) ? replayBarHeight : 0;
    const height = Math.max(shown.overlay ? overlayHeight : 0, bar);
    room = viewRoom(room, {
      above: offline ? offlineTop + offlineHeight : aboveEnd,
      below: height,
      starting: startUnderWay(snapshot?.start_lights),
    });
    const { style } = document.body;
    style.setProperty('--commands-height', `${height > 0 ? height + 8 : 0}px`);
    style.setProperty('--room-below', `${room.bottom}px`);
    style.setProperty('--room-above', `${room.top}px`);
  });
  $effect(() => () => {
    for (const name of ['--commands-height', '--room-below', '--room-above']) {
      document.body.style.removeProperty(name);
    }
  });

  /** Whether the snapshot shown came over the connection as it is now: the
   * one kept from before a lost connection may be out of date. */
  let fresh = $state(false);
  $effect(() => {
    if (!connection.connected) fresh = false;
  });
  $effect(() => {
    void snapshot;
    if (untrack(() => connection.connected)) fresh = true;
  });
  /** Whether it rains; `null` while not known. */
  const raining = $derived(fresh && snapshot ? snapshot.weather?.rain === true : null);
  /** Whether rain may fall over the design: one that has it, not covered
   * by a screen of its own. */
  const rainShown = $derived(
    settings.rain &&
      (draftEntry?.rain ?? hasRainEffect(shownId)) &&
      !choosing &&
      lanes.length > 0 &&
      result === null &&
      !(slide && idle),
  );

  function onkeydown(event: KeyboardEvent) {
    // An open dialog keeps the keys, wherever the focus is.
    if (openModals.count > 0) return;
    if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return;
    if (usesKey(event.target as HTMLElement | null, event.key)) return;
    const action = viewKeyAction(event.key, {
      preview,
      design: shownId,
      snapshot,
      devices,
      role: staff,
      waiting: { asking: askingSound, recovery },
      replay: replay !== null,
      choosing,
      repeat: event.repeat,
      menu: menuOpen,
    });
    if (action === null) return;
    event.preventDefault();
    if ('command' in action) {
      if (action.command === 'start' && hold.held) return;
      if (snapshot) void giveCommand(action.command, snapshot, send, t);
    } else showDesign(stepDesign(shownId, action.step));
  }

  /** Where a touch of one finger began; `null`: none, or more fingers. */
  let touchStart: { x: number; y: number } | null = null;
  function ontouchstart(event: TouchEvent) {
    wake();
    const touch = event.touches[0];
    const target = event.target instanceof Element ? event.target : null;
    // The lane choice and the replay bar keep their swipes.
    touchStart =
      event.touches.length === 1 && !choosing && swipesFrom(target)
        ? { x: touch.clientX, y: touch.clientY }
        : null;
  }
  function ontouchend(event: TouchEvent) {
    const start = touchStart;
    touchStart = null;
    const touch = event.changedTouches[0];
    if (start === null || menuOpen || !touch) return;
    const step = viewSwipe(touch.clientX - start.x, touch.clientY - start.y, preview);
    if (step !== null) showDesign(stepDesign(shownId, step));
  }
  // Displays fill the screen; the phone scrolls when its lanes do not fit.
  $effect(() => {
    document.body.style.overflow = entry.shape === 'phone' ? 'auto' : 'hidden';
  });

  /** What the view calls a lane: its driver, else the lane's name. */
  const name = (lane: number) => laneLabel(snapshot?.track.lanes ?? [], lane, t);

  /** How announcements say a lane: its driver's spoken name, else as shown. */
  const spokenName = (lane: number) => laneSpokenLabel(snapshot?.track.lanes ?? [], lane, t);

  /** Whether the replay's bar shows: always for the display's own, on every
   * display for race control while the mouse moves or it is paused. */
  const replayBar = $derived(
    !preview &&
      replay !== null &&
      !choosing &&
      (replay.scope === 'own' || (can(staff, 'replay_all') && (awake || replay.paused))),
  );

  /** Whether announcements are spoken; `null`: not asked yet. */
  let soundOn = $state<boolean | null>(untrack(() => soundAtStart(settings.sound, preview)));
  /** Whether the display still asks about its sound. */
  const askingSound = $derived(withLanes && settings.sound && soundOn === null);
  const commanded = $derived({
    preview,
    design: shownId,
    snapshot,
    role: staff,
    replay: replay !== null,
    choosing,
    asking: askingSound,
  });
  /** Whether race control's buttons show. */
  const commands = $derived(viewShowsCommands(commanded));
  /** The team lanes race control can hand to another driver here. */
  const changeLanes = $derived(
    commands && !recovery && snapshot ? driverChangeLanes(snapshot, t) : [],
  );
  let changingDriver = $state(false);
  // Over or not allowed for now: it does not come back by itself.
  $effect(() => {
    if (changeLanes.length === 0) changingDriver = false;
  });
  /** Whether race control is asked for the metre laps here. */
  const metreLapsDue = $derived(viewAsksMetreLaps(commanded) && !recovery);
  const prompt = new MetreLapPrompt(sessionStorage);
  $effect(() => {
    const heat = metreLapsDue ? String(snapshot?.meeting?.current_heat ?? 'race') : null;
    const waits = openModals.count > 0;
    untrack(() => prompt.follow(heat, waits));
  });
  /** Whether race control may note where the cars stand, and does. */
  const positionsOpen = $derived(viewNotesPositions(commanded) && !recovery);
  let noting = $state(false);
  $effect(() => {
    if (!positionsOpen) noting = false;
  });
  /** What draws again who drives when, while race control may. */
  const draw = $derived(viewDrawAgain(commanded));
  /** Whether race control may change who drives here, in a dialog, which
   * closes once that is over: a start with lights or of another run, the
   * practice's time up or its end, by whomever. */
  const driversDue = $derived(viewChangesDrivers(commanded) && !recovery);
  let driversOpen = $state(false);
  $effect(() => {
    if (!driversDue) driversOpen = false;
  });
  const waiting = $derived(
    driversDue && snapshot
      ? waitingForLane(snapshot, connection.status?.field ?? []).map(entrantName)
      : [],
  );
  /** The race's own state, whatever a replay shows. */
  const raceState = $derived(connection.snapshot?.state ?? null);
  const hold = new StartHold();
  $effect(() => {
    const state = raceState;
    untrack(() => {
      hold.follow(state);
      if (state !== null && state !== 'metre_laps') prompt.settled();
    });
  });
  $effect(() => () => hold.stop());
  /** The screen that shows, the view or one of the frame's, and whether
   * race control's commands lie over it. */
  const shown = $derived(
    shownScreen({
      // A view pending shows the message of a lost connection.
      snapshot: snapshot !== null && !settings.pending,
      choosing,
      entry,
      result,
      slide: slide !== null,
      idle,
      lanes: lanes.length,
      commands,
    }),
  );
  const speech = new SpeechQueue<QueuedEvent>(
    (newer, older) => newer.spoken && supersedes(newer.event, older.event),
  );

  // What still waits to be said would come late, all at once, when the
  // connection is back.
  $effect(() => {
    if (!connection.connected) speech.clear();
  });

  /** Which replay is shown, if any: when it begins or ends, the race
   * events of what was shown before go, and what waits to be said too;
   * faster than the run, nothing is said. */
  const replayShown = $derived(replay ? `${replay.scope}:${replay.result}` : null);
  $effect(() => {
    void replayShown;
    untrack(() => {
      log = [];
      speech.clear();
    });
  });
  $effect(() => {
    if (!replaySounds(replay)) speech.clear();
  });
  /** Where the replay stood at its last message: a jump, back or far ahead,
   * leaves the race events shown before it behind. */
  let replayAt: number | null = null;
  $effect(() => {
    const at = replay?.at_ms ?? null;
    const speed = replay?.speed ?? 1;
    if (at !== null && replayAt !== null && replayJumped(replayAt, at, speed)) {
      untrack(() => {
        log = [];
        speech.clear();
      });
    }
    replayAt = at;
  });

  function setSound(on: boolean) {
    soundOn = on;
    if (on) unlockBrowserSpeech();
    else speech.clear();
  }

  /** The browser's own speech synthesis, if it has one. */
  const synth = browserSynth();

  /** Who speaks on this display: it asks the entries of the speech table
   * one after the other. */
  const speaker = new EntrySpeaker({
    service: (request, signal) => api.speakEntry(request, signal),
    sound: blobSound,
    browser:
      synth === null
        ? null
        : (text, language, startMs) => browserSound(text, language, synth, startMs),
  });

  /** How the display makes its sounds. */
  const soundMakers: ViewSoundMakers = {
    tone: toneClip,
    melody: melodyClip,
    speech: (saying) => speaker.clip(saying),
  };

  /** The chosen tone of `event`, then its speech if chosen, to be queued;
   * `null` for nothing. */
  function sound(event: Announcement): QueuedClip<QueuedEvent> | null {
    return eventSound(
      event,
      {
        on: speaks(soundOn, preview, replay),
        speech: connection.status?.speech ?? null,
        say: settings.say,
        tones: settings.tones,
        ownSounds: settings.ownSounds,
        language,
        podium: snapshot?.podium,
        session: snapshot?.kind,
        groups: groups(),
        spokenName,
        t,
      },
      soundMakers,
    );
  }

  // A beep for each step of the countdown and for the start, if this
  // display plays the tones of the start lights; in a pursuit race also
  // for the last 3 s of each shown lane's own countdown and its green.
  // Nothing for the first snapshot: a display that joins while green shows
  // stays silent, and so does one whose connection was lost and is back,
  // which would otherwise play a late start. Tones alike at the same time
  // sound once.
  const startTones = new StartTones();
  $effect(() => {
    if (!connection.connected) startTones.forget();
  });
  // Each snapshot once: what else changes in the meantime plays nothing.
  $effect(() => {
    const shown = snapshot;
    if (!shown) return;
    untrack(() => {
      const tones = startTones.next(shown, lanes);
      if (speaks(soundOn, preview, replay) && settings.tones.includes('start_lights')) {
        for (const each of tones) lightsBeep(each);
      }
    });
  });

  /** The race events of the shown lanes and of the race, newest first: the
   * log a view reads. */
  let log = $state<LogEntry[]>([]);
  let nextEntry = 0;
  const groups = () => snapshot !== null && turnsOf(snapshot) === 'groups';

  connection.onreplayevents = (events) => announce(events);
  connection.onannouncements = (events) => {
    // The race's own while a replay is shown are not its.
    if (replay === null) announce(events);
  };

  function announce(events: Announcement[]) {
    if (!withLanes) return;
    const heard = heardEvents(events, {
      lanes: chosenLanes,
      atMs: snapshot?.elapsed_ms ?? 0,
      nextId: () => nextEntry++,
      text: (event) =>
        announcementText(event, name, t, language, undefined, snapshot?.kind, groups()),
      sound,
    });
    if (heard.anew) speech.clear();
    log = heardLog(log, heard);
    view.announce(heard.heard);
    speech.pushAll(heard.clips);
  }

  /** The window's inner size: the area a view has. */
  let areaWidth = $state(window.innerWidth);
  let areaHeight = $state(window.innerHeight);
  const area = $derived({ width: areaWidth, height: areaHeight });
  /** How the replay shown plays, as a view is told (`ViewApi.replay`). */
  const replayPlay = $derived(
    replay === null ? null : { paused: replay.paused, speed: replay.speed },
  );
  /** What the view shown is given: the frame's state, read when the view
   * reads it. */
  const view = new ViewContext({
    id: () => shownId,
    // Read only while a view is mounted, which it is only with a snapshot.
    snapshot: () => snapshot!,
    status: () => connection.status,
    source: () => viewSource(replay),
    replay: () => replayPlay,
    preview: () => preview,
    connected: () => connection.connected,
    area: () => area,
    lanes: () => lanes,
    canChoose: () => canChoose,
    chooseLanes: () => {
      if (canChoose) pickLanes();
    },
    log: () => log,
    scheme: () => mode,
    language: () => language,
    revision: () => rainLook,
    logo: () => appearance.logo('display', mode),
    trackLogo: () => trackLogo,
    showLogo: () => settings.logo,
    speed: () => settings.speed,
    ghost: () => ghost,
    settings: () => entry.settings,
    options: () => settings.options,
    plugin: () => entry.pluginView?.plugin ?? null,
    t,
    // Chaos for everyone, race control's commands only with its login.
    commands: {
      role: () => role,
      raceControl: () => (commands ? raceCommands : null),
      error: () => connection.error,
      lost: () => lostShown,
      send,
    },
  });
  /** The module of the draft, made once: it follows the draft. */
  const draftModule = layoutDraftModule({
    layout: () => draftEntry!.layoutPackage!.layout,
    files: () => draftEntry!.layoutPackage!.files,
    onmeasure: sendBlocks,
  });
  /** The module of the view shown; for the draft none until it came. */
  const hosted = $derived(
    drafting ? (draftEntry === null ? null : draftModule) : viewModule(entry),
  );
</script>

<svelte:window
  bind:innerWidth={areaWidth}
  bind:innerHeight={areaHeight}
  onkeydown={(event) => {
    armByTouch();
    onkeydown(event);
  }}
  onpointermove={wake}
  onpointerdown={wake}
  onpointerup={armByTouch}
  {ontouchstart}
  ontouchend={(event) => {
    armByTouch();
    ontouchend(event);
  }}
  ontouchcancel={() => (touchStart = null)}
/>

<svelte:head>
  <title>SlotPilot · {labelText(entry.names.title, t, language)}</title>
</svelte:head>

{#snippet raceCommands(locked = false)}
  {#if snapshot}
    <ViewCommands
      {snapshot}
      {devices}
      {recovery}
      error={connection.error}
      {send}
      locked={locked || hold.held}
      folds={foldedCommands(shownId, snapshot, staff)}
      busy={menuOpen}
      onmetrelaps={metreLapsDue ? () => prompt.reopen() : undefined}
      onpositions={positionsOpen ? () => (noting = true) : undefined}
      ondraw={draw ? () => send(draw) : undefined}
      drivers={driversDue ? { waiting, onopen: () => (driversOpen = true) } : null}
      driverChange={changeLanes.length > 0
        ? { due: isChangeDue(changeLanes), onopen: () => (changingDriver = true) }
        : null}
      {t}
    />
  {/if}
{/snippet}

{#if !snapshot || shown.screen === 'message'}
  <p class="view-message">
    {ownResult !== null && connection.refusedReplay
      ? t(`error.${connection.refusedReplay}`)
      : t('connection.lost')}
  </p>
{:else if shown.screen === 'pick'}
  {@const laneCount = snapshot.track.lanes.length}
  <form
    class="picker"
    onsubmit={(event) => {
      event.preventDefault();
      savePicked();
    }}
  >
    <h1>{t('phone.pick')}</h1>
    {#each snapshot.track.lanes as info, lane (lane)}
      <label class="pick" style:--lane-color={info.color}>
        <input
          type="checkbox"
          checked={picked === null || picked.includes(lane)}
          onchange={() => (picked = toggleLane(picked, lane, laneCount))}
        />
        <span class="lane-swatch">{lane + 1}</span>
        {laneLabel(snapshot.track.lanes, lane, t)}
      </label>
    {/each}
    <label class="pick">
      <input
        type="checkbox"
        checked={picked === null}
        onchange={(event) => (picked = event.currentTarget.checked ? null : [])}
      />
      {t('phone.all_lanes')}
    </label>
    <p class="hint">{t('phone.pick_hint')}</p>
    <button class="primary" disabled={picked !== null && picked.length === 0}>
      {t('phone.show')}
    </button>
  </form>
{:else if shown.screen === 'view'}
  {#if hosted}
    <ViewHost module={hosted} {view} {t} />
  {/if}
{:else if shown.screen === 'bracket'}
  <BracketScreen
    {snapshot}
    vintage={entry.resultLook === 'vintage'}
    {trackLogo}
    showLogo={settings.logo}
    footer={commands ? raceCommands : undefined}
    {t}
  />
{:else if shown.screen === 'evening'}
  <EveningScreen
    {snapshot}
    field={connection.status?.field ?? []}
    {trackName}
    vintage={entry.resultLook === 'vintage'}
    {trackLogo}
    showLogo={settings.logo}
    footer={commands ? raceCommands : undefined}
    {t}
  />
{:else if shown.screen === 'day'}
  <ClosedDayScreen
    {api}
    {snapshot}
    field={connection.status?.field ?? []}
    {language}
    staff={commands}
    vintage={entry.resultLook === 'vintage'}
    {trackLogo}
    showLogo={settings.logo}
    footer={commands ? raceCommands : undefined}
    {t}
  />
{:else if shown.screen === 'slideshow' && slide}
  <SlideshowScreen
    {slide}
    {snapshot}
    field={connection.status?.field ?? []}
    {language}
    vintage={entry.resultLook === 'vintage'}
    {trackLogo}
    showLogo={settings.logo}
    {linkOrigin}
    footer={commands ? raceCommands : undefined}
    {t}
  />
{:else if shown.screen === 'no_lanes'}
  <div class="view-message">
    <p>{t('view.no_lanes')}</p>
    {#if canChoose}
      <!-- The view's own button to change lanes is not shown then. -->
      <button class="primary" onclick={pickLanes}>{t('phone.choose_lanes')}</button>
    {/if}
  </div>
{:else if shown.screen === 'result' && (result === 'winner' || result === 'heat')}
  {@const ResultScreen = result === 'winner' ? WinnerScreen : HeatScreen}
  <ResultScreen
    {snapshot}
    lanes={chosenLanes}
    vintage={entry.resultLook === 'vintage'}
    {trackLogo}
    showLogo={settings.logo}
    footer={commands ? raceCommands : undefined}
    {t}
  />
{/if}

{#if rainShown}
  <RainOverlay {raining} theme={rainLook} moves={connection.replayMoves} />
{/if}

{#if shown.overlay}
  <!-- A plugin's view for the phone scrolls: its last lines must come out
       from below. The phone view built in sees to that itself. -->
  {#if entry.shape === 'phone'}
    <div class="below-commands" style:height="{overlayHeight}px"></div>
  {/if}
  <div class="commands-overlay" bind:offsetHeight={overlayHeight}>{@render raceCommands()}</div>
{/if}

{#if replay && !choosing && !preview}
  <p class="replay-notice" role="status" bind:this={noticePanel} bind:offsetHeight={noticeHeight}>
    {replay.paused ? t('replay.notice_paused') : t('replay.notice', { speed: replay.speed })}
  </p>
{/if}

{#if replayBar && replay}
  <div class="replay-overlay" bind:offsetHeight={replayBarHeight}>
    <ReplayBar
      {replay}
      {send}
      {t}
      onstop={replay.scope === 'all' ? () => send({ type: 'replay_stop' }) : null}
    />
  </div>
{/if}

{#if frameLights}
  {@const size = lightsSize(frameLights)}
  <div
    class="start-lights"
    class:big={size === 'large'}
    class:slim={entry.shape === 'phone'}
    bind:this={lightsPanel}
    bind:offsetHeight={lightsHeight}
  >
    <StartLightsPanel lights={frameLights} {t} {size} />
  </div>
{/if}

{#if metreLapsDue && prompt.open && snapshot}
  <MetreLapDialog {snapshot} {send} onlater={() => prompt.later()} {t} />
{/if}

{#if positionsOpen && noting && snapshot?.meeting}
  <PositionsDialog
    {snapshot}
    meeting={snapshot.meeting}
    send={(message) => {
      // One Enter more than the fields need starts no heat.
      hold.hold();
      noting = false;
      send(message);
    }}
    onclose={() => (noting = false)}
    {t}
  />
{/if}

{#if snapshot && !preview && replay === null && can(staff, 'control_race')}
  <StopBehindDialog {snapshot} onstop={() => send({ type: 'pause' })} />
{/if}

{#if driversDue && driversOpen && snapshot}
  <DriversDialog
    {api}
    {connection}
    {snapshot}
    {role}
    onclose={(byKey) => {
      // Nor does one Enter more than closing it needs.
      if (byKey && snapshot.state === 'setup') hold.hold();
      driversOpen = false;
    }}
    onloginchange={refreshLogin}
    {t}
  />
{/if}

{#if changingDriver && changeLanes.length > 0 && snapshot}
  <DriverChangeDialog
    lanes={changeLanes}
    {connection}
    onclose={() => (changingDriver = false)}
    {t}
  />
{/if}

{#if !withLanes}
  <!-- The chaos button and the bracket have no sound settings. -->
{:else if askingSound}
  <div class="sound-prompt">
    <div class="card" role="dialog" aria-labelledby="sound-prompt-text">
      <p id="sound-prompt-text">{t('view.sound_prompt')}</p>
      <div class="actions">
        <button class="primary" onclick={() => setSound(true)}>{t('view.sound_enable')}</button>
        <button onclick={() => setSound(false)}>{t('view.sound_skip')}</button>
      </div>
    </div>
  </div>
{:else if settings.sound && !preview}
  <button
    class="sound-toggle"
    onclick={(event) => {
      releaseFocus(event);
      setSound(!soundOn);
    }}
  >
    {soundOn ? t('view.sound_mute') : t('view.sound_unmute')}
  </button>
{/if}

{#if preview}
  <!-- A preview has no menu. -->
{:else if menuOpen}
  <SideMenu
    {t}
    {me}
    {role}
    current={{ path: window.location.pathname }}
    overlay
    onclose={() => (menuOpen = false)}
    onlogout={logout}
    {language}
    theme={mode}
    onlanguage={(next: Language) => change({ language: next })}
    ontheme={(next: ColorScheme) => change({ mode: next })}
  />
{:else}
  <button
    class="menu-button icon-only"
    class:awake
    aria-controls="menu"
    aria-expanded="false"
    title={t('nav.menu.open')}
    onclick={() => (menuOpen = true)}
  >
    <Menu />
    <span class="visually-hidden">{t('nav.menu.open')}</span>
  </button>
{/if}

{#if offline}
  <p class="offline" style:top="{offlineTop}px" bind:offsetHeight={offlineHeight}>
    {t('connection.lost')}
  </p>
{/if}

{#if lostShown}
  <LostWarning {t} lanes={entry.lanes} />
{/if}

{#if entry.arming && !armed && !preview}
  <ArmScreen {t} onarm={() => arm(true)} />
{/if}

<style>
  .start-lights {
    position: fixed;
    top: 12px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 5;
    pointer-events: none;
  }

  /* On a phone and over the phone view the lights of a pause are smaller,
     and those of a pod side by side (but the five-light start lights' two
     rows), so that they stay beside or above the race clock and do not
     cover it. */
  .start-lights.slim:not(.big) {
    top: 6px;
  }

  .start-lights.slim:not(.big) :global(.lights) {
    --lamp: min(16px, 3vw);
  }

  .start-lights.slim:not(.big) :global(.lights:not(.f1) .pod) {
    flex-direction: row;
  }

  @media (max-width: 560px) {
    .start-lights:not(.big) {
      top: 6px;
    }

    .start-lights:not(.big) :global(.lights) {
      --lamp: min(16px, 3vw);
    }

    .start-lights:not(.big) :global(.lights:not(.f1) .pod) {
      flex-direction: row;
    }
  }

  /* In a low window the lamps of a pause take one row at the edge, so that
     the view keeps its room. */
  @media (max-height: 800px) {
    .start-lights:not(.big) {
      top: 6px;
    }

    .start-lights:not(.big, .slim) :global(.lights) {
      --lamp: min(18px, 3vw);
    }

    .start-lights:not(.big, .slim) :global(.pod) {
      flex-direction: row;
    }
  }

  /* The phone view makes room above its head for the lights of a pause (two
     rows of lamps), across there is room between the title and the clock;
     and beside its title for the menu button while that shows. */
  :global(body:has(.start-lights.slim:not(.big)) .phone:not(.as-block)) {
    padding-top: calc(min(16px, 3vw) * 3.4 + 18px);
  }

  @media (max-height: 500px) and (min-width: 600px) {
    :global(body:has(.start-lights.slim:not(.big)) .phone:not(.as-block)) {
      padding-top: 10px;
    }

    :global(.phone:not(.as-block) > header > div:first-child) {
      max-width: calc(50% - 70px);
    }
  }

  @media (max-width: 640px), (max-height: 500px) {
    :global(
      body:has(.menu-button.awake, .menu-button:focus-visible) .phone:not(.as-block) > header
    ) {
      padding-left: 40px;
    }
  }

  /* And, but on a phone on its side, below the notice of a replay, which
     stands below those lamps. */
  @media (min-height: 501px), (max-width: 599px) {
    :global(#app:has(> .replay-notice) .phone:not(.as-block)) {
      padding-top: var(--room-above, 20px);
    }

    .replay-notice:has(~ .start-lights.slim:not(.big)) {
      top: calc(min(16px, 3vw) * 3.4 + 18px);
    }
  }

  :global(.view-host:has(> .phone)) ~ .below-commands {
    display: none;
  }

  .start-lights.big {
    inset: 0;
    transform: none;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--bg) 55%, transparent);
  }

  /* Over the view and the start lights, which a button calls off.
     `roomBelow` in lib/views/host.ts knows its distance from below. */
  .commands-overlay {
    position: fixed;
    left: 50%;
    bottom: 16px;
    transform: translateX(-50%);
    z-index: 6;
    box-sizing: border-box;
    width: max-content;
    max-width: calc(100vw - 24px);
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: 20px;
    background: color-mix(in srgb, var(--bg) 85%, transparent);
  }

  /* Says that the view shows a replay, readable from afar, over the
     design's header but below the menu. */
  .replay-notice {
    position: fixed;
    left: 50%;
    top: 12px;
    transform: translateX(-50%);
    z-index: 11;
    margin: 0;
    padding: 8px 16px;
    white-space: nowrap;
    border-radius: 999px;
    background: var(--paused-bg);
    color: var(--paused-fg);
    font-family: var(--font-view);
    font-weight: 700;
    font-size: max(16px, 1.6vw);
    pointer-events: none;
  }

  /* The lamps of a pause beside it, not under it. */
  .replay-notice:has(~ .start-lights:not(.big, .slim)) {
    left: calc(50% + 6px);
    transform: none;
  }

  .replay-notice ~ .start-lights:not(.big, .slim) {
    left: calc(50% - 6px);
    transform: translateX(-100%);
  }

  /* As race control's buttons, over everything but the menu. `roomBelow`
     in lib/views/host.ts knows its distance from below. */
  .replay-overlay {
    position: fixed;
    left: 50%;
    bottom: 16px;
    transform: translateX(-50%);
    z-index: 11;
    box-sizing: border-box;
    width: min(1040px, calc(100vw - 24px));
    padding: 12px 16px;
    border: 1px solid var(--border);
    border-radius: 20px;
    background: color-mix(in srgb, var(--bg) 90%, transparent);
  }

  .sound-prompt {
    position: fixed;
    inset: 0;
    display: grid;
    place-items: center;
    padding: 24px;
    background: color-mix(in srgb, var(--bg) 70%, transparent);
    z-index: 10;
  }

  .sound-prompt .card {
    max-width: 480px;
    padding: 24px 28px;
    border-radius: 16px;
    border: 1px solid var(--border);
    background: var(--surface);
    font-family: var(--font-view);
    font-size: 20px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .sound-prompt p {
    margin: 0;
  }

  .sound-prompt .actions {
    display: flex;
    gap: 12px;
    flex-wrap: wrap;
  }

  .picker {
    box-sizing: border-box;
    max-width: 480px;
    margin: 0 auto;
    padding: 24px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    font-family: var(--font-view);
  }

  .picker h1 {
    margin: 0 0 8px;
    font-size: 24px;
  }

  .pick {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 14px 16px;
    border-radius: 12px;
    background: var(--surface);
    font-size: 18px;
    font-weight: 600;
  }

  .pick input {
    flex: none;
    width: 22px;
    height: 22px;
  }

  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 14px;
  }

  .picker .primary {
    height: 52px;
    font-size: 17px;
    font-weight: 700;
  }

  /* In a low window two lanes stand beside each other. */
  @media (max-height: 700px) and (min-width: 600px) {
    .picker {
      display: grid;
      grid-template-columns: repeat(2, minmax(0, 1fr));
      max-width: 960px;
    }

    .picker > :not(.pick) {
      grid-column: 1 / -1;
    }
  }

  @media (max-height: 500px) and (min-width: 600px) {
    .picker {
      gap: 6px 12px;
      padding: 10px 16px;
    }

    .picker h1 {
      margin: 0;
      font-size: 20px;
    }

    .pick {
      padding: 8px 14px;
      font-size: 16px;
    }

    .picker .primary {
      height: 44px;
    }
  }

  .sound-toggle {
    position: fixed;
    right: 12px;
    bottom: 12px;
    opacity: 0.35;
    font-size: 13px;
    z-index: 5;
  }

  .sound-toggle:hover,
  .sound-toggle:focus-visible {
    opacity: 1;
  }

  .menu-button {
    position: fixed;
    left: 12px;
    top: 12px;
    z-index: 15;
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.3s;
  }

  .menu-button.awake,
  .menu-button:focus-visible {
    opacity: 0.85;
    pointer-events: auto;
  }

  /* Over everything a view may cover itself with (winner screen, start
     lights, the question about the sound), but the menu. */
  .offline {
    position: fixed;
    left: 50%;
    transform: translateX(-50%);
    z-index: 12;
    box-sizing: border-box;
    width: max-content;
    max-width: calc(100vw - 24px);
    text-align: center;
    margin: 0;
    padding: 10px 18px;
    border-radius: 10px;
    background: var(--paused-bg);
    color: var(--paused-fg);
    font-family: var(--font-view);
    font-weight: 600;
    /* Readable from afar on a big screen. */
    font-size: max(16px, 1.5vw);
  }
</style>
