import type { components } from '../api-types';

/** The components of the service's OpenAPI specification
 * (`schemas/openapi.json`), as `pnpm gen:api` made them into types. */
export type Schemas = components['schemas'];
