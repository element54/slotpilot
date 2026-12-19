# Plugins

In short: a plugin adds race views and blocks for layouts to SlotPilot. Upload it as a ZIP file under **Admin** → **Extensions**, read what it brings, and switch it on on the **Plugins** tab. **Only install plugins you trust.**

This page shows how to install a plugin, switch it on, fill in its settings, read its log and remove it again. What a plugin may hold, for those who write one, is in [Plugin format](../reference/plugin-format.md).

## What a plugin is

A plugin is an extension package of the kind `plugin`, made by someone outside SlotPilot, for example by a member of your club. It can bring:

- **race views**: they stand in the view chooser and the menu beside those that come with SlotPilot, and go on displays, into presets and into the slide show like them (see [Race views and presets](../race-control/race-views.md));
- **blocks**: small parts you place in a layout of your own beside the clock or the standings (see [Own race views](../race-control/own-layouts.md));
- **settings**: values the plugin asks for, such as the name of your club.

In this version, a plugin brings things to look at, nothing more: code that runs in the SlotPilot service and reacts to the race, race formats of its own and requests to other devices come in a later version. Until then, a program of your own can talk to SlotPilot over the [API](../reference/api.md) with an API token.

## Trust

A plugin's views and blocks are code, written in JavaScript, that runs in the browser of every display and page that shows them. That code runs with the login of whoever is signed in on that browser: on a page where an administrator is signed in, it can do anything an administrator may do in SlotPilot, such as delete results or change users.

So install only plugins from people you trust, and only as many as you need. SlotPilot asks before a plugin is switched on and says this again.

## Installing a plugin

1. Open **Admin** → **Extensions** and click **Upload package …** above the tabs, or **Upload plugin …** on the **Plugins** tab. Choose the plugin's ZIP file.
2. SlotPilot checks the plugin. A plugin with a problem, or one that asks for something this version cannot do, is refused with the reason.
3. The **Plugins** tab opens and SlotPilot asks whether to switch the plugin on (see below). Click **Cancel** to keep it off for now.

If a package with the same id is there already, SlotPilot asks before it replaces it. A plugin you replace keeps its settings and stays on or off as it was: a plugin that is on runs its new code at once.

You can also copy the plugin's folder into the folder `extensions` in the [data folder](installation.md#where-the-data-is), as for a theme (see [Adding a theme by hand](themes-and-extensions.md#adding-a-theme-by-hand)), and reload the **Extensions** page. A plugin copied in this way is off too.

## The Plugins tab

Open **Admin** → **Extensions** and click the tab **Plugins** (`/extensions/plugins`). Only administrators see the page.

The list shows every plugin:

- **Name**, with its id below it;
- **Version**;
- **Brings**: the names of its views and blocks;
- **On**: whether displays show it;
- **State**: for a plugin with a problem, what is wrong and in which file or value. Such a plugin cannot be switched on until it is fixed;
- the buttons: its settings, its log, export and delete.

## Switching a plugin on and off

Click the switch under **On**. Before a plugin is switched on, SlotPilot asks, and shows:

- its name and version;
- the race views and the blocks for layouts it brings;
- the warning that its code runs with the login of whoever looks at it (see [Trust](#trust)).

Click **Switch on** to let it run. Its views then appear in the view chooser and the menu, and its blocks in the layout editor; displays that are open take them up within moments.

Switching a plugin off asks nothing. Its views go from the displays: a display showing one shows the view chooser instead, a preset its first view. Layouts with one of its blocks leave that field empty until the plugin is on again (see [When a block is missing](../race-control/own-layouts.md#when-a-block-is-missing)).

## Settings

The sliders button of a row opens the plugin's settings below the list, if it has any. The fields are the plugin's own: text, numbers, choices and switches, each with what it is for. Fill them in and click **Save**. A field left empty takes the plugin's default; a value that does not fit, such as a text that is too long, is marked at its field.

Every display gets the settings with the plugin, so do not put a password or anything secret into them. The settings stay when you replace the plugin with a newer version, and they are part of every [backup](backup-and-restore.md), but not of an exported plugin.

## The log

The log button of a row opens the plugin's log below the list. It shows, with the time:

- when the plugin was uploaded, switched on or off and its settings changed;
- errors of its code: when a view or block of the plugin fails on a page where an administrator is signed in, the error is written here, with the file and the line in the plugin where it happened.

New lines come every two seconds while the log is open. The log starts empty whenever SlotPilot starts and keeps the last 1000 lines. If a view or block of a plugin stays empty on a display, open that display while signed in as an administrator, then look at the log: the error is a good thing to send to whoever wrote the plugin.

## Removing a plugin

- **Switch it off** to take it off the displays and keep it, with its settings, for later.
- **Export** (the download button) saves the plugin as a ZIP file, to keep it or to install it elsewhere. The settings are not part of it.
- **Delete** (the bin) removes the plugin, its settings and its log, after asking. Presets that name one of its views show their first view instead.

## On a phone

On a screen narrower than 900 pixels, such as a phone, the tab only shows the plugins: you can switch them on and off, read their logs and export them. Uploading on the tab, the settings and deleting need a wider screen; the tab says so.
