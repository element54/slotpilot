# Announcements and tones

This page helps you set up what the displays say and play: who speaks, which events, the voices and their pronunciation.

- [Speech output settings](#speech-output-settings): [who speaks](#who-speaks), [speech on Windows](#speech-on-windows) and [which events](#which-events)
- [Installing voices](#installing-voices), [pronunciation](#pronunciation) and [testing](#testing)
- [Signal tones](#signal-tones)

A display with sound speaks race events, e.g. "fastest lap", a lead change, the final lap, low fuel or the best start with its reaction time (see [Reaction times](start-lights.md#reaction-times)), each lane's own green in a [pursuit race](race-formats.md#racing-it), and plays a short tone for many of them. Each event also shows as a short text notice in the views.

Announcements call drivers by their spoken name, else by their first name (see [Drivers, cars and teams](drivers-cars-teams.md)).

The service makes the voices offline with Piper or eSpeak NG, or the display's browser speaks. When several announcements wait, a newer one drops those it makes needless, such as an older best lap.

## Speech output settings

Administrators set the speech output for every display under **Admin** → **Appearance & output** → **Speech output**. Its tabs are **General**, **Events**, **Pronunciation**, **Piper voices** and **Test**. Click **Save** to keep changes on the first three.

![The General tab of the speech output settings: the switch for announcements, the table of who speaks them in order, and the cache with the announcements kept and prepared ahead.](../images/race-control/speech-settings.png)

### Who speaks

On the **General** tab, **Speak announcements** switches the speech of every display on or off. Text notices, signal tones and the start lights' tones stay as each display has them in any case.

The table **Who speaks, in order** lists who may speak. Each display takes the first entry that is on and speaks its language. If that entry has no voice, fails or takes too long, the next one speaks. If none can, the display stays silent.

A new installation has three entries, each for all languages: Piper, then eSpeak NG, then the browser.

| Kind | Who speaks |
|---|---|
| **Piper** | The service, offline, in a natural voice. Needs Piper and a [voice](#installing-voices) for the language. |
| **eSpeak NG** | The service, offline. Speaks every language without installing voices, but sounds plainer. |
| **Browser** | Each display's browser, in its default voice for the language; depending on the browser also over the internet. Spares a weak computer running the service. |

To change the table:

- **Add an entry**: choose the kind and the language (**All languages** or a certain one), for Piper also the voice, then click **Apply**. **Automatic** takes the first Piper voice installed for the language, by file name. A certain voice needs a certain language.
- The arrows move an entry up or down.
- The box in the column **On** switches an entry off without deleting it.
- The buttons at the end of a row let you listen to a sample in this browser, edit the entry or delete it.

Nothing applies to the displays until you click **Save**. Apply or cancel an entry you are editing first.

The column **Status** says how each entry does:

| Status | Meaning |
|---|---|
| ready | It can speak. |
| ready for German, no voice for English | An entry for all languages has a Piper voice for some of them only. |
| skipped: same voice as place 1 | The entry at that place is on and speaks with the same voice. If it fails, asking the same voice again would only take time. The entry is used once the other one is off or its voice is missing. For an entry for all languages the status names the languages. |
| Piper not found, eSpeak NG not found | The program is not installed on the service's computer, or not found. |
| voice missing | The voice chosen was deleted. The entry speaks again once the voice is back. |
| no voice installed | No Piper voice of the language is installed. |
| paused after errors | It failed or took too long three times in a row, and also when SlotPilot then had it say a short text to check. It is skipped until such a check goes well; SlotPilot repeats it every minute. What the entry spoke before and is still kept comes all the same. |
| depends on the display | Only the display knows whether its browser can speak. |

**Next entry speaks after (seconds)** is how long an entry may take, 1 to 15 seconds, 5 unless changed. Raise it if a slow computer often speaks in the voice of the next entry. The last entry that can speak on a display always has up to 15 seconds, as nobody would speak in its place.

The first three entries that can speak on a display always have their turn, so with 5 seconds the third speaks after about 10 seconds if the two before it are too slow. An entry after them speaks only if those before it failed early enough: a late announcement is worse than none.

> **Note:** Without Piper on the service's computer, the next entry simply speaks; you need not delete the entry. Restart SlotPilot after installing Piper or eSpeak NG. Set `SLOTPILOT_PIPER` or `SLOTPILOT_ESPEAK` if they are installed but not found (see [Running the service in a console](../operations/service-and-tray.md#running-the-service-in-a-console)).

Also on the **General** tab:

- **Prepare announcements ahead** (on by default): in the background, the service prepares every announcement without a lap time for the drivers on the lanes, so announcements rarely wait during a run. One that was still not ready in time is made afterwards, for the next time it is said. Announcements with lap times are not kept.
  They are prepared in the voice of the first entry that can speak the language. Where the browser comes first, there is nothing to prepare.
- How many announcements are kept, how far the preparation is, and **Clear the cache**.

### Speech on Windows

The installer brings neither Piper nor eSpeak NG. You have three choices, which you can also combine in the table:

- **The browser** needs nothing installed on the service's computer. How it sounds, and whether it needs the internet, depends on the browser of each display.
- **eSpeak NG**: install it with its own installer. SlotPilot finds it in the folder `eSpeak NG` below `Program Files` or as `espeak-ng.exe` on the `PATH`; otherwise set `SLOTPILOT_ESPEAK` to the program with its full path.
- **Piper**: there is no Piper for Windows from SlotPilot, and the **Piper voices** tab installs voices only, not the program. If you have a Piper program of your own, SlotPilot uses it as `piper.exe` on the `PATH`, or as the program `SLOTPILOT_PIPER` names with its full path. It must take the options `--model` and `--output_file` and read the text from its standard input. Name the program itself, not a script or another program that starts it: on Windows SlotPilot can stop only the program it started, so a Piper that is too slow would run on in the background.

After installing a program or setting a variable, choose **Quit** in the tray's menu and start **SlotPilot** again. The **Status** column then says whether the program was found, and the button **Listen** in its row plays a sample.

### Which events

On the **Events** tab:

- Switch an event's **Spoken** off to mute it on every display, even where a display chose it. Its text notice and tone stay.
- **Short form** speaks only the drivers' names, without times, positions or numbers (e.g. "Max fastest lap").
- **All on**, **All off**, **All short** and **All long** change all at once.

## Installing voices

Piper voices are installed on the **Piper voices** tab. There is nothing to save; open displays use a new voice at once:

- **From the internet**: click **Load the voice list**, then **Download** beside a voice.
  - The service downloads it from the official Piper voice collection and checks it, so its computer needs internet for that.
  - You may close the download window with **Continue in the background**.
  - Only the voices of the UI's languages are offered.
  - The environment variable `SLOTPILOT_VOICES_URL` names another source (see [Running the service in a console](../operations/service-and-tray.md#running-the-service-in-a-console)).
- **Upload**, for a service without internet:
  1. Click **Choose files …**.
  2. Choose a voice's model (`<name>.onnx`) and its config (`<name>.onnx.json`) together.
  3. Click **Upload voice**. The language comes from the config.
- **Installed Piper voices** lists them, each with **Delete** (the bin). An entry of the table that names a deleted voice stays, and is skipped until the voice is installed again.

Voices go into the data folder under `voices/<language>/`; models put there by hand are found within half a minute, without a restart. A voice speaks only once Piper itself is installed.

## Pronunciation

On the **Pronunciation** tab, give words that Piper reads wrong a spelling that sounds right, per language, e.g. "Chaos" written as "Kaos" in German:

1. Click **Add a word**.
2. Choose the language.
3. Enter the **Word** and how it is **Written for Piper**.

It applies to whole words in every announcement, names too. The texts on screen stay as they are, and eSpeak NG and the browser speak the original text. The button beside a word speaks it in the voice of the first Piper entry for its language.

German comes with a few words set until you save a list of your own.

## Testing

On the **Test** tab, this browser speaks as a display does: it goes through the saved table until an entry speaks.

1. Choose the **Language**.
2. Choose an **Announcement**, or **Your own text** and type it.
3. Click **Speak** (**Ctrl** + **Enter** in the text field). **Stop** ends the test.

Then it says who spoke. The list below shows each entry of the table: how long it took, and why it did not speak.

| Result | Meaning |
|---|---|
| spoke | This entry spoke. |
| too slow, broken off | It was not done within the time of **Next entry speaks after (seconds)**, or 15 seconds as the last entry that can speak. |
| failed | The program ended with an error, or the browser failed or did not begin in time. |
| paused after errors, skipped | It failed or took too long several times in a row, and is skipped until it speaks again. SlotPilot checks that every minute. |
| Piper not found, voice missing, no voice installed, skipped: same voice as place 1 | As in the column **Status** on the **General** tab. |
| only for German, switched off | It is not for the language chosen, or not on. |
| not asked | An entry before it spoke, or the test ended before its turn. |
| not asked any more, too late | The entries before it took too long together. The first three always have their turn. |

If the last entry that can speak took longer than **Next entry speaks after (seconds)**, the result says so: a display waits that long only where nobody else can speak.

Changes on the other tabs count only once saved; the tab says so while there are any. To hear a single entry before saving, use the listen button in its row on the **General** tab.

> **Note:** Texts spoken before come from the cache at once, so choose another announcement or type a new text to see how long an entry takes. Errors of Piper and eSpeak NG count as in a race: after three in a row SlotPilot checks the entry with a short text of its own, and pauses it on the displays too if that fails.

## Signal tones

Tones are made by each display's browser and need no voice. They are chosen per display, apart from speech, under **Sound** in **Set up a display** (see [Sound on a display](race-views.md#sound-on-a-display)).

> **Note:** **Speak announcements** switched off, or an event muted on the **Events** tab, silences the speech only, never the tones or the start lights' beeps.
