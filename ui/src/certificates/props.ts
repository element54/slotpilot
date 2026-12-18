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
  /** The logo: the logo for printouts, else the track profile's. */
  logo: string | null;
  language: Language;
  t: (key: MessageKey, params?: Params) => string;
}
