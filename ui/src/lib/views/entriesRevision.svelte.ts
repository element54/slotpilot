// The revision of the directory's entries (directory.ts) as state: the
// directory reads it in each lookup and counts it up when the entries of
// packages change, so that everything the UI derives from a lookup is
// derived again, while the lookups themselves stay synchronous plain
// functions. See docs/development/views.md, "Entries of packages".

class EntriesRevision {
  /** Counts up with each change of the entries. */
  current = $state(0);
}

/** The revision of the directory's entries. */
export const entriesRevision = new EntriesRevision();
