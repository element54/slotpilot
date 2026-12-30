// The interface SlotPilot gives the code of plugins: version 1 (`view.api`).
// Features added since (`view.has(name)`, a manifest's `features`): none yet.
//
// Made by SlotPilot from its own code; do not edit. Every SlotPilot serves
// the file of its version at /slotpilot-plugin.d.ts. An addition to the
// interface keeps the version and adds to this file; only a change that
// breaks plugins raises it.
//
// The views and blocks of a plugin run in the browser. Their modules are
// JavaScript; an editor that knows TypeScript checks them against this
// file with `// @ts-check` and JSDoc, e.g. in a folder whose
// `jsconfig.json` maps the name `slotpilot-plugin` to this file:
//
//   /** @import { ViewApi, ViewHandle } from 'slotpilot-plugin' */
//   /** @param {HTMLElement} target @param {ViewApi} view @returns {ViewHandle} */
//   export function mount(target, view) { … }
//
// See the plugin format in SlotPilot's handbook, and the example plugins
// in its repository (examples/plugins/).

// The interface of views and blocks.

/**
 * A view as a module: what a built-in view is through its adapter and what
 * a package's view will export.
 *
 * The frame mounts a view only once it has a snapshot, and unmounts it when
 * one of its own screens covers it or another view is chosen; it may mount
 * it again at any time. Should `mount` or `unmount` throw, the frame
 * catches it, writes it to the console and shows that the view cannot be
 * shown in its place; the frame itself goes on, and the next mount is
 * tried after a failed unmount all the same.
 */
export interface ViewModule {
  /** Shows the view in `target`, which the frame owns; the frame may
   * unmount and mount it again at any time (another view, a screen
   * covering it). */
  mount(target: HTMLElement, view: ViewApi): ViewHandle;
}

/** A mounted view. `unmount` takes away all it added to its target and
 * ends what it started: timers, and the listeners it gave `subscribe`
 * and `onAnnouncement`, by the functions these returned. */
export interface ViewHandle {
  unmount(): void;
}

/** What a view is given. Every field reads the frame's state now; a view
 * with Svelte reads it in its template, any other one hears of changes
 * through `subscribe`. */
export interface ViewApi {
  /** The version of the interface (`VIEW_API`), the `api` a plugin's
   * manifest names: it rises only with a change that breaks views; what
   * is added since is asked for with `has`. */
  readonly api: number;
  /** Always the canonical id, also when the link named an older one. */
  readonly id: ViewId;
  /** The race as it stands, or the replay's moment; never `null` while
   * mounted. */
  readonly snapshot: Snapshot;
  readonly status: Status | null;
  readonly source: ViewSource;
  /** How the replay plays; `null` for the race (`source` `live`). */
  readonly replay: ViewReplay | null;
  /** A preview in a frame: the view acts on nothing. */
  readonly preview: boolean;
  /** Whether the connection to the service stands. */
  readonly connected: boolean;
  /** The area the view has, in CSS pixels; today the window's inner size. */
  readonly area: ViewArea;
  readonly lanes: ViewLanes;
  /** The race events of the shown lanes and of the race that have a text,
   * newest first (at most 12). The single source of truth of what a log
   * shows: it empties when a race starts anew, a replay begins or ends, or
   * a replay jumps. Only for views that show lanes; otherwise always
   * empty. */
  readonly log: readonly ViewLogEntry[];
  /** Calls `listener` with every race event of the shown lanes and of the
   * race, with its text or `null`, as they come; only for views that show
   * lanes. Returns the function that stops it. */
  onAnnouncement(listener: (announcement: ViewAnnouncement) => void): () => void;
  readonly look: ViewLook;
  readonly speed: SpeedMode;
  /** The ghost to drive against; only for views with a ghost, else `null`. */
  readonly ghost: GhostSetup | null;
  /** The view's own settings, by the description of its entry: each valid
   * value given, else its default. */
  readonly options: Readonly<FormValues>;
  /** The plugin the view is of: its id, version and settings; `null` for
   * a view built in. */
  readonly plugin: ViewPlugin | null;
  readonly format: ViewFormat;
  /** Whether the interface has the addition `feature` (`VIEW_FEATURES`). */
  has(feature: string): boolean;
  /** Calls `listener` after any change of the fields above; for views
   * without Svelte. Returns the function that stops it. */
  subscribe(listener: () => void): () => void;
}

/** The id of a view: a built-in's, later a package's. */
export type ViewId = string;

/** Where the data comes from: the race, a replay of a saved run, or the
 * sample race of a preview. */
export type ViewSource = 'live' | 'replay' | 'sample';

/** How a replay plays (`source` `replay` or `sample`). */
export interface ViewReplay {
  readonly paused: boolean;
  /** How many times as fast as the race it plays: 1, 2, 4, …. */
  readonly speed: number;
}

/** The area a view has, in CSS pixels. */
export interface ViewArea {
  readonly width: number;
  readonly height: number;
}

/** The lanes a view shows. */
export interface ViewLanes {
  /** Counted from 0. */
  readonly shown: readonly number[];
  /** Whether the frame lets the driver choose other lanes. */
  readonly canChoose: boolean;
  /** Opens the frame's lane choice. */
  choose(): void;
}

/** A shown race event; the frame's log entry as it is (no copy). */
export interface ViewLogEntry {
  id: number;
  /** The race clock when the event came. */
  at_ms: number;
  text: string;
}

/** A race event of the shown lanes or of the whole race, as it came, with
 * the text a log shows for it (`null`: none) and the race clock then. */
export interface ViewAnnouncement {
  event: Announcement;
  text: string | null;
  at_ms: number;
}

/** The look the view is shown in. */
export interface ViewLook {
  readonly scheme: 'light' | 'dark';
  readonly language: Language;
  /** Changes with the colour scheme, the theme and a preview's theme: when
   * it changes, what was read with `value` may have changed too. */
  readonly revision: string;
  /** A public design value (its name without `--`) as computed now;
   * `null` for an internal or unknown one, or one without a value. */
  value(name: string): string | null;
  /** The theme's logo; `null`: SlotPilot's. */
  readonly logo: string | null;
  /** The track's logo; `null`: it has none, or the display hides it. */
  readonly trackLogo: string | null;
  /** The one logo the views built in show: the track's, else the theme's,
   * else SlotPilot's for the colour scheme (an address in every case);
   * `null`: the display hides it. Should it not load, try the theme's
   * (`logo`), then SlotPilot's. */
  readonly shownLogo: string | null;
}

/** Times and names written as SlotPilot's own views write them, in the
 * display's language. */
export interface ViewFormat {
  /** A lap time: `4.000` below a minute, `1:04.321` from a minute; `–`
   * for none. */
  lapTime(ms: number | null): string;
  /** The race clock: `02:21.4`, or `1:02:21.4` from an hour. */
  raceClock(ms: number): string;
  /** What a view calls a lane (counted from 0): its driver, else the
   * lane's name in the track profile, else its number (`Lane 2`). */
  laneName(lane: number): string;
}

/** The plugin a view or block is of. */
export interface ViewPlugin {
  /** Its id, `<package>/<plugin>` (`lap-board/board`). */
  readonly id: string;
  /** Its package's version. */
  readonly version: string;
  /** The values of the plugin's settings an administrator gave, else
   * their defaults, by key; a setting with neither is left out. */
  readonly settings: Readonly<Record<string, string | number | boolean>>;
}

/** A text for people: one for every language, or one per language code
 * (`{de, en, …}`), shown in the UI's language, else in English, else in
 * any. */
export type Text = string | { [language: string]: string };

/**
 * A block as a module, as a view is one (`ViewModule`): `mount` shows it
 * in `target`, the element of its field, which the frame owns, and may be
 * called again after `unmount` at any time (another layout, another
 * variant of it, a screen covering it). The frame catches what `mount` and
 * `unmount` throw; the field then stays empty.
 */
export interface BlockModule {
  mount(target: HTMLElement, block: BlockApi): ViewHandle;
}

/** What a block is given: the view's interface, with what belongs to its
 * field in place of the view's. */
export interface BlockApi extends ViewApi {
  /** The area of the block's field, in CSS pixels. */
  readonly area: ViewArea;
  /** The CSS pixels of one design pixel of the layout's variant: the
   * layout is drawn for a size of reference and scaled to the screen. The
   * field's element has it too, as the custom property `--v` (in `px`). */
  readonly unit: number;
  /** The block's own settings in the layout, by the description of its
   * entry: each valid value given, else its default. */
  readonly options: Readonly<FormValues>;
  /** The plugin the block is of: its id, version and settings; `null` for
   * a block built in, also in a view of a plugin. */
  readonly plugin: ViewPlugin | null;
  /** What the service part of the block's own plugin published last;
   * `null` for none, and always for a block built in. */
  readonly pluginData: unknown;
}

/**
 * The type of a block, by which a layout names it: a block built in by a
 * plain name (`clock`, `lane-cards`), a plugin's by its package's id and a
 * name, apart by a dot (`club.wind`). The forms are in blockEntries.ts.
 */
export type BlockType = string;

export type SpeedMode = 'off' | 'real' | 'scale';

/** What a view needs for its ghost: the reference chosen and the saved
 * laps of the track (`null` until loaded, or if they cannot be). */
export interface GhostSetup {
  source: GhostSource;
  laps: GhostLaps | null;
}

export type FormValues = Record<string, FieldValue>;

export type Language = 'de' | 'en';

export type GhostSource = 'run' | 'track' | 'record';

export type FieldValue = KindValues[FieldKind];

/** What a field of each kind holds while it is edited. */
export interface KindValues {
  text: string;
  number: number | null;
  choice: string;
  color: string;
  font: FontValue | null;
  image: FileValue;
  secret: string;
  switch: boolean;
}

export type FieldKind =
  'number' | 'text' | 'choice' | 'color' | 'font' | 'image' | 'secret' | 'switch';

/** A font: a bundled or generic family (`file` null), or an own family
 * with its file. */
export interface FontValue {
  family: string;
  file: FileValue | null;
}

/** A file a field holds: the stored one (its address, `null` without one)
 * and what is to happen to it once the form is saved. */
