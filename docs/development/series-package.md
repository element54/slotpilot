# The package of a series

One ZIP file takes a race series to another SlotPilot, with everything needed to go on with it there: its rules, its race days planned and driven, the drivers, cars and teams they name, every result and the tracks. The code is `series_package/` in the store, and `foreign_tracks.rs` for the tracks of others:

- `mod.rs`: the format as types, the names of its files, and the limits, which hold for writing and reading;
- `document.rs`: the results in it;
- `here.rs`: what this installation has, in the form of the format;
- `write.rs`: writing one;
- `read.rs` and `check.rs`: reading one that was uploaded, trusting nothing in it;
- `matching.rs`: who of it is whom here;
- `answers.rs`: what the API says about all that.

`schemas/slotpilot.series-package.v1.schema.json` describes `package.json`; `tests/schema.rs` holds it to the types and the limits.

## The format

| File | Content |
|---|---|
| `package.json` | `SeriesPackage`: format and version, when and by which SlotPilot it was written, the series, its days, the drivers, cars, teams and results, the tracks, the race profiles |
| `results/<uuid>.json` | a result, in the format `slotpilot.result` but for the ids |
| `race-profiles/<uuid>.json` | a race profile the plans or days name, in the format `slotpilot.race` |
| `photos/<sha256>.<ext>`, `melodies/<sha256>.<ext>` | the photos and melodies of the drivers, cars and teams |
| `track-logos/<uuid>.<ext>` | the logos of the tracks |

