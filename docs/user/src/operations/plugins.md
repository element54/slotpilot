# Plugins

This page shows how to install a plugin, approve it, switch it on and off, fill in its settings, read its log and remove it again. For those who write one: [Writing plugins](../reference/writing-plugins.md) shows how, along an example, and [Plugin format](../reference/plugin-format.md) lists what a plugin may hold.

In short: a plugin adds race views and blocks for layouts to SlotPilot. Upload its package as a ZIP file on the **Installed** tab under **Admin** → **Appearance & output** → **Extensions**, read what its plugins bring and approve them. Switch each on and off on the **Plugins** tab.

> **Warning:** Only install plugins you trust (see [Trust](#trust)).

## What a plugin is

A plugin is a part of an extension package, made by someone outside SlotPilot, for example by a member of your club; one package may hold several. It can bring:

- race views: they stand on **Set up a display** under **Plugins**, beside those that come with SlotPilot, and go on displays, into presets and into the slide show like them (see [Race views and presets](../race-control/race-views.md));
- blocks: small parts you place in a layout beside the clock or the standings (see [Own race views](../race-control/own-layouts.md));
- settings: values the plugin asks for, such as the name of your club.

![A plugin's race view on a display: the lap board of the example plugin during a race, with the club's name, the race clock, a row per lane and the latest race event.](../images/operations/plugin-board-view.png)

In this version, a plugin brings things to look at, nothing more. These come in a later version:

- connections to other programs and devices, such as a message to a webhook or a chat service when the race is over, lights of a home automation system, or an LED strip of WLED in the colours of the race;
- commands, such as pausing the race or calling chaos;
- race formats of their own.

Until then, such a connection is a program of its own, which talks to SlotPilot over the [API](../reference/api.md) and logs in with an [API token](users-and-tokens.md#api-tokens) (see [What a plugin can do, and what not yet](../reference/writing-plugins.md#what-a-plugin-can-do-and-what-not-yet)).

## Trust

A plugin's views and blocks are code, written in JavaScript, that runs in the browser of every display and page that shows them. That code runs with the login of whoever is signed in on that browser: on a page where an administrator is signed in, it can do anything an administrator may do in SlotPilot, such as delete results, change users or create API tokens. This includes the previews on the **Extensions** page, where you are signed in as an administrator while you edit a layout or a theme.

> **Known limitation:** SlotPilot does not shut a plugin's code in the browser off from the page. The rights a plugin asks for (in this version only reading what anyone sees without a login) apply only to code in the service, not to its code in the browser, and that code can also send what it reads to another site.

So install only plugins from a source you trust, and only as many as you need. SlotPilot asks before the plugins of a package may run for the first time and says this again (see [Approving a package's plugins](#approving-a-packages-plugins)).

## Installing a plugin

1. Open **Admin** → **Appearance & output** → **Extensions**. On the **Installed** tab, click **Upload package …** and choose the plugin's ZIP file.
2. SlotPilot checks the package. A plugin with a problem, or one that asks for something this version cannot do, is refused with the reason.
3. SlotPilot asks whether to approve the plugins of the package (see [Approving a package's plugins](#approving-a-packages-plugins)). Click **Cancel** to keep them from running for now; you can approve them later.

If a package with the same id is there already, SlotPilot asks before it replaces it. Its plugins keep their settings and stay on or off as they were. Whether they stay approved depends on what the new version asks for (see [Replacing a package](#replacing-a-package)).

You can also copy the plugin's folder into the folder `extensions` in the [data folder](installation.md#where-the-data-is), as for a theme (see [Adding a theme by hand](themes-and-extensions.md#adding-a-theme-by-hand)), and reload the **Extensions** page. Its plugins are not approved either.

## Approving a package's plugins

A package may hold several plugins. None of them runs until you approve them, once for the whole package. SlotPilot asks:

- right after you upload the package, or a new version of it that asks for more (see [Replacing a package](#replacing-a-package));
- when you click **Approve plugins …** in the package's details on the **Installed** tab (click its row);
- when you switch on one of its plugins on the **Plugins** tab.

The question shows the package's name and version and, for each of its plugins, the race views and the blocks for layouts it brings and the rights it asks for in the service (in this version only reading what anyone sees without a login; they do not limit its code in the browser), with the warning that their code runs with the login of whoever looks at it (see [Trust](#trust)).

![The question before the plugins of a package are approved: the package's name and version, its plugin Board view with the race view Lap board, the block Latest event and its rights, the warning about their code, and the buttons Cancel and Approve.](../images/operations/plugin-switch-on.png)

Click **Approve** to let them run. Plugins of the package that are on run at once; a new plugin is on. Its views then appear on **Set up a display**, and its blocks in the layout editor; displays that are open take them up within moments.

**Withdraw approval** in the package's details stops all its plugins at once, without asking; approving them again asks again. The **State** of a package on the **Installed** tab says **Plugins not approved** while they wait.

### Replacing a package

When you upload a new version of a package whose plugins are approved, SlotPilot compares it with what you approved:

- **Nothing more asked:** no new plugin, and no plugin asks for more rights than before. The approval stays, and a plugin that runs runs its new code at once. Each plugin's log says that the approval stayed.
- **More asked:** a new plugin, or a plugin that asks for more rights than before. The approval is withdrawn, and none of the package's plugins runs until you approve them again. SlotPilot asks at once; the question marks each new plugin with **New** and each plugin that wants more with **Asks for more rights**. Click **Cancel** to approve them later.

A package you upload after removing it from the data folder by hand keeps nothing of an approval before: its plugins wait for you to approve them. An upload that fails leaves the package and its approval as they were.

## The Plugins tab

Open **Admin** → **Appearance & output** → **Extensions** and the **Plugins** tab (`/extensions/plugins`). Only administrators see the page.

The list shows every plugin:

- **Name**, with its id below it;
- **Version**;
- **Brings**: the names of its views and blocks;
- **On**: whether displays show it: it is on and its package's plugins are approved;
- **State**: for a plugin with a problem, what is wrong and in which file or value. Such a plugin cannot be switched on until it is fixed;
- the buttons: its settings and its log.

Upload, export and delete packages on the **Installed** tab.

![The Plugins tab of the Extensions page: three plugins, the example plugin Board view switched on with a view and a block, Pit timer switched on with a view, and Lap board with a problem, which cannot be switched on; below the list the settings of Board view with the club's name filled in.](../images/operations/plugins.png)

## Switching a plugin on and off

Click the switch under **On**. If the plugins of its package are not approved yet, SlotPilot first asks about all of them (see [Approving a package's plugins](#approving-a-packages-plugins)); on **Approve** the plugin is switched on, and the other plugins of the package that are on run as well. A plugin of an approved package is switched on without a question. Its views then appear on **Set up a display**, and its blocks in the layout editor; displays that are open take them up within moments.

Switching a plugin off asks nothing. Its views go from the displays: a display showing one shows **Set up a display** instead, a preset its first view. Layouts with one of its blocks leave that field empty until the plugin is on again (see [When a block is missing](../race-control/own-layouts.md#when-a-block-is-missing)).

## Settings

The sliders button of a row opens the plugin's settings below the list, if it has any. The fields are the plugin's own: text, numbers, choices and switches, each with what it is for. Fill them in and click **Save**. A field left empty takes the plugin's default; a value that does not fit, such as a text that is too long, is marked at its field.

Every display gets the settings with the plugin, so do not put a password or anything secret into them. The settings stay when you replace the plugin with a newer version, and they are part of every [backup](backup-and-restore.md), but not of an exported plugin.

## The log

The log button of a row opens the plugin's log below the list. It shows, with the time:

- when the plugin's package was uploaded (with a new version, whether the approval stayed or was withdrawn) and its plugins approved, when the plugin was switched on or off and its settings changed;
- errors of its code: when a view or block of the plugin fails on a page where an administrator is signed in, the error is written here, with the file and the line in the plugin where it happened.

![The log of the plugin Pit timer below the list of plugins: the lines of its upload and of its switching on, and an error of its view with the file and the line in the plugin where it happened.](../images/operations/plugin-log.png)

New lines come every 2 s while the log is open. The log starts empty whenever SlotPilot starts and keeps the last 1000 lines. If a view or block of a plugin stays empty on a display, open that display while signed in as an administrator, then look at the log: the error is a good thing to send to whoever wrote the plugin.

## Removing a plugin

- Switch it off to take it off the displays and keep it, with its settings, for later. **Withdraw approval** in its package's details on the **Installed** tab stops all plugins of the package at once.
- **Export** (the download button) of its package on the **Installed** tab saves the package as a ZIP file, to keep it or to install it elsewhere. The settings are not part of it.
- **Delete** (the bin) of its package on the **Installed** tab removes the whole package, with everything else it holds, the settings and the logs, after asking. The question names the presets that show one of its views; they show the standard view, **TV big screen**, instead.

## On a phone

On a screen narrower than 900 pixels, such as a phone, the tab only shows the plugins: you can switch them on and off and read their logs. The settings need a wider screen; the tab says so.