export interface FileValue {
  saved: string | null;
  change: ImageChange;
}

export type ImageChange =
  { kind: 'keep' } | { kind: 'new'; image: Blob; url: string } | { kind: 'remove' };

// The race data, as the service sends it (its OpenAPI description).

/**
 * @description An event in a race worth announcing. `lane` counts from 0; times are
 *     milliseconds.
 */
export type Announcement =
  | {
      aborted: boolean;
      /** @enum {string} */
      kind: 'false_start';
      lane: number;
    }
  | {
      /** @enum {string} */
      kind: 'false_start_restart';
    }
  | {
      /** @enum {string} */
      kind: 'race_started';
    }
  | {
      /** @enum {string} */
      kind: 'race_restarted';
    }
  | {
      /** @enum {string} */
      kind: 'to_start_positions';
    }
  | {
      /** @enum {string} */
      kind: 'chaos_called';
      lane: number | null;
      /**
       * @description Every lane of a button that several lanes share, in order;
       *     `lane` is the first of them. Missing for one of a single lane
       *     or of none.
       */
      lanes?: number[];
      /**
       * @description The standings rows of who drives on the lanes, in the same
       *     order; missing where each is the lane, which is always so but
       *     in a qualifying one at a time.
       */
      rows?: number[];
    }
  | {
      /** @enum {string} */
      kind: 'connection_lost';
    }
  | {
      /** @enum {string} */
      kind: 'start_refused';
      reason: StartRefusal;
    }
  | {
      /** @enum {string} */
      kind: 'all_ready';
    }
  | {
      /** @enum {string} */
      kind: 'race_paused';
    }
  | {
      /** @enum {string} */
      kind: 'race_resumed';
    }
  | {
      /** @enum {string} */
      kind: 'race_discarded';
    }
  | {
      /** @enum {string} */
      kind: 'time_up';
    }
  | {
      /** @enum {string} */
      kind: 'race_over';
      winner: number | null;
    }
  | {
      heat: number;
      /** @enum {string} */
      kind: 'heat_over';
    }
  | {
      heat: number;
      /** @enum {string} */
      kind: 'heat_discarded';
    }
  | {
      /** @enum {string} */
      kind: 'meeting_over';
      winner: DriverRef | null;
    }
  | {
      /** @enum {string} */
      kind: 'lap_completed';
      lane: number;
      lap: number;
      /** Format: int64 */
      time_ms: number;
    }
  | {
      /** @enum {string} */
      kind: 'personal_best';
      lane: number;
      /** Format: int64 */
      time_ms: number;
    }
  | {
      /** @enum {string} */
      kind: 'fastest_lap';
      lane: number;
      /** Format: int64 */
      time_ms: number;
    }
  | {
      /** @enum {string} */
      kind: 'track_record';
      lane: number;
      /** Format: int64 */
      time_ms: number;
    }
  | {
      /** @enum {string} */
      kind: 'top_speed';
      lane: number;
      /**
       * Format: int32
       * @description The scale of the car (the race profile's, else the car's), to
       *     scale the speed up; `None` if unknown.
       */
      scale: number | null;
      /** Format: int32 */
      speed_mm_s: number;
    }
  | {
      /** @enum {string} */
      kind: 'pit_stop';
      lane: number;
      /** Format: int64 */
      stood_ms: number;
    }
  | {
      driver: DriverRef;
      /** @enum {string} */
      kind: 'driver_change';
      lane: number;
    }
  | {
      driver: DriverRef;
      /** @enum {string} */
      kind: 'driver_change_due';
      lane: number;
      team: TeamRef;
    }
  | {
      driver: DriverRef | null;
      /** @enum {string} */
      kind: 'driver_change_rule';
      lane: number;
      rule: ChangeRule;
    }
  | {
      driver: DriverRef;
      /** Format: int64 */
      in_s: number;
      /** @enum {string} */
      kind: 'driver_change_soon';
      lane: number;
      team: TeamRef;
    }
  | {
      /** @enum {string} */
      kind: 'lead_change';
      lane: number;
    }
  | {
      /** @enum {string} */
      kind: 'final_lap';
      lane: number;
    }
  | {
      /** @enum {string} */
      kind: 'finished';
      lane: number;
      position: number;
    }
  | {
      /** @enum {string} */
      kind: 'fuel_low';
      lane: number;
      /** Format: int32 */
      percent: number;
    }
  | {
      /** @enum {string} */
      kind: 'fuel_empty';
      lane: number;
    }
  | {
      /** @enum {string} */
      kind: 'tires_low';
      lane: number;
      /** Format: int32 */
      percent: number;
    }
  | {
      /** @enum {string} */
      kind: 'tires_worn';
      lane: number;
    }
  | {
      /** @enum {string} */
      kind: 'tires_changed';
      lane: number;
      rain: boolean;
    }
  | {
      /** Format: int64 */
      in_ms: number;
      /** @enum {string} */
      kind: 'rain_coming';
    }
  | {
      /** Format: int64 */
      in_ms: number;
      /** @enum {string} */
      kind: 'rain_ending';
    }
  | {
      /** @enum {string} */
      kind: 'rain_started';
    }
  | {
      /** @enum {string} */
      kind: 'rain_stopped';
    }
  | {
      /** @enum {string} */
      kind: 'knockout_warning';
      lane: number;
    }
  | {
      /** @enum {string} */
      kind: 'knocked_out';
      lane: number;
    }
  | {
      /** @enum {string} */
      kind: 'penalty';
      lane: number;
      penalty: Penalty;
    }
  | {
      /** @enum {string} */
      kind: 'stop_and_go_served';
      lane: number;
    }
  | {
      /** @enum {string} */
      kind: 'qualifying_run_over';
      lane: number;
      position: number;
    }
  | {
      group: number;
      /** @enum {string} */
      kind: 'qualifying_group_over';
      leader: DriverRef | null;
    }
  | {
      /** @enum {string} */
      kind: 'best_start';
      lane: number;
      /** Format: int32 */
      reaction_ms: number;
    }
  | {
      /** @enum {string} */
      kind: 'lane_go';
      lane: number;
    };

/** @description The theme chosen per area, as the status tells every page. */
export type AppearanceNotice = {
  /**
   * @description The id of the theme chosen for the race views and what covers
   *     them; `null`: the standard. As chosen: whether the theme is there
   *     and usable, `GET /api/appearance` says.
   */
  display: string | null;
  /**
   * @description The id of the theme chosen for every other page; `null`: the
   *     standard.
   */
  interface: string | null;
  /**
   * Format: int64
   * @description Changes whenever the look changes through the service: a theme
   *     chosen, uploaded, changed or deleted, a backup restored. It starts
   *     anew at each start of the service, so compare it for being
   *     different, not larger.
   */
  revision: number;
};

/**
 * @description What race control is told about automatic backups.
 * @enum {string}
 */
export type BackupNotice = 'failed' | 'outdated';

/** @description A tournament bracket as it stands. */
export type Bracket = {
  /**
   * @description Every duel, round by round from the top of the bracket, the match
   *     for third place last.
   */
  duels: BracketDuel[];
  /** @description How many rounds it has, the final's included. */
  rounds: number;
  /**
   * @description The track lane (counting from 0) the bracket leaves unused, with an
   *     odd number of lanes: the last. Without power while the bracket is
   *     under way, if it has a relay of its own.
   */
  unused_lane: number | null;
  /**
   * @description Whether the unused lane is switched off while the bracket is under
   *     way: it has a relay of its own.
   */
  unused_lane_off: boolean;
};

/** @description A duel of a tournament bracket. */
export type BracketDuel = {
  /**
   * @description The heats (indices into `heats`) of its two runs, once planned;
   *     empty for a duel won without a race.
   */
  heats: number[];
  /** @description Counting from 0; the last round is the final's. */
  round: number;
  /**
   * @description Both sides; the first begins its first run on the first lane of
   *     the duel's pair.
   */
  sides: BracketDuelSide[];
  /** @description The match for third place. */
  third_place: boolean;
  /** @description Which of `sides` won, once decided. */
  winner: number | null;
};

/** @description Who is on one side of a duel. */
export type BracketDuelSide =
  | {
      /** @description Disqualified in a run, which loses the duel. */
      disqualified: boolean;
      /** Format: int64 */
      driver: number;
      /** @enum {string} */
      kind: 'entrant';
      /** @description Laps of both runs added up, but a run disqualified in. */
      laps: number;
      /** @description Counting from 1. */
      seed: number;
      /**
       * Format: int64
       * @description The race clocks of the last laps of both runs added up, in ms.
       */
      time_ms: number;
    }
  | {
      /** @enum {string} */
      kind: 'bye';
    }
  | {
      /** @enum {string} */
      kind: 'open';
    };

/** @description A car as race views show it. */
export type CarRef = {
  /** Format: int64 */
  id: number;
  name: string;
  /**
   * @description Where the car's image is served, with a version so browsers reload
   *     a new one; `None` without an image.
   */
  photo: string | null;
  /**
   * Format: int32
   * @description The car's own scale as the denominator of 1:n, if it has one.
   */
  scale: number | null;
};

/**
 * @description A rule of driver changes in the race profile.
 * @enum {string}
 */
export type ChangeRule = 'min_changes' | 'max_stint' | 'min_share';

/**
 * @description Fuel or tire wear by driving style: what the last lap used and how
 *     long it lasts at the pace of the last laps.
 */
export type Consumption = {
  /**
   * Format: int32
   * @description About how many more laps the fuel lasts (the lap that empties the
   *     tank included), or the tires are driven on before they are worn,
   *     at the average of the last laps without a pit stop or a pause.
   */
  laps_left: number;
  /**
   * Format: int32
   * @description What the last lap used, in tenths of a percent of a full tank (of
   *     new tires).
   */
  last_lap_permille: number;
  /** @description The last lap against the normal amount. */
  thirst: Thirst;
};

