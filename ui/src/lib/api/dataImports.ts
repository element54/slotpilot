// Data imports: taking over the data of another race program. The formats
// describe themselves; the files go up one by one (`uploadFile`), and what
// is in them is chosen from before it is imported.

import type { Schemas } from './schemas';

/** A format data can be imported from, as it describes itself. */
export type SourceFormat = Schemas['ImportFormat'];
/** A file a format reads, and the one that belongs to it. */
export type SourceFile = Schemas['ImportFormatFile'];
/** The files sent, and which formats they fit. */
export type ImportUpload = Schemas['ImportUpload'];
export type SourceContent = Schemas['ImportContent'];
export type SourceName = Schemas['ImportName'];
export type SourceTrack = Schemas['ImportTrack'];
export type SourceRace = Schemas['ImportRace'];
export type DataImportPreview = Schemas['DataImportPreview'];
/** What to import, and as what. */
export type DataImportChoice = Schemas['ImportChoice'];
export type DataImportKind = Schemas['ImportKind'];
export type DataImportReport = Schemas['ImportReport'];
export type DataImportTally = Schemas['ImportTally'];
export type DataImportStatus = Schemas['ImportStatus'];
export type NameTarget = Schemas['NameTarget'];
export type TrackTarget = Schemas['TrackTarget'];
/** An import made. */
export type DataImport = Schemas['DataImport'];
export type DataImportDone = Schemas['ImportDone'];
export type DataImportProgress = Schemas['ImportProgressDto'];

export const DATA_IMPORTS_URL = '/api/data-imports';

/** Sends `body` to `url` (as `type`, by default just bytes) and tells how many of its bytes are gone; unlike
 * `fetch`, which cannot tell. Rejects when the service is not reached or
 * `signal` breaks it off. */
export type SendFile = (
  url: string,
  body: Blob,
  onsent: (bytes: number) => void,
  signal?: AbortSignal,
  type?: string,
) => Promise<Response>;

export const sendFile: SendFile = (url, body, onsent, signal, type = 'application/octet-stream') =>
  new Promise((resolve, reject) => {
    const request = new XMLHttpRequest();
    const failed = () => reject(new Error('the upload broke off'));
    request.open('POST', url);
    request.setRequestHeader('Content-Type', type);
    request.upload.onprogress = (event) => onsent(event.loaded);
    request.onload = () => resolve(new Response(request.responseText, { status: request.status }));
    request.onerror = failed;
    request.onabort = failed;
    signal?.addEventListener('abort', () => request.abort());
    if (signal?.aborted) failed();
    else request.send(body);
  });
