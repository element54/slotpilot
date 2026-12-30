# The package of a series

One ZIP file takes a race series to another SlotPilot, with everything needed to go on with it there: its rules, its race days planned and driven, the drivers, cars and teams they name, every result and the tracks. The code is `series_package/` in the store, and `foreign_tracks.rs` for the tracks of others:

- `mod.rs`: the format as types, the names of its files, and the limits, which hold for writing and reading;
- `document.rs`: the results in it;
- `here.rs`: what this installation has, in the form of the format;
- `write.rs`: writing one;
- `read.rs` and `check.rs`: reading one that was uploaded, trusting nothing in it;
- `matching.rs`: who of it is whom here;
- `plan.rs` and `differences.rs`: what taking it over changes here, and what differs where a choice is needed;
- `plan/counted.rs`: which results count for a race day where one was deleted;
- `in_heats.rs`: what of the results of a race in heats only follows from its heats;
- `apply.rs` and `pending.rs`: taking it over, and the files that change with the database;
- `answers.rs`: what the API says about all that.

`schemas/slotpilot.series-package.v1.schema.json` describes `package.json`; `tests/schema.rs` holds it to the types and the limits.

`pnpm series-test` sends a series round three running installations ([The series test](releasing.md#the-series-test)): run it after changing anything here.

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
- **An `Item`** (series, day, driver, car, team, result) has what is said about it, `uuid`, `further_uuids`, `versions` and `changed_at`, apart from its `content`. The [hash](users-and-api.md#uuids-changes-and-deletions) is that of `content`, exactly as it is in the file. That of a result in heats leaves out what only follows from the heats ([Races in heats](#races-in-heats)). A field added later has to be left out while it has its default; `the_hash_of_a_content_stays_what_it_was` fails otherwise.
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

`POST /api/series/{id}/package` in `series_api.rs` gives it to race control, not to everybody as the exports of a series and a result: it has birth dates. It is `POST` since the versions it notes are a change, which `same_origin_only` keeps from pages of other sites. `App::write_series_package` holds the lock of the backups (`backup_lock`), so no restore changes the database in between, and only one package is made at a time.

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

A match stays: the UUIDs there become further ones of the item here. `DELETE /api/drivers/{id}/connections` (also for cars and teams) takes them away after a wrong match, so the next package asks again. It does not undo what was taken over, and somebody who came here as new has the UUID there as their own, which stays.

**A match taken back** stays known as such (`disconnect`, the table `dropped_uuids`). Other installations may have learned of it and go on saying that both are one, also by the UUID of the one here. So whoever comes with a dropped UUID is never matched with the one it was dropped from, whatever other UUID they have in common: that one is a candidate, and a choice is needed.

- **The same after all**: the UUIDs are back, and nothing is noted any more.
- **Somebody else or a new one**: that one gets the UUIDs nobody here has as their own, and is found by them the next time. A new one whose UUID in the package is that of the one here gets the first of the others as its own (`Who::own`). What the package says of them is about that one: a UUID in a package is of one item only.
- **What came from elsewhere follows** (`answered.rs`): whatever of the package named the one here, though the package means the other, names the other from now on, all of it and also where nothing else changed. That is so in the import whose choice says it; later ones find it done. It is no conflict, whatever else becomes of the item.
- **What was driven here stays**: a result of here goes on naming whom it named, also when a correction made elsewhere is taken. The entrants of its race day and of the series, the members of a team and the usual car of a driver stay with it, if a result driven here (of the day, of the series, or with both) names the one here. The entrants of a series then do not name the other one, who is in its results all the same.
- **Compared as if both were one**: where the one here stays, the package is read as if it meant that one, so that hashes and versions agree and the same package again is `unchanged`. For that `dropped_uuids` also keeps the UUIDs a choice took from somebody (`asks` 0): nobody is asked about these.
- **Two in the package as well**: the one with the UUID here is that one, and nobody has to be asked about the other.

## What it changes here

`plan.rs` works out what taking a package over with some choices does, without writing anything: for the preview, on a copy of the database, and again for the import, which does just that. The `state` of a preview is the hash of all it says, of everything it looked at here and of the choices; the import makes the plan anew and is refused if the state is another one (`Outdated`).

**Said in the names of here, then compared.** Every UUID of the package is replaced by the one the same thing has here (`Names`), and the content that comes out is compared with what is here by `changed_where` ([Versions](users-and-api.md#uuids-changes-and-deletions)):

| Changed | Status | What happens |
|---|---|---|
| nowhere | `unchanged` | the versions of both are joined |
| there | `updated` | theirs is taken |
| here | `kept` (`newer_here`) | ours stays, and is a newer version for the others |
| on both sides | `conflict` | the side chosen is taken, else the one changed last, else ours; it becomes a new version, so the other side takes it unasked |
| | `new` | it is made here with the UUID of the package as its own |
| | `deleted` | it was deleted here: not taken unless chosen |

- **Two made apart** (`have_met` says they never had a version in common) complete each other: a birth date, a photo or a usual car only one of them has is no difference, and a driver is a guest only if both say so. Only what both have otherwise is a conflict.
- **What goes together**: a result comes with its race day, and is left out with it. Whoever a field or a result taken over names comes along, and so do the drivers of a team and the usual car of a driver; they are `required`, and leaving them out has no effect.
- **Somebody deleted here** and not taken back is left out of the fields and teams of the package, as everywhere. Results go on naming them, by the id they had. Taken back they get that id again (`create_driver_as`).
- **A race day** knows how far it is: driven, with a race assigned, or planned. The further one wins (`driven_here`), only two equally far are compared. One that is of another series here, or was taken out of this one, stays as it is (`not_in_series`).
- **Which result counts** for a day, once one was deleted, is decided where it was driven ([Deleted results](#deleted-results)).
- **A race profile** with a UUID known here is never changed. One not known but with the content of one here becomes that one (`profile_aliases`), so both keep their UUID and the plans of the series still compare as the same. Else it is a new file, under a free name and id; until it is taken over, plans name it by its UUID.
- **Results**: a new one is saved as imported, under the run it is of. One driven here stays one of here when a correction made elsewhere is taken: it keeps its track, its race profile and who gave which command. It is found by its UUID, else by its run, kind, heat and start.
- **Results of before 0.4.0, brought in one by one**, have a run of their own (`import-…`). One is taken for a result of the package only if it is the same but for the names and ids bringing it in replaced (`same_run`); it then takes the place of a new one (`results_replaced`). One of the same kind and start that is not is left alone and told of (`similar_results`).
- **Two copies of a data folder made before 0.4.0** each gave the same series other UUIDs. A series of the same name with a run of the package is therefore the same one, and so are its days with the same runs, or while planned with the same name and date.

### Deleted results

A package does not say that a result was deleted: it is missing, though its day names the run, and no longer counts for the day. Taken as a change like any other, a deletion at one club would take the points at all of them. So `counted` settles the race and the qualifying of a day before its two states are compared, by where the result was driven:

| The result that counts here is missing there, and was driven | What happens |
|---|---|
| here | it goes on counting here |
| at a third track | the same: the package cannot say what was decided there |
| where the package was written | it counts no more here either, unless the package is an old one (`is_newer_here`) |

- **Told**: the day is `kept` (`deleted_there`), or takes what else changed of it, and the note `still_count` counts such results. Nobody is asked about it.
- **The versions** go on as if both had the same day, since every club puts its own in the place again. So the day settles in both directions, and one version of a day may have a result that counts at one club and not at another.
- **Who wrote the package** is told by its tracks: those with a profile there are as of when it was written (`has_track_of_writer`). A result whose track nobody knows goes by the versions.
- **A club that never had the result**, because the day came from where it was deleted, gets it from the package of the club that drove it.
- **Deleted here** it stays so, whoever sends it, until somebody takes it back. The result itself stays wherever it was, when only its day no longer counts it.
- **Taken out of the series by hand**, and not deleted, it is still in the package, and that goes to all as any other change.
- **A limit**: a third club that hears of a deletion at the track that drove it only through one that deleted the result too, keeps it until a package comes from that track itself. With four clubs there may be a conflict instead, if the third one knows of another deletion than the club between.

`whoever_deletes_a_race_only_the_club_that_drove_it_decides_for_all` has three clubs delete results and pass packages on at random.

### Races in heats

A penalty in one heat changes several results of the run: the overall result and the standings after that heat and later ones ([The overall result follows its heats](results.md#the-overall-result-follows-its-heats)). Only the heat was changed by somebody, the others follow from it.

- **The versions go by what somebody changed.** The hash of a result (`given`) leaves out the standings after a heat, and of the overall result the order, the figures and the duels. Its own disqualifications, its name and its certificate texts are in the hash. So two clubs that each changed another heat have no conflict in the overall result, only two that changed the same heat, or the overall result itself.
- **What follows is worked out anew** (`settle_heats` in `overall.rs`), once each result of the run has its side:
  1. If everything that is here then is as it was on one of the two sides, and that side's overall result is what its heats give, it is taken as it is. If both are, the smaller text of the two, so that a rounded millisecond does not go back and forth.
  2. Else it is worked out from the side whose overall result is what its heats give, with the difference the other heats make.
  3. If neither is (a heat is missing, or an older version had other rules), that of the side everything is as on now stays, else the one there was.
- **In the preview** a result that changes only by this is `updated`, with the places that differ, also where its own versions would say `unchanged` or `kept`. Nobody is asked about it. It keeps its versions and the time of its change.
- **Results of the run that the package does not have**, as they were deleted there, follow too (`Plan::further_results`).

`whatever_two_clubs_change_they_end_up_with_the_same` changes heats and the overall result at two clubs at random, sends packages back and forth and holds both to the same results, which fit their heats.

## Taking it over

`take_over_package` writes the plan in one transaction, in this order: cars, drivers and teams, race profiles, tracks, the series, the results, the race days. Then come the versions, whose hashes are made of what is here by then with the functions of `Here`, and last the times of the changes, which every write before set to now.

**Files** cannot be part of a transaction. New photos, melodies, logos and race profiles are first written to the hidden folder `.series-package-files` in the data folder, and where each belongs is noted in the table `pending_files`, in the same transaction. After it `finish_pending_files` puts them in their place, one after the other, and again before the service reads anything at its next start. So whenever it ends:

- before the transaction does, the folder goes at the next start, and no file was touched;
- after it, everything is taken over, and the files still missing get there at the next start.

`App::take_over_series_package` holds the session in setup and the lock of the backups, makes a backup as before any other import, and reads the profiles and the roster anew afterwards.

`apply/tests.rs` tells it as stories between clubs: a series that comes to a second and on to a third one, a race day driven elsewhere that comes home, a choice each way, and a failure at each step that leaves every table and file as it was.

## Tracks of other installations

`foreign_tracks` has what is known here of a track without a profile here: UUID, name, lanes with name, colour and length, and `as_of`, when its own installation said so. Its logo is `photos/tracks/<uuid>.<ext>` (`Photos::foreign_tracks`), so backups hold it; `GET /api/foreign-tracks/{uuid}/logo` serves it, and `App::track_logo` gives the address to the results, race days and replays on that track.

- **A race day on one** names it in `foreign_track`, a column of `evenings` and of `series_rounds` beside `track_id`, which names profiles here only. At most one of the two is set, and what the evening has of its own comes before the round's. The API gives `foreign_track` with UUID and name, and `track` is then `null`.
- **Changing the day**: a `track` takes the place of the foreign one. Without `track`, `foreign_track` chooses one known here by its UUID, `null` takes it away, and if it is missing the day stays on it. So a client that does not know the field loses nothing. A day that begins is on the track chosen in setup.
- **A later state replaces an earlier one** (`keep_foreign_track`), by `as_of`: a package holds the foreign tracks its writer knows too, so a third club sees the name and logo of the first one's.
- **A profile here wins** (`note_profiles`): a foreign track whose UUID a track profile has now becomes that profile, for all its days, and is forgotten. For the days that is no change.
- **It goes** (`forget_unused_foreign_tracks`) when no race day and no result is on it any more. That is looked for when a race day, a round or a series is deleted, when the profiles are read anew and when the service starts, so after deleting only a result it stays until then.

`note_profiles` also remembers the UUID and name of every profile that was ever here (`known_profiles`), and a trigger which UUID a deleted driver, car or team had (`former_items`): results and plans go on naming both by their ids. Without it, deleting a race profile would change what the plan of a series says to others, and the series would count as changed. `App` calls it whenever it reads the profile files.