/** @description What a connected Carrera Control Unit reports of itself. */
export type ControlUnit = {
  /** @description Its firmware version as it gives it, e.g. `5337` (3.37). */
  firmware: string;
  /** @description Where its fuel mode switch stands. */
  fuel_mode: FuelMode;
  /**
   * Format: int32
   * @description Its start lights, 0 to 9: 0 the cars drive, 1 every car stopped
   *     with all reds on (also a pause), 2 to 6 the countdown with 1 to 5
   *     reds, 7 lights out, 8 and 9 a false start.
   */
  lights: number;
  /**
   * @description Whether a pit lane adapter is connected, which reports the cars'
   *     fuel and their stops in the pit lane.
   */
  pit_lane: boolean;
};

/**
 * @description How a run on a Carrera Control Unit keeps its fuel: taken from the
 *     Control Unit's fuel mode switch and pit lane adapter when it begins.
 */
export type ControlUnitRun = {
  /**
   * @description The switch or the adapter changed during the run under way, which
   *     keeps how it began until it ends.
   */
  changed: boolean;
  /**
   * @description Where the fuel comes from: `control_unit` (its switch on ON or
   *     REAL; the race profile's fuel is off) or `race_profile` (on OFF).
   */
  fuel: FuelSource;
  /**
   * @description Whether the cars stop in the Control Unit's pit lane (its adapter
   *     connected), which counts their pit stops and is where they refuel.
   */
  pit_lane: boolean;
};

/** @enum {string} */
export type ControllerError =
  | 'port'
  | 'not_found'
  | 'several_boxes'
  | 'access'
  | 'io'
  | 'no_answer'
  | 'unknown_board'
  | 'wiring'
  | 'lost'
  | 'unreachable'
  | 'not_announced'
  | 'wrong_device'
  | 'bluetooth_unavailable'
  | 'not_paired'
  | 'not_in_range'
  | 'old_firmware'
  | 'gpio_missing'
  | 'gpio_access'
  | 'gpio_in_use';

/**
 * @description What kind of controller it is, named as a track profile's device names
 *     it in its connection's `kind`.
 * @enum {string}
 */
export type ControllerKind =
  | 'simulator'
  | 'cockpitxp_arduino_due'
  | 'cockpitxp_usb_box'
  | 'osrp_serial'
  | 'osrp_tcp'
  | 'osrp_ble'
  | 'rpi_gpio'
  | 'adalight'
  | 'carrera_cu_serial'
  | 'carrera_cu_ble'
  | 'bepfe';

/**
 * @description A correction of a lane's laps; laps count from 1 as the corrected laps
 *     stand, times in milliseconds.
 */
export type Correction =
  | {
      /** @enum {string} */
      kind: 'split_lap';
      lap: number;
    }
  | {
      /** @enum {string} */
      kind: 'remove_lap';
      lap: number;
    }
  | {
      /** @enum {string} */
      kind: 'set_lap_time';
      lap: number;
      /** Format: int64 */
      time_ms: number;
    }
  | {
      /** @enum {string} */
      kind: 'adjust_laps';
      /** Format: int64 */
      laps: number;
    };

/** @description A correction made in the run under way or just over. */
export type CorrectionEntry = {
  correction: Correction;
  /**
   * @description The heat, counting from 0, in a race in heats, or the run in a
   *     qualifying whose drivers take turns (`qualifying.plan`).
   */
  heat: number | null;
  id: number;
  /**
   * @description The standings row it is for: the lane, in qualifying the
   *     participant.
   */
  lane: number;
  /** @description Taken back; it has no effect. */
  revoked: boolean;
};

/**
 * @description How a device's clock is matched to the main device's, whose clock
 *     times the race.
 * @enum {string}
 */
export type DeviceClock = 'main' | 'synced' | 'syncing' | 'unsynced' | 'none';

/**
 * @description A device of the chosen track profile and how the connection to it
 *     stands.
 */
export type DeviceDto = {
  /**
   * Format: int32
   * @description How closely its times are put on the main device's clock, in ms
   *     (plus or minus), once its clock is matched: its own error and the
   *     main device's added; `None` for the main device and for a device
   *     whose clock is not matched.
   */
  accuracy_ms: number | null;
  /**
   * @description The network address of a device on the network: the one the track
   *     profile names, or the one found once connected.
   */
  address: string | null;
  /**
   * Format: int32
   * @description The box number of a USB box: the one the track profile names, or
   *     the one found once connected.
   */
  box_number: number | null;
  /** @description How its clock is matched to the main device's. */
  clock: DeviceClock;
  control_unit: ControlUnit | null;
  /** @description The system's own words about the failure, for finding the cause. */
  detail: string | null;
  error: ControllerError | null;
  found_config: FoundConfig | null;
  /** @description The id the track profile gives it. */
  id: DeviceId;
  interruption: Interruption | null;
  kind: ControllerKind;
  /** @description Whether it is the main device, whose clock times the race. */
  main: boolean;
  /** @description As the track profile names it. */
  name: string;
  /**
   * @description What its failure during a race does; without effect on the main
   *     device, whose failure always pauses the race.
   */
  on_failure: OnFailure;
  /** @description The serial port of a controller that has one. */
  port: string | null;
  /**
   * @description Whether the track has power past the device's relays, so that
   *     neither a pause nor chaos can stop the cars: a
   *     Bepfe-Impulselektronik whose bridge is on. Known only while it is
   *     connected. Missing: false.
   */
  power_bypassed?: boolean;
  /**
   * @description The start lights the track profile gives it, in its order, each
   *     with its type and the lamps wired; empty if it has none. A light
   *     shows only the start modes of its type, and green for race control
   *     and a Le Mans start, and only with the lamps they need wired.
   */
  start_lights: DeviceStartLight[];
  state: DeviceState;
  /**
   * @description Whether it has timing inputs (start/finish, refuel, timing point or
   *     speed trap sensors), whose times depend on its clock.
   */
  timing_inputs: boolean;
  /** @description The uid of a device the track profile names by it. */
  uid: string | null;
};

/** @description The id of a device of a track profile: 1 to 32 characters, lower-case letters, digits, '-' and '_', starting with a letter or digit. */
export type DeviceId = string;

/** @description A start light the track profile gives a device. */
export type DeviceStartLight = {
  /**
   * @description The lamps it has wired (outputs, or LEDs with cells), in the order
   *     `red_1` to `red_5`, `green`, `yellow`, `amber_1` to `amber_3`; a
   *     lamp of its type that is missing is not wired, so it cannot show
   *     what needs it.
   */
  lamps: Lamp[];
  /** @description Its type, which decides the start modes it may show. */
  type: LightType;
};

/**
 * @description How the connection to a device stands.
 * @enum {string}
 */
export type DeviceState = 'connecting' | 'connected' | 'failed' | 'testing' | 'updating';

/** @description A driver as race views show them. */
export type DriverRef = {
  /**
   * Format: int32
   * @description The year of birth, only where another driver of the run has the
   *     same name, to tell them apart; missing otherwise. The full date is
   *     for race control alone and in no message.
   */
  birth_year?: number;
  first_name: string;
  /** Format: int64 */
  id: number;
  last_name: string | null;
  /**
   * @description Where the winner melody is served, versioned as the photo; `None`
   *     without one.
   */
  melody: string | null;
  /** @description The name on one line: "First Last". */
  name: string;
  /**
   * @description Where the photo is served, with a version so browsers reload a new
   *     one; `None` without a photo.
   */
  photo: string | null;
  /** @description Three characters, for narrow views. */
  short_name: string;
  /**
   * @description What announcements call the driver; `None`: the first name. They
   *     never say the last name.
   */
  spoken_name: string | null;
};

/** @description A driver with their car. */
export type Entrant = {
  car: CarRef | null;
  /**
   * @description The driver, or the one of a team who starts each heat; entrants go
   *     by this driver's id.
   */
  driver: DriverRef;
  /** @description Every driver of a team, the starter first; empty for one driver. */
  drivers: DriverRef[];
  team: TeamRef | null;
};

/**
 * @description Why a race evening may not count as planned.
 * @enum {string}
 */
export type EveningProblem =
  'unknown_race_profile' | 'wrong_entrants' | 'series_closed' | 'not_assigned';

/**
 * @description Where a section of an evening stands.
 * @enum {string}
 */
export type EveningSectionStatus = 'pending' | 'done' | 'skipped';

/**
 * @description Where an evening stands as a whole.
 * @enum {string}
 */
export type EveningStatus = 'planned' | 'cancelled' | 'under_way' | 'done';

/**
 * @description Someone in the field, the one list of drivers for every kind of run,
 *     with their lane.
 */
export type FieldEntry = Entrant & {
  /**
   * @description The lane of the chosen track (counting from 0) they have in every
   *     run but a race in heats, which seats everyone in turn; `null`: they
   *     wait without one.
   */
  lane: number | null;
};

/**
 * @description A configuration an OSRP device held that was not the one the track
 *     profile gives it.
 * @enum {string}
 */
export type FoundConfig = 'foreign' | 'other_wiring';

/** @description A tank as the race views show it. */
export type Fuel = {
  /** @description By driving style, once a lap was driven; missing otherwise. */
  consumption?: Consumption;
  empty: boolean;
  /**
   * Format: int32
   * @description How many more laps count with this fuel, the lap that empties the
   *     tank included; by driving style an estimate from the last laps.
   */
  laps_left: number;
  /** @description At or below the race profile's low level, but not empty. */
  low: boolean;
  /**
   * Format: int32
   * @description The race profile's low level, in whole percent.
   */
  low_level: number;
  /**
   * Format: int32
   * @description Percent of a full tank, rounded up: 0 only when empty.
   */
  percent: number;
  /** @description Fuel is flowing in right now. */
  refuelling: boolean;
};

/**
 * @description Where a Carrera Control Unit's fuel mode switch stands.
 * @enum {string}
 */
export type FuelMode = 'off' | 'on' | 'real';

/**
 * @description Where the fuel of a run comes from.
 * @enum {string}
 */
export type FuelSource = 'control_unit' | 'race_profile';

export type Gap =
  | {
      /** @enum {string} */
      kind: 'laps';
      laps: number;
    }
  | {
      /** @enum {string} */
      kind: 'time';
      /** Format: int64 */
      ms: number;
    };

/**
 * @description A saved lap to drive against, as the race views' ghost does: its time
 *     and, where timing points timed it, its sector times.
 */
