# macOS

1. Open the disk image and drag **SlotPilot** to **Applications**.
2. Open it there. macOS says that it could not verify SlotPilot: choose **Done**, then open System Settings → Privacy & Security, scroll to the message about SlotPilot, choose **Open Anyway** and confirm. (Up to macOS 14, right-click the app and choose **Open** instead.) Or remove the mark of the download in the Terminal: `xattr -dr com.apple.quarantine /Applications/SlotPilot.app`.
3. Allow the access it asks for: the local network, to reach controllers and start lights on it, and Bluetooth, the first time a track uses it.

To update, quit SlotPilot in the menu bar and replace the app. Since the app is not signed with a certificate, macOS may take the new version for another app and ask for the access again.
