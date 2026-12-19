# Plugins

In short: a plugin adds race views and blocks for layouts to SlotPilot. Upload it as a ZIP file under **Admin** → **Settings** → **Extensions**, read what it brings, and switch it on on the **Plugins** tab. **Only install plugins you trust.**

This page shows how to install a plugin, switch it on, fill in its settings, read its log and remove it again. For those who write one: [Writing plugins](../reference/writing-plugins.md) shows how, along an example, and [Plugin format](../reference/plugin-format.md) lists what a plugin may hold.

## What a plugin is

A plugin is a part of an extension package, made by someone outside SlotPilot, for example by a member of your club; one package may hold several. It can bring:

- **race views**: they stand in the view chooser beside those that come with SlotPilot, and go on displays, into presets and into the slide show like them (see [Race views and presets](../race-control/race-views.md));
- **blocks**: small parts you place in a layout of your own beside the clock or the standings (see [Own race views](../race-control/own-layouts.md));
- **settings**: values the plugin asks for, such as the name of your club.

![A plugin's race view on a display: the lap board of the example plugin during a race, with the club's name, the race clock, a row per lane and the latest race event.](../images/operations/plugin-board-view.png)

In this version, a plugin brings things to look at, nothing more. These come in a later version:

- connections to other programs and devices, such as a message to a webhook or a chat service when the race is over, lights of a home automation system, or an LED strip of WLED in the colours of the race;
- commands, such as pausing the race or calling chaos;
- race formats of their own.

Until then, such a connection is a program of its own, which talks to SlotPilot over the [API](../reference/api.md) and logs in with an [API token](users-and-tokens.md#api-tokens) (see [What a plugin can do, and what not yet](../reference/writing-plugins.md#what-a-plugin-can-do-and-what-not-yet)).

## Trust

A plugin's views and blocks are code, written in JavaScript, that runs in the browser of every display and page that shows them. That code runs with the login of whoever is signed in on that browser: on a page where an administrator is signed in, it can do anything an administrator may do in SlotPilot, such as delete results or change users.

So install only plugins from people you trust, and only as many as you need. SlotPilot asks before the plugins of a package may run for the first time and says this again.

## Installing a plugin

1. Open **Admin** → **Settings** → **Extensions** and click **Upload package …** above the tabs, or **Upload plugin …** on the **Plugins** tab. Choose the plugin's ZIP file.
2. SlotPilot checks the plugin. A plugin with a problem, or one that asks for something this version cannot do, is refused with the reason.
3. The **Plugins** tab opens and SlotPilot asks whether to switch the plugin on (see [Switching a plugin on and off](#switching-a-plugin-on-and-off)). Click **Cancel** to keep it off for now.

If a package with the same id is there already, SlotPilot asks before it replaces it. A plugin you replace keeps its settings and stays on or off as it was: a plugin that is on runs its new code at once.

You can also copy the plugin's folder into the folder `extensions` in the [data folder](installation.md#where-the-data-is), as for a theme (see [Adding a theme by hand](themes-and-extensions.md#adding-a-theme-by-hand)), and reload the **Extensions** page. A plugin copied in this way is off too.

## The Plugins tab

Open **Admin** → **Settings** → **Extensions** and click the tab **Plugins** (`/extensions/plugins`). Only administrators see the page.

The list shows every plugin:

- **Name**, with its id below it;
- **Version**;
- **Brings**: the names of its views and blocks;
- **On**: whether displays show it;
- **State**: for a plugin with a problem, what is wrong and in which file or value. Such a plugin cannot be switched on until it is fixed;
- the buttons: its settings, its log, export and delete.

![The Plugins tab of the Extensions page: three plugins, the example plugin Board view switched on with a view and a block, Pit timer switched on with a view, and Lap board with a problem, which cannot be switched on; below the list the settings of Board view with the club's name filled in.](../images/operations/plugins.png)

## Switching a plugin on and off

Click the switch under **On**. A package may hold several plugins. Before the first of them runs, SlotPilot asks, and shows:

- its name and version;
- the race views and the blocks for layouts it brings;
- the warning that its code runs with the login of whoever looks at it (see [Trust](#trust)).

![The question before a plugin is switched on: Switch on "Board view"?, its version, the race view Lap board and the block Latest event it brings, the warning about its code, and the buttons Cancel and Switch on.](../images/operations/plugin-switch-on.png)

Click **Switch on** to let it run. Your answer approves the plugins of its package: other plugins of the same package that were not asked about are switched off, and you can switch each on later without being asked again. Its views then appear in the view chooser, and its blocks in the layout editor; displays that are open take them up within moments.

Switching a plugin off asks nothing. Its views go from the displays: a display showing one shows the view chooser instead, a preset its first view. Layouts with one of its blocks leave that field empty until the plugin is on again (see [When a block is missing](../race-control/own-layouts.md#when-a-block-is-missing)).

## Settings

The sliders button of a row opens the plugin's settings below the list, if it has any. The fields are the plugin's own: text, numbers, choices and switches, each with what it is for. Fill them in and click **Save**. A field left empty takes the plugin's default; a value that does not fit, such as a text that is too long, is marked at its field.

Every display gets the settings with the plugin, so do not put a password or anything secret into them. The settings stay when you replace the plugin with a newer version, and they are part of every [backup](backup-and-restore.md), but not of an exported plugin.

## The log

The log button of a row opens the plugin's log below the list. It shows, with the time:

- when the plugin's package was uploaded and its plugins approved, when the plugin was switched on or off and its settings changed;
- errors of its code: when a view or block of the plugin fails on a page where an administrator is signed in, the error is written here, with the file and the line in the plugin where it happened.

![The log of the plugin Pit timer below the list of plugins: the lines of its upload and of its switching on, and an error of its view with the file and the line in the plugin where it happened.](../images/operations/plugin-log.png)

New lines come every two seconds while the log is open. The log starts empty whenever SlotPilot starts and keeps the last 1000 lines. If a view or block of a plugin stays empty on a display, open that display while signed in as an administrator, then look at the log: the error is a good thing to send to whoever wrote the plugin.

## Removing a plugin

- **Switch it off** to take it off the displays and keep it, with its settings, for later.
- **Export** (the download button) saves the plugin's package as a ZIP file, to keep it or to install it elsewhere. The settings are not part of it.
- **Delete** (the bin) removes the plugin's whole package, with everything else it holds, the settings and the logs, after asking. Presets that name one of its views show their first view instead.

## On a phone

On a screen narrower than 900 pixels, such as a phone, the tab only shows the plugins: you can switch them on and off, read their logs and export them. Uploading on the tab, the settings and deleting need a wider screen; the tab says so.