export type GhostLap = {
  driver: ResultDriver | null;
  /**
   * @description The lap of the run it was, counting from 1; `null` if not known, as
   *     of a best lap that a result taken over from another race program
   *     names without its lap times.
   */
  lap: number | null;
  /**
   * Format: int64
   * @description The id of the saved result it is part of.
   */
  result: number;
  /**
   * @description The lap's sector times in ms by sector (sector 1 first, the last
   *     ending at start/finish); `null` for a sector not timed. Empty
   *     when none was timed or the lap's time was corrected since.
   */
  sectors_ms: (number | null)[];
  /**
   * Format: int64
   * @description The lap time in ms, as corrected.
   */
  time_ms: number;
};

/**
 * @description The laps to drive against on one track profile, as the records count
 *     them.
 */
export type GhostLaps = {
  /** @description The best lap of each driver, fastest first. */
  drivers: GhostLap[];
  record: GhostLap | null;
};

export type Heat = {
  /** @description Whether the heat has been driven. */
  driven: boolean;
  round: Round;
  /** @description Who drives on which lane; lanes left empty have no seat. */
  seats: Seat[];
};

/** @description A break of the connection to a device that the service is bridging. */
export type Interruption = {
  /**
   * @description Whether the device keeps the passes meanwhile with their times, so
   *     that they are added once it is back. `false` for a device that does
   *     not, that has no timing inputs or whose clock is not matched.
   */
  passes_follow: boolean;
};

/** @description When a driver went out of a knock-out race. */
export type KnockedOut = {
  /**
   * Format: int64
   * @description The race clock then, in ms.
   */
  at_ms: number;
  /** @description The laps the driver had then, without those taken off. */
  lap: number;
};

/** @description Where a knock-out race stands. */
export type Knockout = {
  /**
   * @description How long each section lasts: laps of the leader, or racing time
   *     in ms (pauses never count).
   */
  every: Mode;
  /**
   * Format: int64
   * @description With sections by time: the racing time until the next knock-out,
   *     in ms; else `null`.
   */
  in_ms: number | null;
  /**
   * @description With sections by laps: the laps the leader still has to complete
   *     until the next knock-out; else `null`.
   */
  laps_left: number | null;
  /** @description The drivers still in. */
  remaining: number;
  /** @description The section under way, counting from 1. */
  section: number;
};

/**
 * @description A lamp of a start light by its place: `red_1` to `red_5` (the one red
 *     of a traffic light or a drag tree is `red_1`), `green`, `yellow` and a
 *     drag tree's ambers `amber_1` to `amber_3`, from the top. The status
 *     lists a light's wired lamps with it; the lamp test lights one alone.
 * @enum {string}
 */
export type Lamp =
  | 'red_1'
  | 'red_2'
  | 'red_3'
  | 'red_4'
  | 'red_5'
  | 'green'
  | 'yellow'
  | 'amber_1'
  | 'amber_2'
  | 'amber_3';

export type Lane = {
  car: CarRef | null;
  /** @description `#rrggbb`. */
  color: string;
  driver: DriverRef | null;
  /**
   * @description In the replay of a result brought by a data import: whether the
   *     driver on the lane is not known. Race views then show the team, if
   *     one drove, else that the driver is unknown, not the lane's name.
   *     Missing otherwise.
   */
  driver_unknown?: boolean;
  /**
   * @description Every driver of the team, in the order offered; empty for a single
   *     driver.
   */
  drivers: DriverRef[];
  /**
   * Format: int32
   * @description In a pursuit race under way, the running time left until the lane
   *     gets its own green, in ms; it stands still in a pause. Missing once
   *     the lane is green, for a lane that starts with the first green and
   *     in any other run.
   */
  green_in_ms?: number;
  /**
   * Format: int32
   * @description The length of one lap on this lane in centimetres, if the track
   *     profile gives it.
   */
  length_cm: number | null;
  /** @description `None`: the UI shows the lane number in its language. */
  name: string | null;
  /** @description Where the car refuels in a race with fuel. */
  refuel: Refuel;
  /**
   * Format: int32
   * @description The scale of the car on this lane as the denominator of 1:n, for
   *     speeds scaled up: the race profile's, else the car's own, if any.
   */
  scale: number | null;
  team: TeamRef | null;
};

/**
 * @description A driver's lap under way, for the race views' ghost, which drives a
 *     reference lap against it, and their stopwatches.
 */
export type LapClock = {
  /**
   * @description The driver's last counted lap (`last_lap_ms`) was timed whole: from
   *     a pass at start/finish to the next, without a pause or a start
   *     between; only then does it compare with the ghost.
   */
  last_whole: boolean;
  /**
   * Format: int64
   * @description How long the lap under way has run at this snapshot, in ms; `null`
   *     when none is timed and while the run does not run (a pause).
   *
   *     In practice and qualifying from the last pass at start/finish:
   *     `null` before the first and after a pause or a start until the
   *     next. In a race as its lap time will count: from the last counted
   *     pass, or from the start (the lane's own green) where the first
   *     pass completes lap 1; through a pause if the race profile keeps the
   *     running lap (the pause is in it), else from the first pass after
   *     the resume. `null` for a driver finished, disqualified or knocked
   *     out, on a lane nobody drives on, and once the time ran out for the
   *     metre lap.
   */
  running_ms: number | null;
  /**
   * @description By timing point of the lane (point 1 first): the time from the
   *     lap's start to the car's pass there, in ms; `null` for a point not
   *     passed (yet). Empty when no lap is timed or the lane has no timing
   *     points; in a race also when the lap under way did not begin at a
   *     pass after the last pause or start (lap 1 from the start, a lap
   *     kept through a pause).
   */
  splits_ms: (number | null)[];
};

/**
 * @description The type of a start light at the track, which decides the start
 *     modes it shows.
 * @enum {string}
 */
export type LightType = 'f1' | 'traffic_light' | 'drag_tree';

/**
 * @description How evenly a driver laps in a consistency race: the spread of every lap
 *     but the first (of each heat), which places the drivers.
 */
export type LiveConsistency = {
  /** @description How many laps it is of. */
  laps: number;
  /**
   * Format: int64
   * @description How far the last lap was off the mean of those laps, in ms, slower
   *     above 0; `null` until the last lap is one of them, and over heats.
   */
  last_off_mean_ms: number | null;
  /**
   * @description Enough laps (five) count to place the driver by it; those not
   *     rated yet come after the others, by laps.
   */
  rated: boolean;
  /**
   * Format: int64
   * @description The standard deviation of those laps with time penalties added, in
   *     whole ms; `null` before two of them.
   */
  spread_ms: number | null;
};

/** @description A race with more drivers than lanes, driven in heats. */
export type Meeting = {
  /**
   * @description In a tournament bracket, the bracket as it stands (in setup as it
   *     would begin); missing in any other format.
   */
  bracket?: Bracket;
  /**
   * @description The heat under way, or the next to start; `None` in setup and once
   *     the race is over.
   */
  current_heat: number | null;
  /**
   * @description Who drives: in setup in start order, during the race in the order
   *     it was started with.
   */
  entrants: Entrant[];
  format: MeetingFormat;
  /**
   * @description The heats planned so far, in driving order; in setup, the plan for
   *     the current start order. The final is added once the heats are
   *     over.
   */
  heats: Heat[];
  /**
   * @description In a race ending with the metre lap, while it is under way: who
   *     would have no metre lap should it end now, in start order, for
   *     `end` with their `metre_laps`. In a tournament bracket only the
   *     drivers of a duel in its second run, as no other can be decided.
   *     Missing if there is nobody.
   */
  open_metre_laps?: OpenMetreLap[];
  order: StartOrder;
  /** @description Whether a qualifying result exists to take the start order from. */
  qualifying_result: boolean;
  /**
   * @description The figures of each round alone, best first: the heats, and the
   *     final once it is planned.
   */
  rounds: RoundStandings[];
  /**
   * @description The heat `track.lanes` and `standings` show, which penalties and
   *     corrections go to that name no heat: the one under way; between
   *     heats and once the race is over the last one driven. From the
   *     moment the start lights count down to the next heat it is that one,
   *     also if they were called off or the heat was discarded; it takes no
   *     penalties or corrections until it starts. `None` in setup, where
   *     the lanes show the first heat.
   */
  shown_heat: number | null;
  /** @description The result so far, best first. Finalists come first, by the final. */
  standings: MeetingStanding[];
};

/**
 * @description How a race with more drivers than lanes is driven in heats, as a race
 *     profile's `meeting` has it; the API sends it the same way.
 */
export type MeetingFormat =
  | {
      /** @enum {string} */
      format: 'rotation';
      rotation: Rotation;
    }
  | {
      /** @description Without it, the final is one heat. */
      final_rotation?: Rotation;
      /** @description Without it, one finalist per lane. */
      finalists?: number;
      /** @enum {string} */
      format: 'heats_and_final';
      /** @description Without it, each group drives one heat. */
      heat_rotation?: Rotation;
      seeding: Seeding;
    }
  | {
      /** @enum {string} */
      format: 'bracket';
    };

export type MeetingStanding = {
  /** Format: int64 */
  best_lap_ms: number | null;
  /**
   * @description How evenly the driver laps over the heats counted; only in a
   *     consistency race, which places by it.
   */
  consistency?: LiveConsistency;
  /** Format: int64 */
  driver: number;
  /** @description Whether the driver drives or drove the final. */
  finalist: boolean;
  /** @description How many heats the driver has driven. */
  heats: number;
  /** @description Completed laps, added up over the heats. */
  laps: number;
  /**
   * Format: int64
   * @description In a race ending with the metre lap, the metre lap after the
   *     driver's last heat, in marks: on the same laps more come first.
   *     Missing until it is entered, and in any other race. A race begun
   *     with 0.3.0 or older adds those of all its heats up.
   */
  metre_laps?: number;
  /**
   * @description In a tournament bracket, the place, shared by everyone out in the
   *     same round; missing in any other format.
   */
  place?: SharedPlace;
  /**
   * Format: int64
   * @description When the last lap of each heat was completed, added up, in ms.
   */
  time_ms: number;
};

