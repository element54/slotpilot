# OSRP: Open Slot Racing Protocol

Version 1.0, draft. This specification is licensed under
[CC BY 4.0](LICENSE); the [test vectors](test-vectors/) are dedicated to the
public domain under CC0 1.0, so that anyone may build devices and hosts that
speak OSRP.

OSRP is how a race management host (such as SlotPilot) talks to a track
controller ("device") whose firmware is open: an Arduino, an ESP32, an
RP2040, a Raspberry Pi on the network. One protocol covers analog and
digital tracks and every transport: USB or UART serial, TCP and Bluetooth LE
carry the same text lines.

The key words MUST, MUST NOT, SHOULD and MAY are used as in RFC 2119.

## 1. Principles

- **The device reports what happens, stamped with its own clock.** On an
  analog track that is a debounced level change of an input pin; on a
  digital track a car recognised at a sensor. Laps, minimum lap times,
  refuelling, penalties and chaos are the host's business.
- **No lanes, no races.** OSRP knows pins, sensors and car ids. Which pin or
  car is which lane is the host's configuration.
- **Capabilities, not models.** The device says what it can do (section 6).
  The host uses only what is reported.
- **No pass gets lost.** Events carry sequence numbers; the host
  acknowledges them; the device keeps unacknowledged events in a ring buffer
  and sends them again when asked, or after a short break in the connection.
- **Safe state.** A device that hears nothing from the host for a while
  switches every output to its safe level (e.g. track power off).
- **Readable.** Lines are short ASCII text that a person can read and type
  in a serial terminal.

## 2. Lines

A line is ASCII text ending in `\n` (a `\r` before it is ignored), at most
255 bytes long without the line end. Text in double quotes MAY be UTF-8.

```
<kind>[<number>] <WORD> [arguments …] [key=value …] [*<CRC>]
```

Fields are separated by one space. A field is a token (printable ASCII but
space, `"` and `*`), a quoted string (`"…"`, with `\"` and `\\` as the only
escapes), or a token ending in `=` followed at once by a quoted string
(`name="Basement"`, which reads as `name=Basement`).

| Kind | Direction | Meaning |
| --- | --- | --- |
| `C<n>` | host → device | Command number `n` (1–65535, then 1 again). |
| `R<n>` | device → host | Response to command `n`: zero or more data lines `R<n> <WORD> …`, then exactly one final line `R<n> OK …` or `R<n> ERR <code> ["text"]`. |
| `E<s>` | device → host | Event with sequence number `s` (1 to 2³²−1, counting from 1 at every start of the device). Buffered until acknowledged. |
| `A<s>` | host → device | Acknowledges every event up to and including `s`. No response. |
| `N<s>` | host → device | Asks to send the events again from `s` on (a gap or a corrupt line). No response. |
| `T` | device → host | Tick: `T <time>`, the device clock now. Not numbered, not buffered. |
| `L` | device → host | Log line: `L <level> "text"` with `level` one of `error`, `warn`, `info`, `debug`. Not numbered, not buffered; for diagnosis only. |

**Checksum.** A line MAY end in a space, `*` and four upper-case hex digits:
CRC-16/CCITT-FALSE (polynomial 0x1021, initial value 0xFFFF, no reflection,
no final XOR; the check value of `123456789` is `29B1`) over every byte
before that space. Hosts and devices MUST send it. A received line without a
checksum MUST be accepted (so people can type commands); a line with a wrong
checksum MUST be dropped.

**Values.**

- *Times* are whole microseconds of the device clock since the device
  started, as unsigned decimal numbers up to 2⁶⁴−1. The clock MUST NOT run
  backwards while the device runs. A device whose counter is narrower MUST
  extend it.
- *Pins* are numbered 1–64. The device chooses the numbers and gives each
  pin a label for people (e.g. `GPIO4`, `D22`). On an ESP32 the pin number
  SHOULD be the GPIO number.
- *Levels* are `H` and `L`, the electrical level. Which level means "active"
  is the host's configuration.

**Compatibility.** Unknown `key=value` fields MUST be ignored. An unknown
command MUST be answered with `ERR unknown_command`. A host MUST acknowledge
unknown events and otherwise ignore them. Within one major version, minor
versions only add.

