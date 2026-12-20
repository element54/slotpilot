// Certificate designs of one's own.

import { type PackageTarget, partPath } from './extensions';
import type { Schemas } from './schemas';

/** A certificate design of one's own in the list: its page, or its
 * `problem` if it cannot be used. */
export type CertificateDesignSummary = Schemas['CertificateDesignSummary'];
/** A certificate design of one's own as the UI draws it: the design as its
 * manifest holds it (`design`, every default filled in, files as paths in
 * the package) and the address of each file by its path (`files`, `?v=`
 * changes with each file). */
export type CertificateDesignDetail = Schemas['CertificateDesignDetail'];
/** What a certificate design shows: page, paper, background, logo, fonts
 * and fields. */
export type CertificateLayout = Schemas['CertificateLayout'];
/** A field of a certificate design, told apart by `kind`. */
export type CertificateField = Schemas['CertificateField'];
export type CertificateFieldKind = CertificateField['kind'];
export type CertificatePage = Schemas['CertificatePage'];
export type CertificateFont = Schemas['CertificateFont'];
export type CertificateTextStyle = Schemas['CertificateTextStyle'];
export type CertificateFieldFont = Schemas['CertificateFieldFont'];
export type CertificateValuesStyle = Schemas['CertificateValuesStyle'];
export type CertificateBox = Schemas['CertificateBox'];
export type CertificateShadow = Schemas['CertificateShadow'];
export type CertificatePerValue = Schemas['CertificatePerValue'];
/** A certificate design to make: its name, maybe the id of a design of
 * one's own to copy (left out: the starter layout). */
export type NewCertificateDesign = Schemas['NewCertificateDesign'];
/** What a certificate design's name and design become, all at once; a
 * `CertificateDesignDetail` read is taken as it is. */
export type CertificateDesignChange = Schemas['CertificateDesignChange'];

/** Where administrators put or delete the file `path` of the
 * certificate design `id` (`<package>/<part>`). */
export function certificateFilePath(id: string, path: string): string {
  const parts = path.split('/').map(encodeURIComponent).join('/');
  return `/api/certificate-designs/${partPath(id)}/files/${parts}`;
}
