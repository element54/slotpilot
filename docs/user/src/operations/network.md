# Network and display address

This page helps you make SlotPilot reachable for the displays, phones and other devices at your track, and choose the address that links and QR codes carry.

## Where the service listens

SlotPilot is one service on the computer wired to your track. Every browser on the same network reaches it at that computer's address and port, for example `http://192.168.1.20:8080`. On the computer itself, `http://localhost:8080` works too.

- **Default**: the service listens on every address of the computer, port 8080 (`0.0.0.0:8080`).
- **Another port or address**: set the environment variable `SLOTPILOT_ADDR` before the service starts, e.g. `SLOTPILOT_ADDR=0.0.0.0:80`. For the system service on Linux, put it in `/etc/default/slotpilot` and restart the service (see [Settings](installation/linux.md#settings)). The tray hands its own environment to the service it starts.
- **This computer only**: `SLOTPILOT_ADDR=127.0.0.1:8080` keeps every other device out. Phones and displays then cannot connect.

The service always prints the address it listens on when it starts, and the **Service** page shows it under **Listens on**. Only one program can listen on a port: if another one uses it, the tray says "Another program uses the address …". Close that program or choose another address.

> **Note:** A firewall on the computer must let other devices in. On Windows, allow access in private networks when the firewall asks at the first start (see [Windows](installation/windows.md)).

SlotPilot speaks plain HTTP. It has no HTTPS and no certificates of its own, and it loads nothing from the internet.

## Phones and displays

Race views, the phone view and the chaos button open by link or QR code, without a login. A phone needs to be on the same network as the service. Guests who are not on your Wi-Fi yet can join it with the first QR code of the [guest sign-up](../race-control/guest-sign-up.md).

To open a view on a display or phone:

1. Open **Displays** → **Set up a display** in the menu.
2. Choose lanes and a design, or a saved view.
3. Open the link on the display, or scan its QR code with the phone.

A line on that page says which address its links and QR codes use, and warns when phones cannot reach them.

The tray's menu shows the same address as "Address for phones: …". A click on it opens **Set up a display** at that address, with its QR codes. "Address for phones: no network" means the computer is on no network; "Reachable on this computer only" means the service listens on this computer only.

## The address for displays

Links and QR codes need an address that phones and displays can reach. `localhost` only works on the service's own computer, so SlotPilot needs to know its address on the network. Administrators set it under **Admin** → **Settings** → **Network**, in **Address for displays and phones**:

- **Automatic** (the default): the service works out its address on the local network from the address it listens on and the computer's network interfaces. It prefers the interface it uses towards other networks and leaves out those of virtual machines, containers and VPNs. It looks again each time, so a changed network shows at once.
- **Fixed address**: always used. Enter it in **Address**, e.g. `http://192.168.1.20:8080`, or a host name in your home network such as `http://slotpilot.local:8080`. It is `http://` or `https://`, a host name or IP address and maybe a port, nothing else. Without a scheme, `http://` is taken.

Click **Save** to keep the choice.

<!-- screenshot: Admin → Settings → Network, Automatic chosen with the line "Worked out right now: …" -->

The page shows the automatic address as it is right now ("Worked out right now: …"), so you can compare it with a fixed one. When there is none, it says why:

- "this computer is on no network", or
- "the service listens on this computer only" (`SLOTPILOT_ADDR` is `127.0.0.1:…`).

How **Set up a display** picks the address for its links:

- With a fixed address, every link and QR code uses it.
- With **Automatic**, links use the worked-out address only while the page is open on the service's own computer (`localhost`, `127.…`, `::1`). Opened from another device, the links keep the address that device used, which works for other devices as well.

Choose a fixed address when the automatic one is wrong, for example when the computer has several networks, or when your network gives the computer a host name that stays the same while its IP address changes.

## Other programs and web pages

Other programs can read and control SlotPilot through its [API](../reference/api.md). Programs log in with an [API token](users-and-tokens.md#api-tokens).

Web pages from other addresses, such as a stream overlay running in a browser, may read everything that is public without a login: results, records, statistics, the run under way, presets and similar. To let a page of another address do more, an administrator allows its address:

1. Open **Admin** → **API tokens**.
2. Under **Allowed web addresses**, enter the address of the page, e.g. `http://overlay.local:3000`.
3. Click **Allow**.

Each change applies at once. Pages from an allowed address may call every part of the API in the browser, but only with an API token, never with the login of the browser. **Remove** takes an address off the list again. An address is `http://` or `https://`, a host name and maybe a port, nothing else; you can allow at most 32. Only an administrator logged in as a user can change this list, not a program with a token.