**Repetition.** Commands set states rather than toggle them, so repeating one
is harmless. A host that gets no final response within 1 s MAY send the same
command again with the same number; the device then answers again.

**Error codes:** `auth_required`, `auth_failed`, `bad_args`,
`unknown_command`, `unsupported` (capability missing), `no_such_pin`,
`pin_cannot` (the pin cannot do that), `pin_in_use`, `not_configured`,
`busy`, `too_long`, `storage`, `update_failed`, `internal`.

## 3. Transports

| Transport | Details |
| --- | --- |
| **Serial** (USB CDC-ACM or UART) | UART at 115200 baud, 8N1, unless configured otherwise; USB CDC ignores the baud rate. OSRP has no USB vendor or product id of its own: the host opens the port it is told to and recognises the device by `HELLO`. The host SHOULD keep DTR and RTS deasserted, since many development boards restart when they change. Lines that are not OSRP (boot messages) are dropped by their format or checksum. |
| **TCP** | Port 7350. One connection at a time: a new connection replaces the old one, so a host that restarted can connect at once. Devices announce themselves by mDNS (section 3.1). |
| **Bluetooth LE** | Service `e851b854-500b-458e-b8c2-f2f49bc8574d`; characteristic to the device (write without response) `9c590e76-ae06-46bb-93cc-816239508219`, from the device (notify) `c8fb700f-9b9b-4979-a065-a26059653a9d`. Both carry a byte stream: lines are split into pieces of the negotiated MTU and joined again at `\n`. The device name starts with `OSRP`. The characteristics require an encrypted link: the device is paired (bonded) once. |

### 3.1 Discovery by mDNS

A device that listens on TCP MUST announce itself by multicast DNS
(RFC 6762) with DNS-based service discovery (RFC 6763), so that hosts find
it on the local network without an address typed in:

- Service type `_osrp._tcp`, on the port it listens on (7350 unless
  configured otherwise).
- Instance name: the device's `name` if it has one, else `OSRP <uid>`;
  host name `osrp-<uid>.local` (uid in lower case).
- TXT record, with the same values as `HELLO`: `proto` (e.g. `1.0`), `uid`,
  `board`, `fw`, and `name` if set. Keys that a host does not know are
  ignored; a host MUST NOT rely on the TXT record alone, but checks `HELLO`
  after connecting.
- The device updates the record when its name or firmware changes.

A host SHOULD browse for `_osrp._tcp` to offer the devices found, and
SHOULD remember a device by its `uid`, not by its address, so that a new
address from DHCP does no harm. mDNS stays in the local network; nothing
reaches the internet.

## 4. Session

### 4.1 Hello

The host opens every session with `HELLO` and the highest major version it
speaks. The device MUST NOT send events before `START`; it MAY send `T` and
`L` lines at any time.

```
C1 HELLO 1
R1 OK proto=1.0 fw=0.1.0 board=esp32-s3 uid=7C1F0A93D2E4 name="Basement" boot=5D21A7F0 cfg=9A3E last=0
```

| Field | Meaning |
| --- | --- |
| `proto` | The device's protocol version, `major.minor`. A device that does not speak the host's major answers `ERR unsupported`. |
| `fw`, `board` | Firmware version and board, for people. |
| `uid` | A fixed id of this device (e.g. from the chip), hex. |
| `name` | A name people gave it (capability `persist`), else empty. |
| `boot` | A random id of this start of the device, hex. A changed `boot` means the device restarted: its clock and buffer are new. |
| `cfg` | The checksum of the configuration in force (section 4.3), `0` for none. |
| `last` | The last event sequence number given. |
| `auth` | The authentication methods the device offers, e.g. `hmac` (section 7); missing for none. |

### 4.2 Capabilities and pins

```
C2 CAPS
R2 CAP io
R2 CAP persist
R2 OK
C3 PINS
R3 PIN 4 GPIO4 in,out,pullup,pulldown
R3 PIN 5 GPIO5 in,out,pullup,pulldown
R3 PIN 46 GPIO46 in
R3 OK
```

`CAP <name> [key=value …]` names one capability. `PIN <id> <label> <caps>`
names one pin: `in`, `out`, `pullup`, `pulldown`. Pins the device needs for
itself (USB, radio, flash) are not listed.

