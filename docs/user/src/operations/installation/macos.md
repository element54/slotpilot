# macOS

This page shows how to install SlotPilot on macOS 11 and later from its disk image: `SlotPilot-…-macos-apple-silicon.dmg` for Macs with Apple silicon, `…-macos-intel.dmg` for older Macs with an Intel processor.

## Installing

1. Open the disk image and drag **SlotPilot** to **Applications**.
2. Open SlotPilot in **Applications**. macOS says that it could not verify SlotPilot, since it is not signed with a paid certificate. Choose **Done**.
3. Open System Settings → Privacy & Security, scroll to the message about SlotPilot, choose **Open Anyway** and confirm.
4. Allow the access it asks for:
   - the local network, to reach controllers and start lights in it and to show races on other devices;
   - Bluetooth, the first time a track uses it.

> **Note:** Up to macOS 14, right-click the app and choose **Open** instead of steps 2 and 3. Or remove the mark of the download in the Terminal: `xattr -dr com.apple.quarantine /Applications/SlotPilot.app`.

SlotPilot then sits in the menu bar (not in the Dock): this is the tray. It runs the service and, by default, opens the start page in the browser. See [Service and tray](../service-and-tray.md).

<!-- screenshot: macOS menu bar with SlotPilot's menu open -->

## Start at login

Switch on **Start at login** in the tray's menu.

This works only for the app in **Applications**. Opened right where it was downloaded, macOS runs it from a different place each time, and SlotPilot says "Move SlotPilot to the Applications folder and open it from there first."

## Where the data is

The data is in `~/Library/Application Support/SlotPilot`. **Open data folder** in the tray's menu opens it. See [where the data is](../installation.md#where-the-data-is).

## Updating and uninstalling

To update, replace the app in **Applications** with the new one; see [Updates](../updates.md#macos).

To uninstall, see [Uninstalling](../installation.md#uninstalling).
