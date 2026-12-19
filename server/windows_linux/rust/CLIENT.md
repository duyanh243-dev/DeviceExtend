# Client side: connected devices list

The server Dashboard has a **Connected devices** card listing each device: display number · name · ID (Debug only) · battery (with a lightning bolt while charging) · **Disconnect** button. Anything the server cannot read is shown as `n/a`. Everything goes over the **TCP 1218 control channel** (the same channel as HELLO/AUTH/RES, one command per line ending in `\n`). The security protocol is unchanged, see `SECURITY.md`.

## 1. Send the battery level (client -> server) - optional but recommended

```
BATTERY,<percent>,<charging>
```

- `<percent>`: integer 0-100. If unreadable, send `-1` (or leave empty) and the server shows `n/a`.
- `<charging>`: `1` = charging (lightning bolt shown), `0` = not charging. If unknown, leave empty: no bolt is shown.
- Send it **after receiving `ALLOW`** (when the server has security off, right after connecting). It may be sent before or after the `RES` line.
- Send once right after getting in, then again **when the value changes or about every 30 seconds**. The server does not reply to this line.
- Examples: `BATTERY,85,1\n`, `BATTERY,-1,0\n`.

| Platform | How to read the battery |
|---|---|
| Android | `registerReceiver(null, IntentFilter(ACTION_BATTERY_CHANGED))`: `level*100/scale`; charging when `EXTRA_STATUS` is `BATTERY_STATUS_CHARGING` or `FULL` (or `EXTRA_PLUGGED != 0`) |
| iOS | `UIDevice.current.isBatteryMonitoringEnabled = true`; `batteryLevel` (0.0-1.0, `-1` if unknown) x 100; `batteryState == .charging \|\| .full` |
| Lumia / UWP | `Windows.Devices.Power.Battery.AggregateBattery.GetReport()`: `RemainingCapacityInMilliwattHours * 100 / FullChargeCapacityInMilliwattHours`; `Status == BatteryStatus.Charging` |

Devices without a battery (TV boxes, Android TV sticks, ...) should **send nothing**; the server shows `n/a`.

## 2. Receive the disconnect command (server -> client)

When the user clicks **Disconnect**, the server sends:

```
DISCONNECT,KICKED
```

and then closes the control channel. The client should:

1. On receiving `DISCONNECT,...` **or** when the control channel closes: treat the connection as lost, **close the video, audio, mouse, keyboard and touch ports too** and return to the connection screen. The server only closes the control channel and revokes the IP's access (new connections to data ports are refused); data streams already running stop when the client closes them.
2. Show a message such as "Disconnected by the PC".
3. **Not reconnect immediately**: a device set to "Always allow" would get straight back in without asking, so an automatic reconnect loop makes the Disconnect button useless. Wait for the user to connect again (or wait a few dozen seconds).

## 3. Displayed display number

The display number is the **output index** the server is streaming to the device (the same number as *Monitor Output Index* in Settings; when a virtual display is used, it is the virtual display that was just enabled). It appears after the client sends `RES`; the client does nothing extra.

## 4. Old clients

Clients that do not send `BATTERY` keep working (battery shows `n/a`). When the Python build receives a `BATTERY` line it ignores it; the Rust build records it; neither disconnects because of it.
