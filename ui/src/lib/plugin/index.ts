// What a plugin's code sees of SlotPilot: the types of the interface its
// views and blocks are given in the browser, and of the race data they
// read. Only types; `pnpm gen:plugin-types` (scripts/plugin-types.ts)
// makes the type file for plugins, ui/public/slotpilot-plugin.d.ts, from
// what this module exports and every type that names, the race data
// taken from the service's OpenAPI description. A later version adds the
// parts of plugins it runs besides (code in the service) here, beside
// these; see docs/development/plugins.md, "The type file".

export type {
  ViewModule,
  ViewHandle,
  ViewApi,
  ViewId,
  ViewSource,
  ViewReplay,
  ViewArea,
  ViewLanes,
  ViewLogEntry,
  ViewAnnouncement,
  ViewLook,
  ViewFormat,
  ViewPlugin,
  Text,
} from '../views/viewApi';
export type { BlockModule, BlockApi, BlockType } from '../views/blockApi';
export type { Snapshot, Status, Announcement } from '../protocol';
