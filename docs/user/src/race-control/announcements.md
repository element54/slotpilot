# Announcements and tones

This page helps you set up what the displays say and play: who speaks, which events, the voices and their pronunciation.

- [Speech output settings](#speech-output-settings): who speaks, which events, which voice
- [Installing voices](#installing-voices), [pronunciation](#pronunciation) and [testing](#testing)
- [Signal tones](#signal-tones)

A display with sound speaks race events, e.g. "fastest lap", a lead change, the final lap, low fuel or the best start with its reaction time (see [Reaction times](start-lights.md#reaction-times)), each lane's own green in a [pursuit race](race-formats.md#racing-it), and plays a short tone for many of them. Each event also shows as a short text notice in the views.

Announcements call drivers by their spoken name, else by their first name (see [Drivers, cars and teams](drivers-cars-teams.md)).

The voices are made offline by the service with Piper or eSpeak NG, or by the display's browser. When several announcements wait, a newer one drops those it makes needless, such as an older best lap.

## Speech output settings

Administrators set the speech output for every display under **Admin** → **Appearance & output** → **Speech output**. Its tabs are **General**, **Events**, **Piper**, **Pronunciation**, **Install voices** and **Test**. Click **Save** to keep changes on the first four.

![The General tab of the speech output settings: who speaks the announcements, the cache with the announcements kept and prepared ahead, and Piper and eSpeak NG found by the service.](../images/race-control/speech-settings.png)

On the **General** tab, **Who speaks the announcements?** applies to every display:

| Choice | Who speaks |
|---|---|
| **Automatic** (default) | The service (Piper or eSpeak NG) if it has a voice for the display's language, else the display's browser. |
| **Service** | Only the service, offline. Without a voice for the language the display stays silent. |
| **Browser** | Each display's browser, in its default voice for the language; depending on the browser also over the internet. Spares a weak computer running the service. |
| **Off** | No display speaks. |

Text notices, signal tones and the start lights' tones stay as each display has them in any case.

Also on the **General** tab:

- **Prepare announcements ahead** (on by default): in the background, the service prepares every announcement without a lap time for the drivers on the lanes, so announcements rarely wait during a run. One that was still not ready in time is made afterwards, for the next time it is said. Announcements with lap times are not kept.
- How many announcements are kept, how far the preparation is, and **Clear the cache**.
- **Found by the service**: whether Piper and eSpeak NG were found. Set `SLOTPILOT_PIPER` or `SLOTPILOT_ESPEAK` if they are installed but not found (see [Running the service in a console](../operations/service-and-tray.md#running-the-service-in-a-console)).

On the **Events** tab:

- Switch an event's **Spoken** off to mute it on every display, even where a display chose it. Its text notice and tone stay.
- **Short form** speaks only the drivers' names, without times, positions or numbers (e.g. "Max fastest lap").
- **All on**, **All off**, **All short** and **All long** change all at once.

On the **Piper** tab, choose the voice for each language. Without a choice, the first Piper voice of the language speaks, else eSpeak NG.

These voices apply to the service only; the browser uses its own default voice.

## Installing voices

Piper voices are installed on the **Install voices** tab, and take effect at once:

- **From the internet**: click **Load the voice list**, then **Download** beside a voice.
  - The service downloads it from the official Piper voice collection and checks it, so its computer needs internet for that.
  - You may close the download window with **Continue in the background**.
  - Only the voices of the UI's languages are offered.
  - The environment variable `SLOTPILOT_VOICES_URL` names another source (see [Running the service in a console](../operations/service-and-tray.md#running-the-service-in-a-console)).
- **Upload**, for a service without internet:
  1. Click **Choose files …**.
  2. Choose a voice's model (`<name>.onnx`) and its config (`<name>.onnx.json`) together.
  3. Click **Upload voice**. The language comes from the config.
- **Installed Piper voices** lists them, each with **Delete**.

Voices go into the data folder under `voices/<language>/`; models put there by hand are found without a restart. A voice speaks only once Piper itself is installed.

## Pronunciation

On the **Pronunciation** tab, give words that Piper reads wrong a spelling that sounds right, per language, e.g. "Chaos" written as "Kaos" in German:

1. Click **Add a word**.
2. Choose the language.
3. Enter the **Word** and how it is **Written for Piper**.

It applies to whole words in every announcement, names too. The texts on screen stay as they are, and eSpeak NG and the browser speak the original text.

German comes with a few words set until you save a list of your own.

## Testing

On the **Test** tab:

1. Choose **Who speaks**.
2. Choose a sample from **Samples**, or **Your own text**.
3. Click **Speak** (**Ctrl** + **Enter** in the text field).

It speaks in this browser with the choices as they stand, saved or not; changes to the pronunciation apply once saved. For the service it says how long it took.

## Signal tones

Tones are made by each display's browser and need no voice. They are chosen per display, apart from speech, under **Sound** in **Set up a display** (see [Sound on a display](race-views.md#sound-on-a-display)).

> **Note:** Speech output **Off**, or an event muted on the **Events** tab, silences the speech only, never the tones or the start lights' beeps.
