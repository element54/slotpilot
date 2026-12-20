// The limits the service puts on what it takes, as far as the schema files
// and the OpenAPI specification do not state them: read from
// `schemas/slotpilot.limits.json`, which a Rust test keeps in step with the
// service (docs/development/testing.md, "The limits file"). Take a limit
// from here, never write its number out a second time.

import file from '../../../schemas/slotpilot.limits.json';

/** Each limit by its name in the file. */
export const limits: Readonly<Omit<typeof file, '$comment'>> = file;
