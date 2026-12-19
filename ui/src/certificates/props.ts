import type { CertificateTexts } from '../lib/api';
import type { Certificate } from '../lib/certificates';
import type { Language, MessageKey, Params } from '../lib/i18n';

/** What every certificate design gets. The images are addresses, `null`
 * when there is none (any more); each design shows those it has a place
 * for, and keeps no room for one missing. */
export interface DesignProps {
  certificate: Certificate;
  texts: CertificateTexts;
  subtitle: string;
  /** The driver's photo. */
  photo: string | null;
  /** The car's image. */
  carImage: string | null;
  /** The logo: the first that loads of the design's own, the logo for
   * printouts, the track profile's, the light logo of the display's theme
   * and SlotPilot's (lib/printLogo.ts); `null` while it loads. */
  logo: string | null;
  language: Language;
  t: (key: MessageKey, params?: Params) => string;
}
