# Linux

This page shows how to install SlotPilot on Linux. What to download is in the [installation overview](../../getting-started/installation.md).

- [Debian, Ubuntu and Raspberry Pi OS with a desktop](#debian-ubuntu-and-raspberry-pi-os-with-a-desktop)
- [AppImage](#appimage)
- [Arch Linux](#arch-linux)
- [As a system service, without a desktop](#as-a-system-service-without-a-desktop)

## Debian, Ubuntu and Raspberry Pi OS with a desktop

SlotPilot comes as two packages: `slotpilot` (the service) and `slotpilot-desktop` (the tray and the menu entry). Install both:

```sh
sudo apt install ./slotpilot_*.deb ./slotpilot-desktop_*.deb
```

Then start **SlotPilot** from the desktop's menu. It appears in the tray, starts the service and, by default, opens the start page in the browser. See [Service and tray](../service-and-tray.md).

Good to know:

- The service runs as your user while you are logged in, with its data in `~/.config/slotpilot`.
- Nothing starts at login until you switch on **Start at login** in the tray's menu.
- For controllers on a serial port, add yourself to the group `dialout`; see [access to the controller](../hardware.md#access-to-the-controller-on-linux).
- To ask during a race before ending a run, the tray uses `kdialog` or `zenity`; the package recommends them.

> **Note:** The package also brings the [system service](#as-a-system-service-without-a-desktop), which stays off. Leave it off on a desktop: only one of the two can listen on the port.

How to update is on the page [Updates](../updates.md).

## AppImage

The AppImage holds the service and the tray in one file and runs on most Linux desktops.

1. Put the file where it can stay. The start at login remembers where it is.
2. Make it executable: in its properties, or with `chmod +x SlotPilot-*.AppImage`.
3. Open it.

The AppImage needs FUSE (`fusermount3`, package `fuse3`), which desktops usually have. Without it, start it with `--appimage-extract-and-run`.

An AppImage cannot set up the rights to open the controller, so do that by hand: see [access to the controller](../hardware.md#access-to-the-controller-on-linux).

To run the service without the tray, put `slotpilot-server` after the file's name:

```sh
./SlotPilot-*.AppImage slotpilot-server
```

Options of the service follow as usual (see [Running the service in a console](../service-and-tray.md#running-the-service-in-a-console)). This is also how you reset a [forgotten password](../users-and-tokens.md#forgotten-password).

## Arch Linux

On Arch Linux you build the packages yourself from the PKGBUILD in the repository:

```sh
git clone https://github.com/element54/slotpilot.git
cd slotpilot/packaging/arch
makepkg -si
```

This builds the commit checked out, so check out a release first if you want one (`git checkout v<version>`). It installs two packages:

- `slotpilot`: the service, with a systemd unit that stays off;
- `slotpilot-desktop`: the tray.

Then start **SlotPilot** from the menu.

Optional packages, which pacman lists:

- `espeak-ng` for spoken announcements;
- `bluez` for devices over Bluetooth LE;
- `kdialog` or `zenity` for questions during a race.

On GNOME, the tray icon needs `gnome-shell-extension-appindicator`.

## As a system service, without a desktop

Use this for a Raspberry Pi or another computer at the track that runs SlotPilot all by itself: install only the service and switch the system service on.

1. On Debian, Ubuntu or Raspberry Pi OS:

   ```sh
   sudo apt install ./slotpilot_*.deb
   sudo systemctl enable --now slotpilot       # start it now and whenever the computer starts
   ```

   The installation itself starts nothing. On Arch Linux, install the package `slotpilot` and run the same `systemctl` command.
2. Open `http://<the computer's address>:8080` in a browser on another device. The system service never opens a browser itself.
3. On the first visit, the browser shows the page that creates the [first administrator](../users-and-tokens.md#the-first-administrator).

![The page Create administrator with the fields User name, Password and Repeat password.](../../images/operations/create-administrator.png)

### Settings

The settings of the system service are in `/etc/default/slotpilot`. Each is commented out at first; remove the `#` and change the value:

| Setting | What it does | Default |
|---|---|---|
| `SLOTPILOT_ADDR` | The address and port to listen on. A port below 1024, such as `0.0.0.0:80`, works too. | `0.0.0.0:8080` |
| `SLOTPILOT_OPTIONS` | Options of the service, e.g. `-v` to log more, or `--log-dir /var/lib/slotpilot/logs` for log files. Folders must be below `/var/lib/slotpilot`. | none |
| `SLOTPILOT_PIPER` | The Piper program for spoken announcements, if it is not found by itself. | `piper` on the path |
| `SLOTPILOT_ESPEAK` | The eSpeak NG program, if it is not found by itself. | `espeak-ng` on the path |

Restart the service after a change: `sudo systemctl restart slotpilot`.

Changes to the unit itself go into an override with `sudo systemctl edit slotpilot`, which updates keep.

### Running it

- **Log**: `journalctl -u slotpilot`. See [Logs](../logs.md).
- **Restart and stop**: the **Service** page in the browser works. After **Stop** the service stays stopped until `sudo systemctl start slotpilot` or the next start of the computer.
- **After a crash**: it starts again by itself.
- **Forgotten password**: run `slotpilot-server reset-password` as the user `slotpilot`, see [Forgotten password](../users-and-tokens.md#forgotten-password).
- **Data**: in `/var/lib/slotpilot`, which only the user and group `slotpilot` may read.

### Rights

The service runs as the user `slotpilot`. The groups it is in give it access to the track's devices:

| System | Groups |
|---|---|
| Debian, Ubuntu, Raspberry Pi OS | `dialout` (serial ports), `plugdev` (the Cockpit-XP USB-Box), `gpio` (the Raspberry Pi's pins) and `bluetooth`, as far as they exist when you install |
| Arch Linux | `uucp` (serial ports); the Cockpit-XP USB-Box belongs to its own group `slotpilot` |

If you install BlueZ later, add the service to its group with `sudo usermod -aG bluetooth slotpilot` and restart the service.

The service is closed off from most of the system: it can only read home folders and writes only below `/var/lib/slotpilot`. The user `slotpilot` must be allowed to run the speech programs it should use.