### 4.3 Configuration (capability `io`)

The configuration is taken as a whole: between `CFG BEGIN` and `CFG END` the
device collects it; `END` checks it and puts it in force. If anything is
wrong, the configuration before stays in force.

```
C4 CFG BEGIN
C5 CFG IN 4 pull=up debounce=500
C6 CFG IN 46 pull=up debounce=20000
C7 CFG OUT 5 init=H safe=L
C8 CFG WATCHDOG 2000
C9 CFG END save=1
R9 OK cfg=87E4
```

- `CFG IN <pin> [pull=up|down|none] [debounce=<µs>]`: an input. Default
  `pull=none`, `debounce=0`. The event carries the time of the *first* edge;
  it is sent once the new level has been stable for `debounce` µs. Shorter
  pulses are not reported.
- `CFG OUT <pin> [init=H|L] [safe=H|L]`: an output, set to `init` when the
  configuration comes into force and to `safe` in the safe state. Default
  `init=L`; `safe` defaults to `init`.
- `CFG LINK <input> <output> when=H|L set=H|L [mode=latch|follow]`: links
  a configured input to a configured output in the device (section 4.5).
  Default `mode=latch`. An input may be linked to several outputs.
- `CFG WATCHDOG <ms>`: how long without a line from the host before the safe
  state (section 4.6); `0` turns it off. Default 2000.
- `CFG END [save=1]`: puts it in force. With `save=1` (capability `persist`)
  the device also stores it and uses it after power-up, outputs at `safe`
  until a host connects.
- `CFG CLEAR`: no configuration; every pin floats.

`cfg` is the CRC-16 (as in section 2) over the configuration lines between
`BEGIN` and `END`, each as its words after `CFG` joined by single spaces and
followed by `\n`, in the order sent. A host that would send a configuration
with the checksum the device reports MAY skip sending it.

### 4.4 Events

```
C10 START from=1
R10 LEVEL 4 H
R10 LEVEL 46 H
R10 OK
E1 IN 4 L 18350211
E2 IN 4 H 18352874
A2
```

- `START from=<s>`: start sending events, the first being number `s`. The
  data lines give the level of every configured input now. A new session
  starts at `last + 1` from `HELLO`; a session that continues after a break
  (same `boot`) starts after the last acknowledged event. If `s` is older
  than the buffer, the response says `lost=<count>` and the events start at
  the oldest buffered one.
- `IN <pin> <level> <time>`: a configured input changed to `level`.
- `LOST <count> <time>`: the buffer overflowed; `count` events were dropped.
- `SAFE <time>`: the watchdog switched the outputs to the safe state
  (section 4.6), e.g. cut the track power. Buffered like every event, so a
  host that continues the session after a break learns when it happened.

The host acknowledges at least every 250 ms while events arrive. If no event
is acknowledged for 1 s while some are unacknowledged, the device sends
again from the first unacknowledged. The host drops numbers it already has
and asks with `N<s>` when it sees a gap or a corrupt line. The ring buffer
MUST hold at least 256 events.

### 4.5 Outputs

```
C11 OUT 5=H 6=L
R11 OK
C12 IO
R12 LEVEL 4 H
R12 LEVEL 5 H
R12 OK
```

`OUT` sets one or more configured outputs at once. `IO` gives the level of
every configured pin. Blinking (e.g. a yellow start light) is the host's
doing.

**Links.** A link switches an output in the device itself, within
microseconds and even while the host is busy or gone, e.g. a chaos button
that cuts the track power at once. When the debounced input reaches `when`,
the device sets the output to `set` and *holds* it:

- `mode=latch` (a button): the output stays held until the host sends
  `RELEASE <output> …`.
- `mode=follow` (a switch): the output is held while the input stays at
  `when` and is released when it leaves it (or by `RELEASE`).

While an output is held, `OUT` for it is answered `OK` but only remembered;
on release the output takes the level last asked for by `OUT` (else its
`init`). So a host that has not yet seen the button can never switch the
power on again by mistake. The device reports both as events:
`LINK <output> held <time>` and `LINK <output> released <time>`, besides the
input's own `IN` event. `IO` gives the level the output has, held or not.
Links count in the configuration checksum like every other line.