/** @description How long a mini race lasts. */
export type MiniLength =
  | {
      /** @enum {string} */
      kind: 'laps';
      laps: number;
    }
  | {
      /** Format: double */
      duration_s: number;
      /** @enum {string} */
      kind: 'time';
    };

/**
 * @description A race set up without a race profile, for a quick start: its length,
 *     fuel and start lights. Everything else is as a race profile has it by
 *     default: each driver finishes, the running lap continues through a
 *     pause, the clock of a time race runs on, no penalties.
 */
export type MiniRace = {
  /**
   * Format: double
   * @description Percent of a full tank used per lap; missing or `null`: no fuel.
   */
  fuel_per_lap?: number | null;
  length: MiniLength;
  /** @description Five-light start lights before the start and before resuming. */
  start_lights?: boolean;
};

export type Mode =
  | {
      /** @enum {string} */
      kind: 'laps';
      laps: number;
    }
  | {
      /** Format: int64 */
      duration_ms: number;
      /** @enum {string} */
      kind: 'time';
    };

export type NamedPenalty = {
  name: string;
  penalty: Penalty;
};

/**
 * @description A planned driver change: who takes over, and in how long on the race
 *     clock.
 */
export type NextChange = {
  driver: DriverRef;
  /** Format: int64 */
  in_ms: number;
};

/**
 * @description What a device's failure during a race does.
 * @enum {string}
 */
export type OnFailure = 'pause' | 'warn';

/** @description A driver without a metre lap for the distance they drove so far. */
export type OpenMetreLap = {
  /**
   * Format: int64
   * @description The driver's id, as in `entrants`.
   */
  driver: number;
  /**
   * @description They have driven since `position` was noted, so the car stands
   *     elsewhere now.
   */
  outdated: boolean;
  /**
   * Format: int32
   * @description Where race control last noted their car, in marks along the track;
   *     missing if it never did.
   */
  position?: number;
};

/** @description A penalty; times in milliseconds. */
export type Penalty =
  | {
      /** @enum {string} */
      kind: 'time';
      /** Format: int64 */
      time_ms: number;
    }
  | {
      /** @enum {string} */
      kind: 'laps';
      laps: number;
    }
  | {
      /** @enum {string} */
      kind: 'stop_and_go';
    }
  | {
      /** @enum {string} */
      kind: 'disqualified';
    };

/** @description A penalty given in the run under way or just over. */
export type PenaltyEntry = {
  /**
   * @description The heat, counting from 0, in a race in heats, or the run in a
   *     qualifying whose drivers take turns (`qualifying.plan`).
   */
  heat: number | null;
  id: number;
  /**
   * @description The standings row it is for: the lane, in qualifying the
   *     participant.
   */
  lane: number;
  /** @description The driver's laps when it was given. */
  lap: number;
  name: string | null;
  penalty: Penalty;
  source: PenaltySource;
  status: PenaltyStatus;
};

/** @description The penalties of the chosen race profile. */
export type PenaltyRules = {
  catalog: NamedPenalty[];
  stop_and_go: StopAndGoRules;
};

/**
 * @description Who gave a penalty.
 * @enum {string}
 */
export type PenaltySource =
  'race_control' | 'false_start' | 'chaos' | 'pit_stops' | 'driver_changes';

/**
 * @description Where a penalty stands.
 * @enum {string}
 */
export type PenaltyStatus = 'active' | 'pending' | 'served' | 'replaced' | 'revoked';

/**
 * @description The classification of a run that is over, as the winner screen shows
 *     it, or of a heat.
 */
export type Podium = {
  /** @description In classification order. */
  entries: PodiumEntry[];
  /**
   * @description `qualifying`: ranked by best lap, the first on pole;
   *     `consistency`: a consistency race, placed by the spread of the lap
   *     times, so there is no gap to the winner.
   */
  ranking: PodiumRanking;
  /**
   * @description The table of the series the run was assigned to, after it; left
   *     out unless it counts for a series.
   */
  series?: PodiumSeries;
  track_record: RecordBeaten | null;
};

/** @description One driver of a classification; times in ms. */
export type PodiumEntry = {
  /** Format: int64 */
  best_lap_ms: number | null;
  car: CarRef | null;
  disqualified: boolean;
  driver: DriverRef | null;
  /**
   * @description In the replay of a result brought by a data import: whether the
   *     driver is not known. The winner screen then shows the team, if one
   *     drove, else that the driver is unknown, not the lane. Missing
   *     otherwise.
   */
  driver_unknown?: boolean;
  /** @description Counting from 0; `None` in the overall result of a race in heats. */
  lane: number | null;
  laps: number;
  /**
   * @description Where the winner melody of the entry is served: the team's if a
   *     team drove (none for a team without one, never the starting
   *     driver's), else the driver's; `None` without one. Race views play
   *     it instead of the fanfare when the entry wins.
   */
  melody: string | null;
  /**
   * Format: int64
   * @description In a race ending with the metre lap, how far the entry got on its
   *     last lap, in marks (the heats added up in a race in heats); on the
   *     same laps more come first. Missing without one.
   */
  metre_lap?: number;
  /** @description Counting from 1. */
  position: number;
  /** @description The team's name, if a team drove; `driver` then started. */
  team: string | null;
  /**
   * Format: int64
   * @description When the last counted lap was completed, penalties included; the
   *     heats added up in a race in heats. `None` before the first lap and
   *     in qualifying.
   */
  time_ms: number | null;
};

/** @enum {string} */
export type PodiumRanking = 'race' | 'qualifying' | 'consistency';

/** @description The table of a series after the run on the winner screen, best first. */
export type PodiumSeries = {
  /**
   * @description Whom it ranks, and so whose ids the rows' `id` are: drivers' or
   *     saved teams'.
   */
  kind: SeriesKind;
  name: string;
  round_name: string;
  /**
   * @description The round the run counts for, counting from 1, and its name (may
   *     be empty).
   */
  round_number: number;
  rows: PodiumSeriesRow[];
  /**
   * Format: int64
   * @description The series' id.
   */
  series: number;
};

/** @description A row of the series' table on the winner screen. */
export type PodiumSeriesRow = {
  /**
   * Format: int32
   * @description The driver's year of birth, as the series' table shows it.
   */
  birth_year?: number;
  /**
   * Format: int32
   * @description The points of this round; `None` if the competitor did not drive it.
   */
  gained: number | null;
  /**
   * Format: int64
   * @description The driver's or saved team's id.
   */
  id: number;
  name: string;
  place: number;
  /**
   * Format: int32
   * @description The points now.
   */
  points: number;
  short_name: string;
};

/** @description How practice runs, from the race profile. */
export type Practice = {
  ranking: PracticeRanking;
  /**
   * @description Where everyone who drove in the practice under way stands, best
   *     first, also those without a lane now, once race control changed the
   *     driver of a lane; empty until then, as the snapshot's `standings`
   *     say it all. Those have a row for each lane, with the laps of who
   *     drives there now in all their stints.
   */
  standings: PracticeStanding[];
  /**
   * Format: int64
   * @description `None`: open-ended, race control ends it.
   */
  time_limit_ms: number | null;
};

/** @enum {string} */
export type PracticeRanking = 'best_lap' | 'laps';

/** @description Where a driver or a team stands in a practice whose drivers changed. */
export type PracticeStanding = {
  /** Format: int64 */
  best_lap_ms: number | null;
  car: CarRef | null;
  driver: DriverRef | null;
  /** @description They completed their last lap after the time limit. */
  finished: boolean;
  /** @description The lane of the best lap; without one the lane they drove on last. */
  lane: number;
  /** @description In all their stints, on whatever lanes. */
  laps: number;
  /** Format: int64 */
  last_lap_ms: number | null;
  /**
   * @description The lane they drive on now (counting from 0); `None`: they wait, or
   *     left the field.
   */
  on_lane: number | null;
  team: TeamRef | null;
};

export type ProfileLists = {
  races: ProfileRef[];
  tracks: ProfileRef[];
};

export type ProfileRef = {
  id: string;
  name: string;
};

/** @description The start gap a lane would get in the pursuit race about to start. */
export type PursuitGap = {
  /**
   * Format: int64
   * @description The best lap of the lane's driver (with a team, the starting
   *     driver) in the last qualifying, in ms; `null` for a driver without
   *     a time there.
   */
  best_ms: number | null;
  /**
   * Format: int64
   * @description How long after the first green the lane would get its own, in ms;
   *     0 for a lane that starts with the first green.
   */
  gap_ms: number;
  /** @description The track lane, counting from 0. */
  lane: number;
};

/** @description How qualifying runs, from the race profile, and who drives. */
export type Qualifying = {
  /**
   * @description One at a time: the lane everybody drives on; `None` when everyone
   *     drives at once.
   */
  lane: number | null;
  /** @description How long each participant drives. */
  length: Mode;
  /**
   * @description Who drives when, if the drivers take turns: with more drivers than
   *     lanes, or when everyone drives on every lane. The track lanes and
   *     `standings` are then those of one run, as of one heat of a race in
   *     heats. Missing while everyone drives once and has a lane.
   */
  plan?: QualifyingPlan;
  /**
   * @description The participants of the current run, or of the next one between
   *     runs, by the lane whose driver they are. Empty outside qualifying.
   *     With a `plan` the lanes they drive on, and empty while the lanes
   *     still show the run before.
   */
  run: number[];
};

/** @description A qualifying whose drivers take turns. */
export type QualifyingPlan = {
  /**
   * @description The run under way, else the next (from 0); `None` in setup and once
   *     the qualifying is over.
   */
  current_run: number | null;
  /**
   * @description Everyone who qualifies, in the order drawn or set by hand
   *     (`draw_qualifying_order`, `set_qualifying_order`), from which the
   *     runs follow.
   */
  entrants: Entrant[];
  /**
   * @description The runs in driving order: the groups, or one driver each when they
   *     go one after another.
   */
  runs: QualifyingRun[];
  /**
   * @description The run the track lanes and `standings` show (from 0): the current
   *     one once its start lights counted down, before that the one driven
   *     last. `None` in setup, where the lanes show the first.
   */
  shown_run: number | null;
  /**
   * @description Where everyone stands over all runs, best lap first; empty in
   *     setup.
   */
  standings: QualifyingStanding[];
};

