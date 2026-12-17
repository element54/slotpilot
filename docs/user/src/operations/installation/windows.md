# Windows

This page shows how to install SlotPilot on Windows 10 and 11 (64-bit) with the installer `SlotPilot-…-windows-x86_64-setup.exe`. To run it without installing, use the [archive](../installation.md#archives) instead.

## Installing

1. Open the installer. SmartScreen says "Windows protected your PC": choose **More info**, then **Run anyway**. It warns because SlotPilot is not signed with a paid certificate.
2. Follow the installer. It installs for your user only and needs no administrator rights.
3. Tick **Start SlotPilot when I log in** if SlotPilot should start whenever you log in. You can change that later with **Start at login** in the tray's menu.
4. At the end, leave **Launch SlotPilot** ticked, or start **SlotPilot** from the Start menu later.
5. When the Windows firewall asks at the first start, allow access in private networks, so that phones and displays reach SlotPilot.

SlotPilot then sits in the tray (the notification area of the taskbar), runs the service and, by default, opens the start page in the browser. See [Service and tray](../service-and-tray.md).

> **Note:** Without the right to allow access in the firewall, SlotPilot works on this computer only.

<!-- screenshot: Windows installer, the page with "Start SlotPilot when I log in" -->

## Where things are

- **Programs**: in the folder the installer chose, normally `%LOCALAPPDATA%\Programs\SlotPilot`.
- **Data**: `%APPDATA%\SlotPilot`. See [where the data is](../installation.md#where-the-data-is).
- **Start at login**: the entry `SlotPilot` under the apps that start at login (Settings → Apps → Startup). The tray's menu entry **Start at login** switches it on and off.

## Installing without questions

To install on several computers, the installer also runs quietly:

```bat
SlotPilot-…-windows-x86_64-setup.exe /VERYSILENT /SUPPRESSMSGBOXES /TASKS=autostart
```

| Option | What it does |
|---|---|
| `/TASKS=autostart` | Starts SlotPilot at login. Leave it out if SlotPilot should not start at login. |
| `/DIR=<folder>` | Installs into another folder. |
| `/LOG=<file>` | Writes what the installer does. |

The uninstaller runs quietly too: `unins000.exe /VERYSILENT` in the program folder. Run that way, it keeps the data.

## Updating and uninstalling

To update, open the installer of the new version; see [Updates](../updates.md#windows).

To uninstall, see [Uninstalling](../installation.md#uninstalling).
