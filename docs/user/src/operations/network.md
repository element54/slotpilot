# Network and display address

Phones and displays open race views by links and QR codes, which need an address of the service that they reach. Administrators choose it under Admin → Settings → Network:

- **Automatic** (the default, also for an installation that never saved this setting): the service works out its address on the local network from the address it listens on (`SLOTPILOT_ADDR`) and the computer's network interfaces, preferring the one it uses towards other networks and leaving out those of virtual machines, containers and VPNs. It looks again whenever asked, so a changed network shows. The view chooser uses it only when it is open on the service machine itself (`localhost`, `127.*`, `::1`); opened from another device, its links keep the address that device used. When the service listens on this computer only (`127.0.0.1`) or the computer is on no network, there is no such address: the view chooser and the network page say so.
- **Fixed address**: always used, e.g. `http://192.168.1.20:8080` or a host name in the home network such as `http://slotpilot.local:8080`. It is `http://` or `https://`, a host name or IP address and maybe a port, nothing else; without a scheme `http://` is taken.

The network page shows the address worked out right now, to compare. The tray's entry for phones uses the same address; a service started by another program, or an older one, leaves the tray to work it out itself.
