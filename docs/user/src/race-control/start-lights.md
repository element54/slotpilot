# Start lights and false starts

This page explains when the start lights count down, in which start mode, how they look and what a false start does.

![The start lights over a race view: five columns of red lights, three of them lit.](../images/race-control/start-lights.png)

Start lights count down as in Formula 1:

1. Five red lights come on, one per second.
2. They go out after a random wait of 0.2 to 3 seconds. Lights out is the start.
3. Then they show green for a moment.

During a pause they show yellow.

They show on the **Race** page, in every race view with tones, and on lamps at the track if the track profile wires them.

## Start modes

The race profile's **Start lights** tab (with **Use start lights** on) chooses a start mode for each occasion:

- **Before every race and every heat**;
- **Before every qualifying run**;
- **Before resuming after a pause or chaos**.

The start modes are **Formula 1**, **Traffic light**, **Drag tree Sportsman**, **Drag tree Pro**, **Start by race control** and **Le Mans start**; the Le Mans start only before a race. **None (at once)** starts or resumes without a countdown.

> **Note:** So far every start mode counts down as the Formula 1 lights above.

Race profiles saved before there were start modes keep their start lights: an occasion that was on is **Formula 1**, one that was off is **None (at once)**.

## False starts

A car that passes start/finish while the lights are red makes a false start. The race profile says what happens:

- **Call off the start**: the countdown stops and "False start: … Start called off" is announced. Click **Start** again.
- **Only announce it, the start goes ahead**.

The race profile can also give an automatic penalty for a false start (see [Penalties and corrections](penalties-and-corrections.md)).

With **Track power on while the lights count down** (on by default), a driver who leaves too early makes a false start. Switched off, the power comes only with the start.

For 2 seconds after a pause began (**Grace time after a pause (s)**), a pass while the lights count down to resume is no false start, since the cars still roll out.

> **Note:** A controller with start lights of its own, such as a digital system, times the countdown itself and judges false starts itself.