/** @description One run of a qualifying whose drivers take turns. */
export type QualifyingRun = {
  /** @description Whether the run has been driven. */
  driven: boolean;
  /** @description Who drives on which lane; lanes left empty have no seat. */
  seats: QualifyingSeat[];
};

/** @description Who drives on a lane in a run of a qualifying. */
export type QualifyingSeat = {
  /**
   * Format: int64
   * @description The driver's id, as in `entrants`.
   */
  driver: number;
  lane: number;
};

/** @description Where a driver stands in a qualifying whose drivers take turns. */
export type QualifyingStanding = {
  /** Format: int64 */
  best_lap_ms: number | null;
  disqualified: boolean;
  /**
   * Format: int64
   * @description The driver's id, as in `entrants`.
   */
  driver: number;
  /** @description The driver has driven every run of theirs to its end. */
  finished: boolean;
  /** @description The lane of the best lap; `None` without one. */
  lane: number | null;
  /** @description In all their runs. */
  laps: number;
  /** @description Best laps struck by penalties. */
  laps_deducted: number;
};

/** @enum {string} */
export type RaceStatus = 'setup' | 'running' | 'paused' | 'between_runs' | 'metre_laps' | 'over';

/** @description Who is ready to start the race or the next heat. */
export type Ready = {
  /**
   * @description The track lanes that must be ready, in lane order: those with a
   *     driver (all, for a race without any) that have a ready button.
   */
  lanes: number[];
  /** @description Those of `lanes` that are ready; the others wait. */
  ready: number[];
  /**
   * @description The race profile lets the start buttons start only once every lane
   *     of `lanes` is ready; race control may start all the same.
   */
  required: boolean;
};

/**
 * @description A track record beaten in a run: the fastest lap of the run and the
 *     record it beat; times in ms.
 */
export type RecordBeaten = {
  driver: DriverRef | null;
  /**
   * @description Counting from 0; `None` in the overall result of a race in heats and
   *     in a qualifying by turns.
   */
  lane: number | null;
  /**
   * Format: int64
   * @description The record before the run.
   */
  previous_ms: number;
  /** Format: int64 */
  time_ms: number;
};

/** @description A run interrupted by a crash, as race control is asked about it. */
export type Recovery = {
  /**
   * Format: int64
   * @description How far the run got, in milliseconds of race time.
   */
  elapsed_ms: number;
  kind: SessionKind;
  race_profile: string;
  /** @description When the run began, in UTC. */
  started_at: string;
  track: string;
};

/**
 * @description Where the car of a lane refuels, from the track profile.
 * @enum {string}
 */
export type Refuel = 'start_finish' | 'sensor' | 'zone' | 'none';

/** @description A driver as they were named when the run was driven. */
export type ResultDriver = {
  /**
   * Format: int32
   * @description The year of birth, only where another driver of the run has the
   *     same name: it tells them apart. Missing otherwise, for a driver
   *     without a birth date and in results saved before.
   */
  birth_year?: number;
  /** Format: int64 */
  id: number;
  name: string;
  short_name: string;
};

/**
 * @description How drivers change lanes from one heat to the next.
 * @enum {string}
 */
export type Rotation = 'sequential' | 'alternating';

/** @enum {string} */
export type Round = 'heats' | 'final' | 'bracket';

export type RoundStandings = {
  round: Round;
  standings: MeetingStanding[];
};

/** @description How long a run lasts: laps or a duration. */
export type RunLength =
  | {
      /** @enum {string} */
      kind: 'laps';
      laps: number;
    }
  | {
      /** Format: double */
      duration_s: number;
      /** @enum {string} */
      kind: 'time';
    };

export type Seat = {
  /**
   * Format: int64
   * @description The driver's id, as in `entrants`.
   */
  driver: number;
  fuel: Fuel | null;
  lane: number;
  /**
   * @description In a race under way that ends with the metre lap, what race control
   *     enters for this driver once the time of the heat is up; missing in
   *     any other.
   */
  metre_lap?: SeatMetreLap;
  /**
   * Format: int32
   * @description Where the car stood after this heat, in marks along the track, as
   *     race control entered it; missing if it did not.
   */
  position?: number;
  /**
   * Format: int32
   * @description The mark along the track it then starts from, if race control noted
   *     it after that heat; missing otherwise.
   */
  start_position?: number;
  /**
   * @description The car starts this heat within a lap, where it stopped in its
   *     driver's heat before; missing where it starts from the grid, and as
   *     long as its driver has another heat to drive before this one.
   */
  starts_within_lap?: boolean;
  /**
   * @description The same for the tires, if the race profile has drivers take them
   *     from heat to heat; missing otherwise.
   */
  tires?: Tires;
};

/**
 * @description What is entered for a driver after a heat ending with the metre lap.
 * @enum {string}
 */
export type SeatMetreLap = 'owed' | 'position';

/**
 * @description What a section of an evening drives.
 * @enum {string}
 */
export type SectionKind = 'practice' | 'qualifying' | 'race';

/**
 * @description How drivers are split into groups for heats.
 * @enum {string}
 */
export type Seeding = 'consecutive' | 'spread';

/** @description A series and one of its rounds. */
export type SeriesChoice = {
  /**
   * Format: int64
   * @description The round's id; `null`: the first round without a race, or a new
   *     one if every round has one.
   */
  round: number | null;
  /**
   * Format: int64
   * @description The series' id.
   */
  series: number;
};

/**
 * @description Who a series ranks.
 * @enum {string}
 */
export type SeriesKind = 'drivers' | 'teams';

/**
 * @description What runs: practice, qualifying, a race, or a mini race (a race set
 *     up without a race profile).
 * @enum {string}
 */
export type SessionKind = 'practice' | 'qualifying' | 'race' | 'mini';

/**
 * @description The length of the chosen kind in setup: the race's laps or duration,
 *     practice's time limit or qualifying's laps or duration.
 */
export type SetupLength = {
  changed: RunLength | null;
  /** @description The kind it is of, as `set_length` takes it. */
  kind: SessionKind;
  /** @description The race profile's own length. */
  profile: RunLength;
};

/**
 * @description A place from `from` to `to` (both counting from 1 and included), shared
 *     when they differ.
 */
export type SharedPlace = {
  from: number;
  to: number;
};

/** @description Guests signing themselves up, as race control's notice shows it. */
export type SignupNotice = {
  /** @description Whether guests may sign up now. */
  open: boolean;
  /** @description How many sign-ups wait to be accepted, merged or rejected. */
  pending: number;
  /**
   * Format: int64
   * @description Changes whenever what the sign-up's QR codes carry changes (an
   *     opening with a new key, the Wi-Fi, the closing), so displays read
   *     them again (`GET /api/signup/codes`); only compared, never counted.
   */
  revision: number;
};

/** @description Everything a race view needs to show the race. */
export type Snapshot = {
  /**
   * @description The chaos switches that are on, by lane (`null`: one without a
   *     lane): nothing starts or resumes until they are off.
   */
  chaos_switches: (number | null)[];
  /**
   * @description The corrections of the run under way or just over (in a race in
   *     heats, of every heat driven so far), in order.
   */
  corrections: CorrectionEntry[];
  /**
   * @description In setup, who of the field (the status's `field`) keeps the next
   *     start from beginning, as they have no lane and would be left out: a
   *     start is refused with `drivers_without_lane`. Only for a race
   *     without heats and a mini race: practice starts without those who
   *     wait, in qualifying they take turns, and a race in heats seats
   *     everyone. Missing when nobody does.
   */
  drivers_without_lane?: Entrant[];
  /**
   * Format: int64
   * @description Race time in milliseconds.
   */
  elapsed_ms: number;
  /**
   * @description The race evening under way, or the one closed last until another run
   *     or evening begins (`status`: `done`), so that it can be opened
   *     again: its plan and where it stands, for race control and the race
   *     views between sections. Left out without one.
   */
  evening?: SnapshotEvening;
  /** @description Whether races and practice under the race profile use fuel. */
  fuel: boolean;
  /**
   * @description The tank levels (percent) at which drivers are reminded to refuel;
   *     empty without fuel.
   */
  fuel_reminders: number[];
  heat_podium: Podium | null;
  /** @description What runs, or is chosen for the next start. */
  kind: SessionKind;
  /**
   * @description The race is a knock-out race (or the heat under way the knock-out
   *     final of a race in heats), and where it stands: in setup as it will
   *     begin, once over as it ended. Missing in any other run.
   */
  knockout?: Knockout;
  meeting: Meeting | null;
  mode: Mode;
  /**
   * @description The name race control gave the next run in setup (`name_next_run`):
   *     a start without a name of its own names the run it begins with it.
   *     Kept for a restart, emptied by `back_to_setup`. Left out without
   *     one.
   */
  next_run_name?: string;
  /**
   * @description In a race of one run ending with the metre lap, while it is under
   *     way: the track lanes that would have no metre lap should it end now,
   *     for `end` with their `metre_laps`. With drivers on some lanes only
   *     those, else every lane. In a race in heats the meeting's
   *     `open_metre_laps` says it instead. Missing if there is none.
   */
  open_metre_lap_lanes?: number[];
  /**
   * @description The penalties of the run under way or just over (in a race in
   *     heats, of every heat driven so far), in order.
   */
  penalties: PenaltyEntry[];
  podium: Podium | null;
  /**
   * @description Lanes without power while the rest of the track has it: for a while
   *     after a driver change, in a pursuit race until their own green and,
   *     if the race profile says so, once their driver has finished.
   */
  power_cut: number[];
  practice: Practice;
  /**
   * @description In setup, when the next start is a pursuit race: the start gap each
   *     lane with a driver would get if it started now, in lane order,
   *     worked out exactly as the start works them out. Missing in any
   *     other case.
   */
  pursuit_preview?: PursuitGap[];
  /**
   * @description In setup, the next start is a pursuit race in which no driver has a
   *     best lap from the last qualifying: everyone starts together, which
   *     race control is told. Missing when false.
   */
  pursuit_without_qualifying?: boolean;
  qualifying: Qualifying;
  /**
   * @description Whether the race clock (`elapsed_ms`) runs now, so that a program
   *     may count on between two snapshots: while a run is under way, in a
   *     pause only if the race profile lets the race clock go on. It stands
   *     before the start (also while the start lights count down), between
   *     runs, while the metre laps are awaited and once the run is over. In
   *     a replay as at that moment of the run, also while the replay itself
   *     is paused.
   */
  race_clock_running: boolean;
  /**
   * @description The race profile chosen for races. A mini race has none: `mode`,
   *     `fuel` and the rest then come from the status's `mini`.
   */
  race_profile: ProfileRef;
  /**
   * @description Before a race (in setup) or the next heat of a race in heats, on a
   *     track with ready buttons: which lanes are ready to start. Missing
   *     at any other time, also while the start lights count down, and
   *     when no lane with a driver has a ready button.
   */
  ready?: Ready;
  /**
   * @description Track lanes whose start/finish sensor seems to bounce, for race
   *     control: more passes were rejected as too soon within a few laps
   *     than the track profile allows; a lane stays listed until as many
   *     laps passed without one. Empty in setup and when the race profile
   *     turns the notice off.
   */
  sensor_bounce: number[];
  /**
   * @description The series and round the race evening shown in `evening` is, as
   *     short as programs read it before evenings knew their series; the
   *     same as `evening.series`. Left out without one.
   */
  series_choice?: SeriesChoice;
  /** @description Leader first. Before the start, every lane in lane order. */
  standings: Standing[];
  start_lights: StartLights | null;
  state: RaceStatus;
  /**
   * @description The tire rules, if races and practice under the race profile wear
   *     tires; missing without, and on a track without a refuel point.
   */
  tires?: TireRules;
  /** @description The track profile of the race, or chosen for the next one. */
  track: Track;
  /**
   * @description Whether the track power should be on: in setup and between runs,
   *     so cars can drive to the grid, while a run runs and, unless the race
   *     profile says otherwise, while the start lights count down; off
   *     during a pause, after the end and while an interrupted run is
   *     offered.
   */
  track_power: boolean;
  /**
   * Format: int64
   * @description The track record: the fastest lap saved on the track profile, in ms,
   *     or a faster one of the run (the heat) shown. Missing without a lap
   *     saved, and in a replay.
   */
  track_record_ms?: number;
  /**
   * @description The weather, if races and practice under the race profile have
   *     rain; missing without, and on a track without a refuel point.
   *     Dry before the start and in qualifying.
   */
  weather?: Weather;
};

