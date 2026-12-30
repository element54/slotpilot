# Placeholders

Texts of your own can show values that SlotPilot fills in: the free texts and signature captions of a [certificate design](certificate-format.md), and the `text` block of a [layout](../race-control/own-layouts.md#placeholders-in-a-text). Both write placeholders the same way; each has its own list of what it can show, and names that both have mean the same in both.

## How to write them

| You write | It shows |
|---|---|
| `{name}` | a value, e.g. `{location}` for the track's name |
| `{name\|format}` | the value in another form, e.g. `{date\|short}`; each value has its own list of forms |
| `{t:word}` | a word in the language of the page or the display, e.g. `{t:lap}` for "Lap" or "Runde" |
| `{{` and `}}` | a brace itself |

There are no conditions or loops. A text may have several lines: a line whose placeholders are all empty is left out, and the lines after it move up. A line with words or plain text only always stays.

What happens to a placeholder that is not on the list, or a brace without its partner, depends on where it is: a certificate design with one does not load (`unknown_placeholder`); a race view shows the whole text as written, and the layout editor says what is wrong.

## On certificates

| Placeholder | Shows |
|---|---|
| `{place}` | the place, e.g. "1st"; `{place\|number}` its number alone, "1" |
| `{name}` | the driver's or the team's name |
| `{drivers}` | a team's drivers, joined by " · "; `{drivers\|comma}` joins them by ", ". Empty for a driver alone |
| `{car}` | the car, empty if it is not known |
| `{run}` | what the run was |
| `{event}`, `{location}`, `{date}` | the event, where and when, as set for the certificates: by default the name of the race (else the race profile's), the track profile's name and the day of the run |
| `{location_date}` | where and when in one, "Club track, June 13, 2026", or the one of them there is; `{location_date\|dot}` joins them by " · " |
| `{event_run}` | the event and the run in one, "Summer Cup · Race", or the one of them there is; `{event_run\|slash}` joins them by " / ", `{event_run\|dash}` by " — " |
| `{signature}` | the signature's caption, e.g. "Race control" |
| `{t:word}` | a word in the language of the page: `title` ("Certificate"), `place` ("Place"), `placing`, `date`, `awarded_to` ("is awarded to"), `driven_by`, `cheer` ("Great driving!"), `result`, `slot_car_race`, `where_when` ("Place & date"), `where_when_short` ("Place, date"), `document`, `race`, `driver`, `team`, `entrant` ("Driver" or "Team", as the certificate is for one or the other), `confirmed` |

For example `{t:awarded_to}`, `{name}` and `{drivers|comma}` on three lines show two lines for a driver alone and three for a team.

## In race views

The values follow the race as it runs; the time of day and the date follow the display's clock.

| Placeholder | Shows |
|---|---|
| `{session}` | what runs and the heat on show, as the head of the TV big screen says it: "Lap race · 40 laps · Heat 3" |
| `{kind}` | the kind of run: "Race", "Practice", "Qualifying" or "Mini race" |
| `{heat}` | the heat on show, "Heat 3", or between heats "Next: Heat 4"; in a qualifying in groups the group, "Group 2 of 3", or one at a time the driver; empty where everyone drives at once |
| `{event}` | the name race control gave the race, else the race profile's name, as a certificate's event is by default. A name given only after the start shows from the next pause or the end. A preview and a replay show the race profile's name |
| `{location}` | the track profile's name, as a certificate's place is by default |
| `{evening}` | the name of the race evening under way; empty without one |
| `{lap}` | the leader's lap, as the block `laps` counts it |
| `{laps}`, `{laps_left}` | the laps to drive and the laps still to go; empty unless the race is over laps |
| `{clock}` | the race clock as the block `clock` shows it: the time left where the run has a time limit, else the time driven |
| `{time_driven}` | the time driven so far, with tenths: "01:23.4" |
| `{time_left}` | the time left in whole seconds: "08:37"; empty without a time limit |
| `{time_of_day}` | the time of day, as the display's language writes it; `{time_of_day\|seconds}` with the seconds |
| `{date}` | today's date, "December 19, 2026"; `{date\|short}` shorter, "Dec 19, 2026", `{date\|weekday}` with the day of the week, "Sat, Dec 19" |
| `{leader}` | the leader's name: the team's, else the driver's, else the lane's; empty before the first lap |
| `{fastest_lap}`, `{fastest_driver}` | the fastest lap of the run so far, "4.321", and who drove it, named as the leader; empty before the first lap |
| `{weather}` | "Rain", or a change of weather coming, "Dry in 12 s"; empty while it is dry and nothing comes |
| `{t:word}` | a word in the language of the display: `lap` ("Lap"), `laps` ("Laps"), `laps_to_go` ("Laps to go"), `time` ("Time"), `time_left` ("Time left"), `best_lap` ("Best lap"), `fastest_lap` ("Fastest lap"), `leader` ("Leader"), `heat` ("Heat"), `track` ("Track"), `time_of_day` ("Time of day"), `date` ("Date"), `weather` ("Weather"), `race` ("Race"), `driver` ("Driver"), `team` ("Team") |

For example `{session}`, `{t:lap} {lap} / {laps}` and `{weather}` on three lines show what runs and the lap, and a third line only while it rains or the weather changes.
