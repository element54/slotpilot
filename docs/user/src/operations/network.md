# Network and display address

This page helps you make SlotPilot reachable for the displays, phones and other devices at your track, and choose the address that links and QR codes carry.

- [Where the service listens](#where-the-service-listens): its address and port
- [Phones and displays](#phones-and-displays): opening a view by link or QR code
- [The address for displays](#the-address-for-displays): the address in links and QR codes
- [Other programs and web pages](#other-programs-and-web-pages): the API, stream overlays and race views in frames of other pages
- [What goes to the internet](#what-goes-to-the-internet): nothing, unless an administrator asks for it

## Where the service listens

SlotPilot is one service on the computer wired to your track. Every browser on the same network reaches it at that computer's address and port, for example `http://192.168.1.20:8080`. On the computer itself, `http://localhost:8080` works too.

| Where it listens | How |
|---|---|
| **Default**: every address of the computer, port 8080 | `0.0.0.0:8080`, nothing to set. |
| **Another port or address** | Set the environment variable `SLOTPILOT_ADDR` before the service starts, e.g. `SLOTPILOT_ADDR=0.0.0.0:80`. |
| **This computer only** | `SLOTPILOT_ADDR=127.0.0.1:8080` (or `[::1]:8080`) keeps every other device out. Phones and displays then cannot connect. |
| **IPv6** | An IPv6 address goes in square brackets: `SLOTPILOT_ADDR=[::]:8080` for every IPv6 address of the computer, or one address such as `[fd00::20]:8080`. Whether `[::]` takes IPv4 connections as well depends on the operating system's settings; SlotPilot does not change them. |

For the system service on Linux, put `SLOTPILOT_ADDR` in `/etc/default/slotpilot` and restart the service (see [Settings](installation/linux.md#settings)). The tray hands its own environment to the service it starts.

The service always prints the address it listens on when it starts, and the **Service** page shows it under **Listens on**.

Only one program can listen on a port. If another one uses it, the tray says "Another program uses the address …". Close that program or choose another address.

> **Note:** A firewall on the computer must let other devices in. On Windows, allow access in private networks when the firewall asks at the first start (see [Windows](installation/windows.md)).

SlotPilot speaks plain HTTP. It has no HTTPS and no certificates of its own, and it loads nothing from the internet by itself (see [What goes to the internet](#what-goes-to-the-internet)).

SlotPilot does not announce itself on the network: there is no `slotpilot.local` of its own. It only searches the network for [OSRP devices](hardware/osrp.md). Phones and displays reach it by its IP address, or by a host name that your network gives the computer.

## Phones and displays

Race views, the phone view and the chaos button open by link or QR code, without a login. A phone needs to be on the same network as the service. Guests who are not on your Wi-Fi yet can join it with the first QR code of the [guest sign-up](../race-control/guest-sign-up.md).

To open a view on a display or phone:

1. Open **Public** → **Set up a display** in the menu.
2. Choose lanes and a design, or a preset.
3. Open the link on the display, or scan its QR code with the phone.

A line on that page says which address its links and QR codes use, and warns when phones cannot reach them.

The tray's menu shows the same address as "Address for phones: …". A click on it opens **Set up a display** at that address, with its QR codes. Two other texts can show there:

- "Address for phones: no network": the computer is on no network.
- "Reachable on this computer only": the service listens on this computer only.

## The address for displays

Links and QR codes need an address that phones and displays can reach. `localhost` only works on the service's own computer, so SlotPilot needs to know its address on the network.

Administrators set it under **Admin** → **System** → **Network**, in **Address for displays and phones**, and click **Save** to keep the choice:

- **Automatic** (the default): the service works out its address on the local network. It looks again each time, so a changed network shows at once.
- **Fixed address**: always used. Enter it in **Address**, e.g. `http://192.168.1.20:8080`, or a host name your network gives the computer, such as `http://track-pc:8080`.

![The network settings page with Automatic chosen, the line "Worked out right now: http://192.168.1.20:8080" below it, Fixed address as the other choice and the Save button.](../images/operations/network-settings.png)

How **Automatic** works out the address: from the address the service listens on and the computer's network interfaces. It prefers the interface it uses towards other networks and leaves out those of virtual machines, containers and VPNs.

**Automatic** picks an IPv4 address, also when the service listens on `[::]`; phones then reach it only if the computer takes IPv4 connections there too. When `SLOTPILOT_ADDR` names one address, IPv4 or IPv6, that address is taken, e.g. `http://[fd00::20]:8080`.

A fixed address is `http://` or `https://`, a host name or IP address and maybe a port, nothing else; an IPv6 address goes in square brackets, e.g. `http://[fd00::20]:8080`. Without a scheme, `http://` is taken.

The page shows the automatic address as it is right now ("Worked out right now: …"), so you can compare it with a fixed one. When there is none, it says why:

- "this computer is on no network", or
- "the service listens on this computer only" (`SLOTPILOT_ADDR` is `127.0.0.1:…` or `[::1]:…`).

How **Set up a display** picks the address for its links:

- With a fixed address, every link and QR code uses it.
- With **Automatic**, links use the worked-out address only while the page is open on the service's own computer (`localhost`, `127.…`, `::1`). Opened from another device, the links keep the address that device used, which works for other devices as well.

Choose a fixed address when the automatic one is wrong. That happens, for example, when the computer has several networks, or when your network gives the computer a host name that stays the same while its IP address changes.

## Other programs and web pages

Other programs can read and control SlotPilot through its [API](../reference/api.md). Programs log in with an [API token](users-and-tokens.md#api-tokens).

Web pages from other addresses, such as a stream overlay running in a browser, may read everything that is public without a login: results, records, statistics, the run under way, presets and similar.

To let a page of another address do more, an administrator allows its address:

1. Open **Admin** → **Access** → **API tokens**.
2. Under **Allowed web addresses**, enter the address of the page, e.g. `http://overlay.local:3000`.
3. Click **Allow**.

Each change applies at once. **Remove** takes an address off the list again.

Pages from an allowed address may call every part of the API in the browser, but only with an API token, never with the login of the browser.

> **Note:**
>
> - An address has the same form as a fixed address: `http://` or `https://`, a host name and maybe a port.
> - You can allow at most 32 addresses.
> - Only an administrator logged in as a user can change this list, not a program with a token.

Another page may also show SlotPilot's pages in a frame, for example a race view on the club's own page; that needs no setting. SlotPilot's pages themselves load everything only from SlotPilot: scripts, styles, fonts, images and sounds from other addresses are refused by the browser.

## What goes to the internet

SlotPilot runs without the internet. The service connects to it only when an administrator clicks one of these:

| Click | Where the service connects | What it sends |
|---|---|---|
| **Check for a new version** on the **Service** page | `api.github.com`, over HTTPS | A request for the list of SlotPilot's versions, with the program name "SlotPilot". Not your version, your system, or anything about your track or users. |
| **Load the voice list** and **Download** in the speech settings | The official Piper voice collection on `huggingface.co`, over HTTPS | A request for the list or the voice, with SlotPilot's version (see [Installing voices](../race-control/announcements.md#installing-voices)). |

As with every connection, the other side sees your internet address. The links to a new version open in your browser and lead to `github.com`.

Announcements spoken by the browser may go over the internet too, depending on the browser (see [Announcements](../race-control/announcements.md)).