/** @description The race evening under way or just closed. */
export type SnapshotEvening = {
  /**
   * @description The section to drive next, counting from 0; `null` once every
   *     section is done or skipped.
   */
  current: number | null;
  /** @description The day planned, else the one it began, `YYYY-MM-DD`. */
  date: string | null;
  /** Format: int64 */
  id: number;
  /** @description What it is called: its own name, else its series and its number in it. */
  name: string;
  /**
   * @description What race control has to know, as its results would not count as
   *     planned; left out without any.
   */
  problems?: EveningProblem[];
  /**
   * @description The section whose run is under way, if any; none once its result
   *     is saved.
   */
  running: number | null;
  sections: SnapshotEveningSection[];
  /** @description The series and round it is; left out for an evening of its own. */
  series?: SnapshotEveningSeries;
  /**
   * @description Something else was set up since it closed, so that displays do not
   *     show it any more; left out while not.
   */
  set_aside?: boolean;
  /** @description `under_way`, or `done` once closed. */
  status: EveningStatus;
  /**
   * @description The id of its track profile: the one it began on. The run set up or
   *     under way is on another once race control chose one (`track`).
   */
  track: string | null;
};

/** @description A section of the race evening under way. */
export type SnapshotEveningSection = {
  kind: SectionKind;
  /** @description The race profile's name when the evening began. */
  profile_name: string;
  /** @description The race profile's id. */
  race_profile: string;
  status: EveningSectionStatus;
};

/** @description The round of a series a race evening is. */
export type SnapshotEveningSeries = {
  kind: SeriesKind;
  name: string;
  /**
   * Format: int64
   * @description The round's id.
   */
  round: number;
  /** @description Counting from 1, by date. */
  round_number: number;
  /**
   * Format: int64
   * @description The series' id.
   */
  series: number;
};

/**
 * @description The speech output of every display: who speaks, and the race events none
 *     speaks. Signal tones do not depend on it.
 */
export type Speech = {
  /**
   * @description Who speaks them, in the order of preference, only those switched on:
   *     a display takes the first that can speak its language, and the next
   *     one if that fails or takes too long.
   */
  entries: SpeechEntryNotice[];
  /**
   * Format: int32
   * @description After how many seconds the next entry speaks instead.
   */
  fallback_after_s: number;
  muted: string[];
  /**
   * @description What comes closest to `speak` and `entries` in the terms of earlier
   *     versions, for pages still open from them.
   */
  output: SpeechOutput;
  /** @description Whether race control sends the announcements to prepare ahead. */
  prepare: boolean;
  /**
   * @description The race events spoken in their short form, without times,
   *     positions or numbers.
   */
  short: string[];
  /** @description Whether announcements are spoken at all. */
  speak: boolean;
  /**
   * @deprecated
   * @description Always empty, for the same pages: without a voice they get the first
   *     entry of the service that speaks.
   */
  voices: {
    [key: string]: string;
  };
};

/**
 * @description One of those who may speak the announcements, without the voice: that is
 *     the service's affair.
 */
export type SpeechEntryNotice = {
  /** @description Names the entry in `GET /api/speech` (`entry`). */
  id: string;
  kind: SpeechKind;
  /** @description The only language it speaks; `null`: every one it can. */
  language: string | null;
  /**
   * @description The languages it has a voice for now, by their codes, without those
   *     that an entry before it speaks with the very same voice; a display need
   *     not ask it for another of the languages displays have. `null` for the
   *     browser: only the display knows.
   */
  speaks: string[] | null;
};

/**
 * @description What speaks: Piper or eSpeak NG of the service, or the display's
 *     browser.
 * @enum {string}
 */
export type SpeechKind = 'piper' | 'espeak-ng' | 'browser';

/**
 * @description Who speaks the announcements of the displays, as one choice: what the
 *     settings held up to 0.3.0, before the table of speech entries.
 * @enum {string}
 */
export type SpeechOutput = 'auto' | 'server' | 'browser' | 'off';

export type Standing = {
  /** Format: int64 */
  best_lap_ms: number | null;
  /**
   * @description The number of the best lap (`best_lap_ms`) among the timed laps,
   *     counted from 1 as `timed_laps` counts them; of equal times the
   *     first. Missing without a best lap.
   */
  best_lap_number?: number;
  /**
   * @description The driver's reaction (`reaction_ms`) is the best of the standings
   *     shown (every driver on exactly that time has it). Missing when
   *     false.
   */
  best_reaction?: boolean;
  /**
   * @description In practice and qualifying: the sector times of the best lap
   *     (`best_lap_ms`) in ms, by sector (sector 1 first, the last ending
   *     at start/finish), `null` for a sector not timed. Missing when it
   *     timed none, and in other runs.
   */
  best_sectors_ms?: (number | null)[];
  /**
   * @description How evenly the driver laps; only in a consistency race, which
   *     places by it, and there for everyone.
   */
  consistency?: LiveConsistency;
  disqualified: boolean;
  /**
   * @description The driver has driven the run to its end; false for one who had not
   *     when race control ended it. In qualifying one at a time it stays true
   *     after the driver's run, and is false for those still to come.
   */
  finished: boolean;
  fuel: Fuel | null;
  gap: Gap | null;
  /**
   * @description In a knock-out race, the driver warned to go out at the end of the
   *     section: whoever is last now. Missing when false.
   */
  in_danger?: boolean;
  /**
   * @description In a knock-out race, when the driver went out; missing for
   *     anyone still in, and in any other race.
   */
  knocked_out?: KnockedOut;
  lane: number;
  /**
   * @description Once a run has begun: the driver's lap under way, for the race
   *     views' ghost and stopwatches; in practice and qualifying as the
   *     sector timing times it, in a race (in a race in heats, the heat
   *     under way) as the race times it. Missing in setup and in a race in
   *     heats between heats.
   */
  lap_clock?: LapClock;
  laps: number;
  /**
   * @description Laps taken off by penalties; `laps` is without them. In
   *     qualifying, the best laps struck.
   */
  laps_deducted: number;
  /**
   * @description The laps, counting from 1 as `timed_laps` counts them, whose times
   *     say nothing about the driving: begun in the heat before, or
   *     completed rolling out after the time of a race ending with the metre
   *     lap. They count, but are no best lap; missing without any.
   */
  laps_off_pace?: number[];
  /** Format: int64 */
  last_lap_ms: number | null;
  /**
   * Format: int32
   * @description In a race (or heat) ending with the metre lap, how far the driver
   *     got on the last lap, in marks, once race control entered it: on
   *     the same laps more come first. Missing before and in any other run.
   */
  metre_lap?: number;
  next_change: NextChange | null;
  /**
   * Format: int64
   * @description Penalty time added to the driver's total, in ms.
   */
  penalty_ms: number;
  /** @description Pit stops made in the run (the heat). */
  pit_stops: number;
  /**
   * @description Pit stops the race profile still requires; `None` without such a
   *     rule, outside races, and for a driver done.
   */
  pit_stops_open: number | null;
  /**
   * Format: int64
   * @description The best lap before the last one, to show how the last lap compares;
   *     `None` before the second lap.
   */
  previous_best_lap_ms: number | null;
  /**
   * Format: int64
   * @description When the driver reacted, on the race clock of `elapsed_ms` (of the
   *     run, the heat or the qualifying run), so the race views show the
   *     reaction for a few seconds from then. Only for the drivers of the
   *     latest start; missing for anyone else, e.g. the drivers of earlier
   *     runs of a qualifying one at a time.
   */
  reaction_at_ms?: number;
  /**
   * Format: int32
   * @description The reaction time of the start, in ms: from the green to the
   *     driver's first pass at start/finish or a timing point. Only after a
   *     start through a start mode of the start lights (a race, a heat, a
   *     qualifying run, a mini race), never after a resume; in a race in
   *     heats of the heat shown, in qualifying of the driver's own run.
   *     Missing until the driver reacted, and without such a start.
   */
  reaction_ms?: number;
  /**
   * @description The times of the last laps, oldest first, at most
   *     `RECENT_LAPS`; the last is timed lap `timed_laps`.
   */
  recent_laps_ms: number[];
  stop_and_go: StopAndGo | null;
  /**
   * @description The laps that have a time, as corrected; `recent_laps_ms` ends
   *     with the last of them. Unlike `laps`, penalties take none off and
   *     laps added by hand do not count.
   */
  timed_laps: number;
  /** @description The tires, in a race with tire wear; missing without. */
  tires?: Tires;
};

