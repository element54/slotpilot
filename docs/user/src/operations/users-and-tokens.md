# Users, roles and API tokens

This page helps you decide who may do what in SlotPilot. Spectators, drivers and guests need no account; only the people who run races and look after SlotPilot log in.

- [Roles](#roles) and [the first administrator](#the-first-administrator)
- [Logging in and out](#logging-in-and-out), [managing users](#managing-users) and [login settings](#login-settings)
- [Forgotten password](#forgotten-password)
- [API tokens](#api-tokens) for other programs

## Roles

Every user has one of two roles, **Race control** or **Administrator**:

| Who | What they may do |
|---|---|
| Everyone, without a login | Watch the race, open race views, the phone view and the chaos button, call chaos, and read results, records, statistics, series, race evenings, the event log, the **About SlotPilot** page and the handbook. Guests sign themselves up while the sign-up is open. |
| **Race control** | Everything above, plus: set up and run races (choose profiles, start, pause, resume, end, discard and restart), simulated passes, penalties and lap corrections, **Drivers**, **Teams** and **Cars**, **Sign-up**, **Race profiles**, **Slide show**, presets, race series and race evenings, naming runs, deleting results, the texts on certificates, replaying a run on every display, the **Lap log** and the **Race control log**. |
| **Administrator** | Everything race control may, plus the **Admin** section with its groups **Track & devices** (**Track profiles**, **OSRP devices**, **Test track profile**, **Test connector**), **Access** (**Users**, **Login**, **API tokens**), **Appearance & output** (**Extensions**, **Results & printing**, **Speech output**) and **System** (**Network**, **Browser settings**, **Backup**, **Data import**, **Service**), the Wi-Fi of the guest sign-up, deleting laps from the lap log and how long the race control log keeps its entries. |

The menu shows each user only the pages their role may open.

## The first administrator

Right after installing, SlotPilot has no users. Until the first administrator exists, every address of the service shows only the page **Create administrator**.

1. Open SlotPilot in a browser, e.g. `http://localhost:8080` on the service's computer.
2. Enter a **User name** (1 to 40 characters) and a **Password** (at least 8 characters), and the password again in **Repeat password**.
3. Click **Create administrator**.

You are logged in, and the page you asked for opens.

> **Warning:** Anyone who reaches the service can create the first administrator until it exists. Do it right after the installation.

![The page Create administrator with the fields User name, Password and Repeat password.](../images/operations/create-administrator.png)

## Logging in and out

Click **Log in** at the bottom of the menu, enter **User name** and **Password**, and click **Log in**. Your name and role then show at the bottom of the menu, with **Log out** beside them. The menu's other controls are described in [Finding your way](../introduction.md#finding-your-way).

If the login is refused, for example for a wrong user name or password, the password field is emptied and ready for you to type the password again; the user name stays.

A login lasts 12 hours by default (see [Login settings](#login-settings)).

After 3 wrong passwords from one device, SlotPilot makes that device wait before the next attempt ("Too many failed attempts. Try again in … s."). The wait doubles each time, up to a minute.

To change your own password:

1. Click your name at the bottom of the menu.
2. On **Change password**, enter the **Current password**, the **New password** (at least 8 characters) and **Repeat password**.
3. Click **Change password**.

Your logins on other devices end.

SlotPilot keeps no password itself, only a hash of it made with Argon2id.

## Managing users

Administrators manage users under **Admin** → **Access** → **Users**.

![The Users page listing an administrator and a race control user, each with a role selection, and for the other user the buttons to set a new password and to delete.](../images/operations/users.png)

| To … | Do this |
|---|---|
| **Create a user** | Click **Create user**, enter **User name**, **Password** and **Role**, and click **Save**. User names are unique. |
| **Change a role** | Choose another **Role** in the user's row. It applies at once. Lowering your own role asks first, as you lose this page with it. |
| **Set a password** | Click **Set password** in the user's row, enter the new password and click **Save**. You don't need the old one. The user's logins end, so they log in again with the new password. |
| **Delete a user** | Click **Delete** in the user's row and confirm. |

> **Note:** You cannot delete your own account, and the last administrator can be neither deleted nor made race control. To change your own password, use **Change password** (see above).

## Login settings

Administrators set how logins work under **Admin** → **Access** → **Login**:

| Setting | What it does | Default |
|---|---|---|
| **A login lasts (hours)** | How long a login lasts before you have to log in again, 1 to 720 hours (30 days). Applies to new logins; existing ones keep their end. | 12 |
| **Open race control without a login** | Gives everyone who reaches the service race control's rights, without a login. | off |

Click **Save** to keep them.

> **Warning:** With **Open race control without a login**, everyone who reaches the service – every device in the network, also programs using the API without a token – can control races and change penalties, results, race profiles, drivers and cars. Switch it on only where everyone at the track may run races anyway.

While race control is open:

- the admin area stays protected;
- **Log in** still works, and a login keeps its own role;
- commands given without a login show as "without a login" in the logs.

## Forgotten password

If a race control user forgets their password, an administrator sets a new one under **Admin** → **Access** → **Users** (see [Managing users](#managing-users)).

If no administrator can log in any more, reset a password on the computer the service runs on. Run the program `slotpilot-server` with `reset-password` and the user name:

```sh
slotpilot-server reset-password <user>
```

It prints a new random password and ends all logins of that user. Log in with it, then change it under **Change password**.

- It works whether the service runs or not, and it does not start the service.
- It uses the same data folder as the service: set `SLOTPILOT_DATA_DIR` if the service uses another one.
- If the user name is wrong, the program lists the users there are.

Where the program is:

- **Linux**, from the packages: `slotpilot-server` is on the path. For the system service, run it as the service's user with its data folder:
  `sudo -u slotpilot env SLOTPILOT_DATA_DIR=/var/lib/slotpilot slotpilot-server reset-password <user>`
- **AppImage**: `./SlotPilot-*.AppImage slotpilot-server reset-password <user>`
- **Windows**: `slotpilot-server.exe` in the program folder (normally `%LOCALAPPDATA%\Programs\SlotPilot`), beside `slotpilot-tray.exe`.
- **macOS**: `/Applications/SlotPilot.app/Contents/MacOS/slotpilot-server`

## API tokens

Other programs, such as a stream overlay, a scoreboard or your own scripts, log in with an API token instead of a user name and password.

A token has a role, like a user. It counts with that role for every call of the [API](../reference/api.md) and for commands over its live connection.

### Creating a token

1. Open **Admin** → **Access** → **API tokens** and click **Create token**.
2. Enter a **Name** that says which program uses it.
3. Choose the **Role**: **Race control** (the default) or **Administrator**. Give a program no more than it needs.
4. Choose when it **Expires**: **never** (the default), or after 7, 30, 90 or 365 days.
5. Click **Save**.

The token appears above the list, with **Copy** and an example call. Copy it now: it is shown only once.

The service keeps only a hash of it. If it gets lost, revoke it and create a new one.

> **Note:** Over plain HTTP from another device, the browser may not let the page copy to the clipboard. The token is then selected, so you can copy it by hand.

![The API tokens page right after creating a token: the token shown once with Copy, an example call with curl, and the list of tokens below.](../images/operations/api-token-created.png)

### Using a token

A program sends the token as a header with every request:

```
Authorization: Bearer <token>
```

For example from the command line:

```sh
curl -H "Authorization: Bearer <token>" http://192.168.1.20:8080/api/me
```

Programs that use the live connection (WebSocket) send the same header when they open it.

The API, with examples, is described in [API](../reference/api.md). A running service also shows its description at `/api/docs` (**Description of the API** on the API tokens page), where **Authorize** takes a token for trying calls.

Some things only a user who logged in may do, never a program with a token:

- change a password;
- create or revoke tokens;
- change the [allowed web addresses](network.md#other-programs-and-web-pages).

This keeps a program with a token of **race control** to race control. A token of an **administrator** is as powerful as an administrator, though: it may create users and set passwords, and so log in as a user and then do the above too. Give a program the administrator role only if you trust it as you trust an administrator, and race control wherever that is enough.

Commands given with a token show in the race control log with the token's name.

### Revoking and expiry

The list shows each token's **Name**, **Role**, when it was **Created** and by whom (**Created by**), when it was **Last used** and when it **Expires**.

- **Revoke** removes a token. Programs that use it are refused at once.
- An expired token no longer counts. It stays in the list, marked **expired**, until you revoke it.

> **Note:** A backup holds the tokens. After a [restore](backup-and-restore.md), the tokens of the backup count again: tokens created since then no longer work, and tokens revoked since then work again. Check the list after a restore.
