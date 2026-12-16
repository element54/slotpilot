# Hardware

## Access to the controller on Linux

The service needs the rights to open the controller. For the Legacy Arduino Due or an LED start light on a serial port, add the user that runs the service to the `dialout` group (`uucp` on Arch Linux), e.g. `sudo usermod -aG dialout $USER`, and log in again. The Legacy USB-Box needs a udev rule. The Debian and Arch packages bring it, and set up the rights of the [system service](installation/linux.md#as-a-system-service-without-a-desktop); otherwise install it, e.g. as `/etc/udev/rules.d/70-slotpilot.rules`:

```
SUBSYSTEM=="usb", ATTR{idVendor}=="04d8", ATTR{idProduct}=="0f01", MODE="0660", GROUP="plugdev", TAG+="uaccess"
```

Then run `sudo udevadm control --reload` and plug the box in again. `TAG+="uaccess"` lets the user logged in at the machine open it; a service that runs as another user, e.g. on a Raspberry Pi without a desktop, needs to be in the group the rule names (`plugdev` on Debian and Raspberry Pi OS; elsewhere pick a group that user belongs to). Without the rule, race control says that the service may not open the device. On Windows the box must use the WinUSB driver, as the box's original setup installs it; macOS needs no setup.

The list of serial ports in the track profile editor and the connector test offers each USB port under its kernel name (e.g. `/dev/ttyACM0`) and, right below it, under its link in `/dev/serial/by-id` (e.g. `/dev/serial/by-id/usb-Raspberry_Pi_Pico_E6614103E7-if00`). The kernel name can change when boards are plugged in again or in another order; the by-id name stays the same, so it is the better choice for a track profile.