/**
 * @description Which start lights are on, as the start lights of `mode` show them.
 *     `counting` says whether they count down; `red > 0` no longer does.
 */
export type StartLights = {
  /**
   * Format: int32
   * @description The ambers on during a countdown, bit `n` for the `n`th amber from
   *     the top: the traffic light's yellow is bit 0, the drag tree's
   *     three are bits 0 to 2.
   */
  ambers: number;
  /** @description Whether the lights count down to a start or resume. */
  counting: boolean;
  /**
   * @description The standings rows of who drives on the lanes `false_starts`, in the
   *     same order; missing where each is the lane, which is always so but
   *     in a qualifying one at a time.
   */
  false_start_rows?: number[];
  /**
   * @description The track lanes (from 0) whose false start shows red: during the
   *     countdown, until 3 s after the start it went ahead with, or 3 s
   *     after it was called off.
   */
  false_starts: number[];
  /** @description Green, for 3 s from the start. */
  green: boolean;
  /**
   * @description The start mode shown: of the countdown, of the start it led to
   *     while green shows and false starts stay red, and during a pause
   *     the one the run was started with. `f1` while a controller with
   *     start lights of its own counts down, whose reds are shown.
   */
  mode: StartMode;
  /**
   * Format: int32
   * @description The red lamps on in the light of `mode`: `f1` 0 to 5 (above 0 only
   *     during a countdown); the traffic light's one during its
   *     countdown; the drag tree's one while a false start shows.
   */
  red: number;
  /**
   * Format: int32
   * @description The countdown steps reached, one tone each: the reds on (`f1`, 1
   *     to 5), the traffic light's step (1 to 3), the drag sportsman's
   *     amber lit (1 to 3), 1 once the drag pro's ambers are on. 0 while
   *     dark (a drag hold, a Le Mans start getting ready) and when not
   *     counting.
   */
  step: number;
  /**
   * @description A pause: every light shows its yellow (a drag tree its three
   *     ambers).
   */
  yellow: boolean;
};

/**
 * @description How a start is given.
 * @enum {string}
 */
export type StartMode =
  'f1' | 'traffic_light' | 'drag_sportsman' | 'drag_pro' | 'race_control' | 'le_mans';

/**
 * @description How the start order of a race in heats is decided.
 * @enum {string}
 */
export type StartOrder = 'random' | 'manual' | 'qualifying';

/**
 * @description Why a start button at the track started or resumed nothing.
 * @enum {string}
 */
export type StartRefusal =
  | 'not_connected'
  | 'update_running'
  | 'import_running'
  | 'chaos_switch_on'
  | 'no_entrants'
  | 'drivers_without_lane'
  | 'recovery_offered'
  | 'run_over'
  | 'not_allowed'
  | 'not_ready';

/**
 * @description What changes rarely, as the message `status`: sent to every client on
 *     connecting, whenever something in it changes, and again to a client
 *     that missed messages.
 */
export type Status = {
  /**
   * @description The theme chosen per area, and the revision of the look: every
   *     page loads `GET /api/appearance` again when it changes.
   */
  appearance: AppearanceNotice;
  backup: BackupNotice | null;
  control_unit: ControlUnitRun | null;
  /**
   * @description The devices of the chosen track profile, in its order, and how the
   *     connection to each stands.
   */
  devices: DeviceDto[];
  /**
   * @description The field: who drives, one list for practice, qualifying and races,
   *     in race control's order, with their cars and lanes. A race in heats
   *     drives it in its start order (the snapshot's `meeting.entrants`).
   *     Kept when the kind, the profiles or the track change.
   */
  field: FieldEntry[];
  /**
   * @description The last laps could not be written to the lap log; tried again until
   *     it works. The run and its results go on without it.
   */
  lap_log_failing: boolean;
  /** @description How a mini race is set up, kept while other kinds are chosen. */
  mini: MiniRace;
  /**
   * @description The penalty catalog and stop-and-go rules of what is chosen: the
   *     race profile, or a mini race's defaults.
   */
  penalty_rules: PenaltyRules;
  /**
   * Format: int64
   * @description The revision of the presets of race views: every page with the menu
   *     loads `GET /api/presets` again when it changes, for the presets
   *     shown there. It changes whenever a preset is made, changed or
   *     deleted, and when a backup is restored. It starts anew at each
   *     start of the service, so compare it for being different, not
   *     larger.
   */
  presets_revision: number;
  /** @description The profiles to choose from in setup. */
  profiles: ProfileLists;
  recovery: Recovery | null;
  /**
   * Format: int64
   * @description The revision of the drivers, teams and cars: race control's setup
   *     loads `GET /api/drivers`, `/api/teams` and `/api/cars` again when it
   *     changes, e.g. for a guest entered in another browser. It changes
   *     whenever one of them is made, changed or deleted, and when a backup
   *     is restored. It starts anew at each start of the service, so compare
   *     it for being different, not larger.
   */
  roster_revision: number;
  setup_length: SetupLength | null;
  /**
   * @description Guests signing themselves up: whether the desk is open and how
   *     many sign-ups wait for race control.
   */
  signups: SignupNotice;
  /** @description What the displays speak, as administrators set it. */
  speech: Speech;
  /**
   * Format: int64
   * @description The revision of the race views of packages: every display loads
   *     `GET /api/views` again when it changes. It changes whenever they
   *     change through the service: a layout made, changed, switched on or
   *     off, a package uploaded or deleted, a backup restored. It starts
   *     anew at each start of the service, so compare it for being
   *     different, not larger.
   */
  views_revision: number;
};

/** @description A stop-and-go a driver still has to serve. */
export type StopAndGo = {
  /**
   * @description Laps the driver may still complete before it is replaced; 0: it
   *     must be served on the lap under way.
   */
  laps_left: number;
  /**
   * Format: int64
   * @description How long the car has stood still for it so far; `None` while it
   *     does not stand there.
   */
  stand_ms: number | null;
};

export type StopAndGoRules = {
  /** Format: int64 */
  replacement_ms: number;
  /** Format: int64 */
  stand_ms: number;
  within_laps: number;
};

/** @description A team as race views show it. */
export type TeamRef = {
  /**
   * Format: int64
   * @description The saved team; `None` for drivers put together for the lane only.
   */
  id: number | null;
  /**
   * @description Where a saved team's winner melody is served, versioned as a
   *     driver's photo; `None` without one, and always for drivers put
   *     together for the lane only.
   */
  melody: string | null;
  name: string;
  /** @description Three characters, for narrow views. */
  short_name: string;
  /** @description How announcements say the name; `None`: as written. */
  spoken_name: string | null;
};

/**
 * @description A lap against the normal amount.
 * @enum {string}
 */
export type Thirst = 'economical' | 'normal' | 'thirsty';

/** @description The race profile's tire rules, as the race views need them. */
export type TireRules = {
  /**
   * Format: int64
   * @description How long a car stands at its refuel point to change tires, in ms.
   */
  change_ms: number;
  /** @description The levels (percent) at which drivers are reminded to change tires. */
  reminders: number[];
  /**
   * @description Whether tires wear; false for tires that only have a type (rain
   *     without tire wear): always at 100 %, never worn, no reminders.
   */
  wear: boolean;
  /**
   * Format: int32
   * @description Below this level (whole percent) tires are worn.
   */
  worn_level: number;
};

/** @description Tires as the race views show them. */
export type Tires = {
  /**
   * Format: int32
   * @description How often the tires were changed in the run (the heat).
   */
  changes: number;
  /**
   * Format: int64
   * @description The car stands for a change: how long so far, in ms, until the
   *     tires are changed; `null` otherwise.
   */
  changing_ms: number | null;
  /** @description By driving style, once a lap was driven; missing otherwise. */
  consumption?: Consumption;
  /**
   * Format: int32
   * @description Percent of new tires, rounded up: 0 only when worn down entirely.
   */
  percent: number;
  /** @description Rain tires; else slicks. */
  rain: boolean;
  /** @description Below the race profile's worn level. */
  worn: boolean;
};

export type Track = {
  /**
   * @description Whether the controller has chaos buttons, as it says; the simulator
   *     has.
   */
  chaos_buttons: boolean;
  id: string;
  lanes: Lane[];
  /**
   * @description Where the track's logo is served, with a version so browsers reload
   *     a new one; `None` without a logo.
   */
  logo: string | null;
  /**
   * Format: int32
   * @description How many marks a lap has along the track, for the metre lap
   *     (`metre_lap` of the standings): the largest mark is one less, and
   *     `enter_metre_laps` takes no larger one. Missing where the track
   *     profile does not say; any may be entered then.
   */
  marks_per_lap?: number;
  name: string;
  /**
   * @description Whether the controller can switch the track power, as it says
   *     (`Features`), so it is worth showing; the simulator can.
   */
  power_relays: boolean;
  /**
   * @description The lanes of each chaos button or switch that several lanes share,
   *     for announcements prepared ahead. Missing without one.
   */
  shared_chaos?: number[][];
};

/** @description The weather of the run (the heat) under way. */
export type Weather = {
  coming: WeatherComing | null;
  /** @description It rains. */
  rain: boolean;
};

/** @description A change of weather coming. */
export type WeatherComing = {
  /**
   * Format: int64
   * @description In how long on the race clock, in ms.
   */
  in_ms: number;
  /** @description Rain comes; else dry weather. */
  rain: boolean;
};
