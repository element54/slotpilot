# Guest sign-up by QR code

This page helps you let guests sign themselves up with their phones: you open the sign-up, they scan two QR codes and fill in a short form, and you accept, merge or reject each sign-up.

Everything for race control is on **Race control** → **Sign-up**:

- [Once beforehand: the Wi-Fi for guests](#once-beforehand-the-wi-fi-for-guests), set by an administrator;
- [Opening and closing the sign-up](#opening-and-closing-the-sign-up);
- [Deciding on sign-ups](#deciding-on-sign-ups);
- [What guests see](#what-guests-see) on their phones, and the [Limits](#limits).

## Once beforehand: the Wi-Fi for guests

Guests' phones have to reach the SlotPilot service, so they need to be in its network. An administrator enters that network once, under **Wi-Fi for guests** on the **Sign-up** page, and clicks **Save**:

| Setting | What it is |
|---|---|
| **Network name (SSID)** | The name of the network guests join, 1 to 32 bytes (letters with accents take two). |
| **Password** | Its password, 8 to 63 characters. |
| **Open network without a password** | Tick it for a network without a password. |

The network then shows as the first QR code, which phones scan to join it. Name and password are also written out on the printed notice.

Without a network set, only the code of the sign-up page shows ("No Wi-Fi set: only the code of the sign-up page shows.").

> **Note:** The QR codes point to the address phones reach the service at. If the page warns "Phones cannot reach this address.", an administrator sets the address for displays: see [Network and display address](../operations/network.md#the-address-for-displays).

## Opening and closing the sign-up

1. Open **Race control** → **Sign-up**.
2. Under **Hours open**, set how long guests may sign up: 1 to 72 hours, 4 by default.
3. Click **Open sign-up**.

The page now says **Sign-up open** and until when, and shows:

- the two QR codes side by side and numbered: first the Wi-Fi, then the sign-up page;
- the **Link of the sign-up page**, to copy and send;
- **Print a notice**: an A4 page with both codes, the network's name and password, until when the sign-up is open, and the [logo for printouts](results-and-analysis.md#logo-for-printouts) above the title. Click **Print**, or **Back** to return. The notice prints light, also from the dark colour scheme; a theme does not print.

While the sign-up is open, the slide show of the race views also shows the two codes, unless its slide is switched off (see [Slide show](slide-show.md)). A layout can show them too, with the block `signup-qr` (see [Own race views](own-layouts.md)), whenever the sign-up is open, whatever the slide show's settings.

> **Note:** While the sign-up is open, anyone who can open the race views can read its key, which the codes carry: displays need no login. Switching the slide show's slide off does not hide it. Whoever has the key can sign up and see the Wi-Fi's code (and so its password). Close the sign-up when you no longer need it.

The sign-up closes by itself when its time is up.

- **Close** ends it earlier.
- **Open anew** opens it again with a new key. Links and printed notices of the earlier opening stop working, so print the notice again.

![The Sign-up page while the sign-up is open, with the QR codes to join the Wi-Fi and to sign up, and below them a guest's sign-up waiting to be accepted or rejected.](../images/race-control/guest-sign-up.png)

## Deciding on sign-ups

Race control sees on the **Race** page how many sign-ups wait ("1 sign-up waits for confirmation."), with a link **Open the sign-ups**.

Under **Sign-ups** on the **Sign-up** page, each waiting sign-up shows:

- the guest's photo and name, and their **Spoken name**;
- their car: one from the list, "New car: …" with its photo, or "No car of their own";
- when they signed up.

For each, choose:

- **Accept**: the guest becomes a new driver, with name, spoken name and photo, marked as a guest (see [Guests](drivers-cars-teams.md#guests)). A new car they entered becomes a new car with its photo.
- **Merge with …**: offered when a driver of the same name exists already ("A driver of this name exists already."; case and extra spaces do not count). The sign-up goes to that driver, filling in only what the driver lacks, such as a spoken name or a photo; a regular driver stays one. With several drivers of that name, choose one under **Merge with** first; the list shows their year of birth or short name.
- **Reject**: after you confirm, nothing of the sign-up is kept.

The car a guest chose or entered goes with the driver into setup (see [Putting drivers on the lanes](drivers-cars-teams.md#putting-drivers-on-the-lanes)).

**Decided (the last 7 days)** lists the sign-ups decided in the last week with their state: **Accepted** or **Rejected**.

## What guests see

1. They scan the first code and join the Wi-Fi.
2. They scan the second code and the **Sign-up** page opens.
3. Under **You** they enter their **First name**, if they like a **Last name (optional)** and a **Name for announcements (optional)**, and can **Take a photo**.
4. Under **Your car** they choose **From the list** (a car you have already entered), **Enter a new car** (**Maker**, **Model** and a **Photo of the car**) or **None of my own**.
5. They tap **Sign up**.

The phone remembers the sign-up and shows how it stands:

- **Signed up, waiting for confirmation**;
- then **Confirmed** with **Open the race view**, which opens the phone view of the race;
- or **Not accepted – please ask race control**.

**Sign up another person** signs up someone else on the same phone.

> **Note:** If the sign-up is closed, or the link is from an earlier opening, guests read "Sign-up is closed right now, or this link has expired. Please scan the QR code again."

## Limits

- At most 30 sign-ups an hour in all, and 5 per device.
- At most 4 sign-ups are taken in at the same time, one per device; a guest whose phone has to wait is asked to try again in a moment. A sign-up whose form does not arrive within two minutes is given up.
- Photos are checked as driver photos are, up to 10 MiB each; guests can send photos, not SVG drawings.
- Names have at most 40 characters, the name for announcements at most 60.
