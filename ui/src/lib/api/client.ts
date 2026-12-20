// The client of the service's JSON HTTP API with the requests of every
// area: each area's requests are a class that extends the previous
// area's, from `ApiBase` (request.ts) to `ControllersApi`.

import { ControllersApi } from './controllers';

/** A method per request the UI makes. */
export class Api extends ControllersApi {}