- **Names are UUIDs.** An id of the database or the file name of a profile means something else on another installation: `standard` is a track on each. So neither is anywhere in a package.
- **A UUID may name what the package does not have**, a driver or a race profile deleted where it was written. Who knows it goes on with it. `null` stands where nobody knows any more: a driver deleted before there were UUIDs.
- **An `Item`** (series, day, driver, car, team, result) has what is said about it, `uuid`, `further_uuids`, `versions` and `changed_at`, apart from its `content`. The [hash](users-and-api.md#uuids-changes-and-deletions) is that of `content`, exactly as it is in the file. A field added later has to be left out while it has its default; `the_hash_of_a_content_stays_what_it_was` fails otherwise.
- **A photo or melody** is named by the hash of its bytes, so the content says whether it changed, and one used twice is there once.
- **The days** come in the order of the series, the results in the order they were saved. Neither order can be told from the content, so whoever adds them does it in that order.
- **What a day does not say**: without `entrants` or `plan` it follows the series. Once it was driven, `driven` has its sections, and a missing `entrants` means that nobody knows who was in the field. `date` is the day planned only; the one shown for a driven day without it is that of its start.
- **Runs**: a run id is random and the same everywhere. It ties the sections of a day to its results, and the heats of a race to each other.
- **Not in it**: the lap log, the certificate designs (the texts on the certificates of a result are), logins and everything about the wiring. Photos, melodies and birth dates are: the package is personal data.

### The results in it

A document is what an export of the result is, but for what would mean something else elsewhere (`document::pack`):

- The id of a driver, car or team is a number that holds in this document only: its place, from 1, in the lists `drivers`, `cars` and `teams` of its `ResultContent`. 0 stays 0, nobody known. `map_ids` visits every place of a result that has such an id; a new one belongs there.
- `track.id` and `race_profile.id` are the UUID of the profile, or empty if it is not known. `track.uuid` and `track.lanes` are as everywhere ([The track of a result](results.md#the-track-of-a-result)).
- The events do not say who gave a command, which is a login, nor which device they came from.

## Writing one

`write_series_package` writes it, given the data folder, the database, the series and where to. It takes the database twice for a short time, so a race goes on while the results are read and packed:

1. **Taking**: everything the package is made of is read in one transaction, so it is of one moment. The documents of the results go into a hidden folder as they are, since they may be large. The UUIDs of everything are `Here`, whose functions make the contents; whoever reads a package makes the content of an item here with the same ones, to compare it.
2. **Packing**: each result is read, made a document of a package and packed, then the photos, melodies, logos and race profiles. A result nobody can read is left out, with a line in the log; the day goes on naming it.
3. **Versions**: `versions_to_send` for every item, in one transaction, also for one deleted meanwhile. `package.json` is packed last, since it names them.

- **Refused** (`UnderWay`) while a race day of the series is open: it would go half driven. Also beyond one of the limits (`TooLarge`).
- **What goes along**: the drivers, cars and teams the series, its days and its results name, the members of those teams and the cars those drivers usually drive. Not the whole club.
- **All results of the runs** its days name go along, the heats of a race as well as the whole, and those of a run whose result was assigned by hand. A run that was repeated counts no more and stays here.
- **A result of before 0.4.0** has no UUID and no lanes for its track: it gets those of its profile. If the profile has fewer lanes now than were driven on, it gets none.
- **Tracks** are as their profile here has them, else as noted from another package, else as a result says.
- **Order**: lists without an order of their own are in that of the UUIDs, so two packages without a change in between differ only in when they were written.

`POST /api/series/{id}/package` in `series_api.rs` gives it to race control, not to everybody as the exports of a series and a result: it has birth dates. It is `POST` since the versions it notes are a change, which `same_origin_only` keeps from pages of other sites. `App::write_series_package` holds the lock of the backups (`backup_lock`), so no restore changes the database in between, and only one package is made at a time; reading one has to hold it too.

## Reading one

`ReadPackage::open` takes a package only if all of it is as the format says, and writes nothing anywhere. It is then kept as a file (`PackageUploads`) and read again for each result, photo and melody, so no package is ever in memory as a whole. In this order:

1. **The archive**: how many files its list has is read from its end (`zip_file_count`) before the list itself is. Two files of one name, a folder, a link, an encrypted file and one in no place of the format are refused, and so is one that says it is larger than it may be. What a file says of its size need not be true, so no more is unpacked than allowed.
2. **`package.json`**: `format` and `version` first, of whatever else it has, so that a newer version says so (`TooNew`). Then all of it (`check.rs`): the numbers of everything, each text by the limit of its field, dates and times, each UUID of one item only, nobody twice in a field. A UUID may name what is not there, as above.
3. **The files**: exactly those it names. Each by its hash, a photo as at an upload (`prepare`), a melody too, a race profile as a file of one, and a result by its JSON Schema (which the server has, so it hands in `is_result`), `foreign_result_fits` and `numbers_fit`.

An error names the file and what is wrong with it, never what stands there: that may be somebody's name or birth date. `a_damaged_package_is_refused_or_read` damages an archive and every value of `package.json` in turn; whatever comes, nothing panics.

## Who is who

The two installations may have made the same driver, car or team by hand before they met. `matching.rs` says who each of the package is here:

- **Known by a UUID**: its own one decides, else the further ones, if they name one here. Nothing is asked.
- **Of the same name** (as everywhere, whatever the case and the spaces): suggested, unless birth dates, or the maker, model or scale of a car, speak against it. Of several namesakes the one with the same birth date or the same car data is.
- **`open`**: several here may be it, or several of the package may be the same one here. Then a choice is needed; nothing is guessed, and two of a package never become one here.
- Nobody of that name: a new one. A choice may name anybody all the same.

## Tracks of other installations

`foreign_tracks` has what is known here of a track without a profile here: UUID, name, lanes with name, colour and length, and `as_of`, when its own installation said so. Its logo is `photos/tracks/<uuid>.<ext>` (`Photos::foreign_tracks`), so backups hold it.

- **A race day on one** names it in `foreign_track`, a column of `evenings` and of `series_rounds` beside `track_id`, which names profiles here only. At most one of the two is set, and what the evening has of its own comes before the round's. The API gives `foreign_track` with UUID and name, and `track` is then `null`.
- **Changing the day**: a `track` takes the place of the foreign one. Without `track`, `foreign_track` chooses one known here by its UUID, `null` takes it away, and if it is missing the day stays on it. So a client that does not know the field loses nothing. A day that begins is on the track chosen in setup.
- **A later state replaces an earlier one** (`keep_foreign_track`), by `as_of`: a package holds the foreign tracks its writer knows too, so a third club sees the name and logo of the first one's.
- **A profile here wins** (`note_profiles`): a foreign track whose UUID a track profile has now becomes that profile, for all its days, and is forgotten. For the days that is no change.
- **It goes** (`forget_unused_foreign_tracks`) when no race day and no result is on it any more. That is looked for when a race day, a round or a series is deleted, when the profiles are read anew and when the service starts, so after deleting only a result it stays until then.

`note_profiles` also remembers the UUID and name of every profile that was ever here (`known_profiles`), and a trigger which UUID a deleted driver, car or team had (`former_items`): results and plans go on naming both by their ids. Without it, deleting a race profile would change what the plan of a series says to others, and the series would count as changed. `App` calls it whenever it reads the profile files.
