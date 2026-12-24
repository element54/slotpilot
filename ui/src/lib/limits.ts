// The limits the service puts on what it takes, as far as the schema files
// and the OpenAPI specification do not state them: read from
// `schemas/slotpilot.limits.json`, which a Rust test keeps in step with the
// service (docs/development/testing.md, "The limits file"). Take a limit
// from here, never write its number out a second time.

import file from '../../../schemas/slotpilot.limits.json';
import { localNumber, type LocalNumber } from './i18n';

/** Each limit by its name in the file. */
export const limits: Readonly<Omit<typeof file, '$comment'>> = file;

type LimitName = keyof typeof limits;

const MIB = 1024 * 1024;

/** The limits as the parameters of the texts that name them, each in the
 * notation of the text's language: `{lap_adjustment}` for a limit of the
 * file by its name, and sizes in MiB as `{…_mib}` (`{melody_mb}`, as the
 * texts call 2 MiB "2 MB") or in GiB as `{…_gib}`. Give them to `t` where
 * such a text is shown, so no text writes a limit out. */
export const limitParams: Readonly<
  Record<LimitName, LocalNumber> &
    Record<
      | 'melody_mb'
      | 'extension_unpacked_mib'
      | 'extension_font_mib'
      | 'extension_image_mib'
      | 'extension_text_mib'
      | 'import_file_mib'
      | 'import_total_gib',
      LocalNumber
    >
> = {
  ...(Object.fromEntries(
    Object.entries(limits).map(([name, value]) => [name, localNumber(value)]),
  ) as Record<LimitName, LocalNumber>),
  melody_mb: localNumber(limits.melody_bytes / MIB),
  extension_unpacked_mib: localNumber(limits.extension_unpacked_bytes / MIB),
  extension_font_mib: localNumber(limits.extension_font_bytes / MIB),
  extension_image_mib: localNumber(limits.extension_image_bytes / MIB),
  extension_text_mib: localNumber(limits.extension_text_bytes / MIB),
  import_file_mib: localNumber(limits.import_file_bytes / MIB),
  import_total_gib: localNumber(limits.import_total_bytes / MIB / 1024),
};