### 4.6 Tick, clock and safe state

- The device sends `T <time>` at least every 250 ms. The host takes it as
  the device clock now and as a sign of life; after 1.5 s without any line
  the connection counts as broken.
- The host sends a line at least every second (`C<n> PING` if nothing else;
  the response is `OK <time>`). After the watchdog time without a valid line
  from the host, the device switches every output to its safe level,
  reports it with the event `SAFE` and keeps buffering events. The host
  chooses the watchdog time (`CFG WATCHDOG`) and SHOULD treat a break
  shorter than it as harmless: the outputs never changed. After a new
  session, or a session continued after a break, the host sets the outputs
  again; the first `OUT` ends the safe state.
- `TIME` answers `OK <time>`.

### 4.7 Bye

`BYE`: the device switches to the safe state, keeps its buffer and
configuration and waits for the next session.

## 5. Digital tracks (capabilities `cars`, `halt`, `lights`)

A digital device recognises cars by their id (e.g. the infrared code that
digital cars send) or bridges to a digital central unit. It reports cars at
sensors instead of levels:

```
C20 CFG SENSOR 1 pin=4
E40 CAR 1 3 18350211
C21 DRIVE halt
C22 DRIVE free
C23 LIGHTS start
E41 LIGHTS 1 20000000
E46 GO 25731400
E47 FALSESTART 2 25100000
```

- `CFG SENSOR <sensor> [pin=<pin>]`: a sensor with number `sensor`, on a pin
  if the device recognises cars itself.
- `CAR <sensor> <car> <time>`: car `car` passed sensor `sensor`.
- `DRIVE free|halt|countdown` (`halt`): let every car drive, stop them all,
  or hold them for the start lights.
- `LIGHTS start|stop` (`lights`): the device runs start lights of its own;
  it reports `LIGHTS <red lights on> <time>`, `GO <time>` (lights out, the
  start) and `FALSESTART <car> <time>`.

The host decides which car id is a lane and what each sensor means (start
and finish, timing point, refuel zone, speed trap).

## 6. Capabilities

Every device MUST support `HELLO`, `CAPS`, `START`, `PING`, `TIME`, `BYE`,
acknowledgement and sending again, and ticks.

| Capability | Meaning | Lines |
| --- | --- | --- |
| `io` | configurable inputs and outputs (analog tracks: sensors, relays, buttons, lamps), with links between them | `PINS`, `CFG IN/OUT/LINK/WATCHDOG/CLEAR`, `IN`, `LINK`, `OUT`, `RELEASE`, `IO` |
| `persist` | stores its configuration and name | `CFG END save=1`, `NAME "…"` |
| `update` | firmware update over the connection (section 8), authenticated; `max=<bytes>` | `UPDATE …`, `AUTH`, `KEY` |
| `bootloader` | restarts into its maker's bootloader, authenticated | `BOOTLOADER`, `AUTH`, `KEY` |
| `cars` | recognises car ids at sensors; `max=<highest id>` | `CFG SENSOR`, `CAR` |
| `halt` | stops and releases every car at once | `DRIVE` |
| `lights` | runs start lights of its own | `LIGHTS`, `GO`, `FALSESTART` |

Reserved for later versions: `car_settings` (speed, brake and fuel per car),
`telemetry` (throttle values, not buffered), `sync_out`/`sync_in` (section
9), `adc`, `pwm`.

## 7. Security

Racing itself needs no authentication in version 1.0: serial links are
local, TCP is meant for the local network only, and Bluetooth LE relies on
its own pairing. **Changing the device's firmware does**, since otherwise
anyone who reaches the device could replace it.

### 7.1 Authentication (`hmac`)

A device with the capability `update` or `bootloader` MUST support the
method `hmac` and list it in `HELLO` as `auth=hmac`. It answers `UPDATE`
and `BOOTLOADER` with `ERR auth_required` until the session is
authenticated; everything else works without.

```
C40 AUTH hmac
R40 OK nonce=9F3C51A2E07B44D1C8A6F2B0915E3D7A
C41 AUTH hmac proof=5be1…
R41 OK
```

