# Linux

## Debian, Ubuntu and Raspberry Pi OS with a desktop

Install both packages, the service and the program in the tray:

```sh
sudo apt install ./slotpilot_*.deb ./slotpilot-desktop_*.deb
```

An update is the same command with the new files; SlotPilot goes on running as it is until you quit and start it again. The service runs as your user while you are logged in; the [system service](#as-a-system-service-without-a-desktop) that comes with the package stays off. For controllers on a serial port add yourself to the group `dialout`, see [access to the controller](../hardware.md#access-to-the-controller-on-linux).

## AppImage

Make the file executable (in its properties, or `chmod +x SlotPilot-*.AppImage`) and open it. It needs FUSE (`fusermount3`, package `fuse3`), which desktops usually have; without it, start it with `--appimage-extract-and-run`. Put it where it can stay before you switch on the start at login. An AppImage cannot set up the [rights to open the controller](../hardware.md#access-to-the-controller-on-linux), so do that by hand. `./SlotPilot-….AppImage slotpilot-server …` runs the service without the tray, e.g. `slotpilot-server reset-password <user>`.

To update, quit SlotPilot and replace the file.

## Arch Linux

```sh
git clone https://github.com/element54/slotpilot.git
cd slotpilot/packaging/arch
makepkg -si
```

This builds the commit checked out and installs `slotpilot` (the service, with a systemd unit that stays off) and `slotpilot-desktop` (the tray).

## As a system service, without a desktop

For a Raspberry Pi or another machine at the track that runs SlotPilot all by itself, on Debian, Ubuntu or Raspberry Pi OS:

```sh
sudo apt install ./slotpilot_*.deb
sudo systemctl enable --now slotpilot       # start it now and whenever the machine starts
```

Then open `http://<the machine's address>:8080` in a browser on another device. The installation itself starts nothing.

- **Settings** are in `/etc/default/slotpilot`: the address (`SLOTPILOT_ADDR`, also with a port such as 80), options such as `-v` (`SLOTPILOT_OPTIONS`) and the speech programs. Restart the service after a change: `sudo systemctl restart slotpilot`.
- **Log**: `journalctl -u slotpilot`.
- **Restart and stop** on the service page in the browser work: after a stop it stays stopped until `sudo systemctl start slotpilot` or the next start of the machine. After a crash it starts again by itself.
- **Rights**: it runs as the user `slotpilot`, which the installation puts in the groups `dialout` (serial ports), `plugdev` (the USB box), `gpio` (the Raspberry Pi's pins) and `bluetooth`, as far as they exist. If you install BlueZ later, add it with `sudo adduser slotpilot bluetooth`. The unit closes most of the system to the service; home folders can only be read, and it writes only below `/var/lib/slotpilot`.
- **Updates** never restart it, since a race may be on: install the new package, then restart SlotPilot when it suits you. The package also keeps `needrestart` from restarting it after other updates.
- **Forgotten password**: `sudo -u slotpilot env SLOTPILOT_DATA_DIR=/var/lib/slotpilot slotpilot-server reset-password <user>`.

On Arch Linux the package `slotpilot` brings the same unit. Do not switch the system service on where you use SlotPilot in the tray: only one of them can listen on the port.
