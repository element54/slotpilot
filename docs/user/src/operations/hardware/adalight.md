# Adalight start lights

An LED strip or an LED matrix can show the start lights at the track as five-light start lights, a traffic light or a drag tree, with yellow during a pause, in step with the start lights on screen. This page shows which LED controllers work, how you set the light up, and how you test it.

The start lights themselves (when they are used, whether the track power is on during the countdown, false starts) are set in the race profile: see [Start lights and false starts](../../race-control/start-lights.md).

## Which controllers work

SlotPilot drives the LEDs over a serial port with the open Adalight protocol. That works with:

- a controller running **WLED**, connected by its USB cable;
- a box with an Adalight sketch, as sold with light strips for screens.

The LED start light only shows the lights. It has no inputs, no track power and no clock of its own, so it can never be the main device. Your track needs another device for the lap sensors: see [Several devices per track profile](several-devices.md).

It has no outputs either: if you make a device that has start lights at its outputs an LED start light, SlotPilot asks first, as those start lights go when you save.

## Setting it up

1. On the track profile's **Devices** tab, add a device of the kind **LED start light (Adalight, WLED)** (see [Choosing a device in a track profile](../hardware.md#choosing-a-device-in-a-track-profile)). Its **On failure** is proposed as **Only warn**: if the light fails, the start lights on screen go on.
2. In the device's settings, fill in the fields below.
3. Go to the **Start lights** tab. The LED start light is listed there as a start light of its own; set its [LEDs](#led-order) and [lamps](#lamps) as below.
4. Click **Save**.

| Field | What to enter |
|---|---|
| **Port** | The serial port of the LED controller. On Linux, prefer the name under `/dev/serial/by-id` (see [Serial ports](../hardware.md#serial-ports)); the service needs the `dialout` group (`uucp` on Arch Linux; see [Access to the controller on Linux](../hardware.md#access-to-the-controller-on-linux)). |
| **Speed (baud)** | The speed the LED controller listens at, up to 2 Mbit (2000000 baud), 115200 by default. WLED listens at 115200 unless its settings say otherwise. |
| **Switch WLED to this speed** | Tick it for a WLED controller to run it faster. SlotPilot connects at 115200 baud and moves WLED to the speed chosen, also each time it connects again. WLED does not know 250000 and 2000000 baud. |

The page shows how long one picture takes to send at that speed; the light comes that much later than on screen.

## LED order

In the **Start lights** tab, choose the **Shape**:

- **Strip**: enter the number of **LEDs**.
- **Matrix**: enter **Rows** and **Columns**, the corner of the **First LED** (**top left**, **top right**, **bottom left**, **bottom right**), and tick **Zigzag: every other row is wired the other way** if the rows are wired back and forth.

The LEDs are wired row by row from the first LED on, all seen from the front. If yours are wired column by column, enter the matrix turned by 90°.

SlotPilot follows the wiring. The editor always shows the LEDs as seen from the front, numbered row by row from the top left.

A light has 1 to 1024 LEDs. A new one is a strip of 50 LEDs.

**Brightness (%)** is 1 to 100, 50 by default.

> **Note:** Many LEDs at full brightness need more current than a USB port gives.

## Lamps

An LED start light has the lamps of its **Type**, chosen above its LEDs as for every start light (see [Start lights](../../race-control/track-profiles.md#start-lights)): five-light start lights **Red 1** to **Red 5**, **Green** and **Yellow**; a traffic light **Red**, **Yellow** and **Green**; a drag tree **Amber 1** to **Amber 3**, **Green** and **Red**. Each lamp lights the LEDs you give it:

1. Choose a lamp under **Lamp to give LEDs to**.
2. Click or drag over the LEDs it should light. Starting on one of its LEDs takes them away again.

At first the lamps share the LEDs in equal areas along the longer side, in the order above: the five reds of five-light start lights (green and yellow light them all), three areas for a traffic light, five for a drag tree.

- **Distribute again** spreads the lamps over the LEDs anew.
- Changing the type spreads the lamps of the new type if they were still as spread; otherwise the lamps the new type has keep their LEDs and the others lose them.
- An LED may belong to several lamps; the dots show their colours. A drag tree's ambers are the same amber as the yellow.
- With fewer than five reds on five-light start lights, the last stays on until the start.
- Untick **Yellow flashes (otherwise steady)** for a steady yellow during a pause (**The ambers flash (otherwise steady)** for a drag tree).

Like every start light, it shows the start modes of its type and stays dark in the others, and needs LEDs for the lamps a start mode uses (see [Lamps at the track](../../race-control/start-lights.md#lamps-at-the-track)).

![The Start lights tab with an LED matrix of 8 rows and 40 columns as five-light start lights: five round red lamps, Red 1 chosen and its LEDs marked, the dots of the other lamps on their LEDs.](../../images/operations/led-start-light.png)

## Testing a lamp

1. Choose the track profile in setup and wait until the LED start light is connected.
2. Open **Admin** → **Track & devices** → **Test track profile**.
3. In the section of the LED start light, click a lamp's button (the lamps of its type, as under [Lamps](#lamps)). It lights that lamp alone, so you see which LEDs it has.
4. Click **All off** when you are done.

This works only in setup and with the device connected; the race takes the light over at the start.

**Test connector** does not take an LED start light.

When SlotPilot closes the connection on purpose, the LEDs go dark.