- The key is a random 32-byte secret shared by the device and the host,
  which keeps it per device `uid`.
- `AUTH hmac` answers a fresh random nonce of 16 bytes (hex). The host
  answers with `proof` = HMAC-SHA256(key, nonce bytes followed by the ASCII
  `uid`), as 64 hex digits. The device answers `OK`, or `ERR auth_failed`
  and waits at least one second before it takes the next `AUTH`. Each nonce
  is good for one proof only.
- The session stays authenticated until the connection ends or `BYE`.
- The key never crosses the link after it is set, so a listener on the
  network cannot learn it.

### 7.2 Setting the key

- `KEY set <64 hex digits>` sets the key. A device without a key takes it
  **only over a serial link** (USB or UART), which needs a cable at the
  device. A device with a key takes a new one only in an authenticated
  session.
- `KEY clear` removes it, in an authenticated session only.
- A forgotten key is cleared on the device itself, e.g. by holding a button
  at power-up; the firmware documents how. Clearing the key never clears
  the firmware.
- A device without a key refuses `UPDATE` and `BOOTLOADER` with
  `ERR auth_required` too: it must get a key first.

### 7.3 Later

So that more can be added without a new major version:

- `HELLO` is always answered. A device MAY list further methods in `auth=`
  and MAY ask for authentication for more commands (e.g. every command but
  `BYE`, with no events until then), answering them `ERR auth_required`.
- TLS for TCP would wrap the stream before the first line; the lines stay
  the same.
- Signed firmware images (checked by the device against a public key it
  keeps) may follow, so that even an authenticated host can only install
  firmware from its maker.

A host that does not know a method in `auth=` reports that the device wants
authentication rather than failing silently.

## 8. Firmware update (capability `update`)

Only in an authenticated session (section 7) and only while no race runs.
The device writes the new image to a second slot
and switches only after checking it; if the new firmware fails to start, it
falls back to the old one.

```
C30 UPDATE BEGIN size=148512 sha256=3f9a… version=0.2.0
R30 OK chunk=144
C31 UPDATE DATA 0 <Base64 of 144 bytes>
R31 OK
…
C900 UPDATE END
R900 OK
C901 UPDATE APPLY
R901 OK
```

- `DATA <offset> <base64>` may be repeated; the host MAY send up to 8 blocks
  before waiting for their responses.
- `END` checks the SHA-256 and answers `ERR update_failed` if it does not
  match; the old image stays.
- `APPLY` restarts the device, which then has a new `boot` and reports its
  new `fw` in `HELLO`.

## 9. Several devices (reserved)

Each device has its own clock. Lap times are exact without synchronisation
as long as a lane's start and finish (and its timing points) are on one
device. To compare times of several devices, a later version adds a sync
wire: one device (`sync_out`) sends a short pulse every second on a pin and
reports it as an event `SYNC <time>`; the others (`sync_in`) take it on an
input and report it the same way. The host matches the pulses and so knows
the offset and drift of every clock.

## 10. Example: an analog track with two lanes

```
C1 HELLO 1
R1 OK proto=1.0 fw=0.1.0 board=esp32-s3 uid=7C1F0A93D2E4 name="" boot=5D21A7F0 cfg=0 last=0
C2 CAPS
R2 CAP io
R2 OK
C3 PINS
R3 PIN 4 GPIO4 in,out,pullup,pulldown
R3 PIN 5 GPIO5 in,out,pullup,pulldown
R3 PIN 6 GPIO6 in,out,pullup,pulldown
R3 PIN 7 GPIO7 in,out,pullup,pulldown
R3 OK
C4 CFG BEGIN
C5 CFG IN 4 pull=up debounce=500
C6 CFG IN 5 pull=up debounce=500
C7 CFG OUT 6 init=H safe=L
C8 CFG OUT 7 init=H safe=L
C9 CFG WATCHDOG 2000
C10 CFG END
R10 OK cfg=7196
C11 START from=1
R11 LEVEL 4 H
R11 LEVEL 5 H
R11 OK
T 1520003
E1 IN 4 L 1734550
E2 IN 4 H 1741020
A2
T 1770001
```

Checksums are left out above for reading; the [test vectors](test-vectors/)
have them.
