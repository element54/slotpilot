// Certificate designs of one's own.

import { type PackageTarget, partPath } from './extensions';
import type { Schemas } from './schemas';
import { ThemesApi } from './themes';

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
function certificateFilePath(id: string, path: string): string {
  const parts = path.split('/').map(encodeURIComponent).join('/');
  return `/api/certificate-designs/${partPath(id)}/files/${parts}`;
}

export class CertificateDesignsApi extends ThemesApi {
  /** The certificate designs of one's own (anyone), sorted by id, those
   * with a problem too; the designs built into the UI are not listed. */
  certificateDesigns(): Promise<CertificateDesignSummary[]> {
    return this.request('GET', '/api/certificate-designs');
  }

  /** The certificate design of one's own `id` as the UI draws it (anyone);
   * `unknown_certificate_design` if there is none,
   * `certificate_design_unusable` if it has a problem. */
  certificateDesign(id: string): Promise<CertificateDesignDetail> {
    return this.request('GET', `/api/certificate-designs/${partPath(id)}`);
  }

  /** Makes a certificate design named `name` (administrators): the
   * starter layout, or a copy of the design of one's own `copyOf` with its
   * design and files (`unknown_certificate_design` if there is none,
   * `certificate_design_unusable` if it has a problem), in the package
   * `target` says (a new one named as the design without it); its id comes
   * from the name. */
  createCertificateDesign(
    name: string,
    copyOf?: string | null,
    target?: PackageTarget,
  ): Promise<CertificateDesignDetail> {
    const body: NewCertificateDesign = {
      name,
      ...(copyOf ? { copy_of: copyOf } : {}),
      ...(target ? { package: target } : {}),
    };
    return this.request('POST', '/api/certificate-designs', body);
  }

  /** Replaces the name and the whole design of the certificate design `id`
   * (administrators); the files it no longer names are removed.
   * `certificate_design_invalid` with `details.field` (`name`,
   * `design.fields[3].x`) for a value against the rules. */
  updateCertificateDesign(
    id: string,
    change: CertificateDesignChange,
  ): Promise<CertificateDesignDetail> {
    return this.request(
      'PUT',
      `/api/certificate-designs/${partPath(id)}`,
      change satisfies CertificateDesignChange,
    );
  }

  /** Puts `file` into the certificate design `id` at `path`
   * (administrators), e.g. `images/frame.svg` or `fonts/club-0.woff2`: an
   * image or a font whose content fits the extension. The design names it
   * with `updateCertificateDesign` after; until then the answer's `files`
   * do not list it. */
  putCertificateFile(id: string, path: string, file: Blob): Promise<CertificateDesignDetail> {
    return this.send('PUT', certificateFilePath(id, path), {
      headers: { 'Content-Type': file.type || 'application/octet-stream' },
      body: file,
    });
  }

  /** Takes the file at `path` out of the certificate design `id`
   * (administrators); one the design still names is refused with
   * `certificate_design_invalid`, `reason` `missing_file`. */
  deleteCertificateFile(id: string, path: string): Promise<CertificateDesignDetail> {
    return this.request('DELETE', certificateFilePath(id, path));
  }
}
