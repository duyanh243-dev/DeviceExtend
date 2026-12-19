# Connection security (Rust build)

> How connected devices are shown on the Dashboard (battery, Disconnect) is described in `CLIENT.md`.

By default (`[security] enabled = true`) a device must **complete a handshake on the control channel (TCP 1218)** before using any other port. The handshake has two layers:

1. **PIN** (if one is set on the computer): the client proves it knows the PIN with HMAC-SHA256; the PIN never crosses the network.
2. **Approval on the computer**: shown on the Dashboard, where the user clicks Allow / Always allow / Deny. A device set to "Always allow" is not asked again (the PIN is still required).

Once accepted, the server records the device's **IP address**. The video (1212, 1215), audio (1217), mouse (1213), keyboard (1214) and touch (1216) ports **only accept connections from an accepted IP**, so those ports **keep their protocol**: the client only adds the handshake on port 1218 and keeps the 1218 connection open for the whole session. Closing the 1218 connection revokes access (connections already running on other ports keep running until they close). The discovery port (UDP 1219) is unchanged.

## What the client must add

### 1. Device ID
Generate it **once** when the app is installed and store it: a random string of 16 to 64 characters from `[A-Za-z0-9_-]` (for example a UUID without dashes, or 32 random hex characters). This is the "device key" the server uses to remember "Always allow". Send it with a readable **device name** (at most 40 characters, e.g. "Lumia 930", "iPad Mini"). Commas and control characters in the name are dropped.

### 2. PIN entry
The app lets the user enter the PIN (4 to 8 digits) and stores it on the device. If the server says no PIN is needed, skip it.

### 3. Handshake on port 1218 (each line ends with `\n`, ASCII/UTF-8)

```
Client -> HELLO,<device_id>,<device_name>
Server -> CHALLENGE,<nonce>,<pin_required>      nonce = 32 hex characters, pin_required = 1 or 0
Client -> AUTH,<mac>                            pin_required=1: mac = lowercase hex HMAC-SHA256
                                                pin_required=0: send "AUTH," (empty mac)
Server -> WAIT                                  (only when the user must click Allow; show "Waiting for the computer to approve...")
Server -> ALLOW                                 allowed
         or DENY,<reason> and the connection is closed
Client -> RES,<w>,<h>                           as before (and later RES lines, e.g. on rotation)
Server -> OK,<w>,<h>
```

**Computing `mac`:**

```
mac = lowercase_hex( HMAC_SHA256( key = PIN (UTF-8),  message = nonce + ":" + device_id ) )
```

`nonce` is exactly the 32-character hex string the server sent (as text, not decoded to bytes); `device_id` is exactly the string sent in HELLO.

Test vector: PIN `1234`, nonce `00112233445566778899aabbccddeeff`, device_id `device-0001` gives the HMAC message `00112233445566778899aabbccddeeff:device-0001` and `mac` must be `2edd2a6410f326c959ec90ed94aa342f00aed2a509ca7efeeee96edd86dd4fa0`.

### 4. `DENY` codes

| Reason | Meaning | Client should |
|---|---|---|
| `AUTH_REQUIRED` | Security is on but the client did not send HELLO (old app) | Show "App update required" |
| `PIN` | Wrong PIN | Let the user re-enter the PIN |
| `LOCKED` | Wrong PIN 5 times, this IP is locked for 60 seconds | Show "try again in a minute" |
| `USER` | The user clicked Deny | Show "The computer refused" |
| `TIMEOUT` | Nobody clicked within `approve_timeout` seconds (default 30) | Show a timeout, allow retry |
| `NO_UI` | The server has no interface to ask and the device is not remembered | Show that approval is needed on the computer |

After `WAIT` the client must **keep the connection open**; if the client closes it, the request on the computer disappears.
Suggested client timeouts: wait 5 seconds for `CHALLENGE`, at least 35 seconds for `ALLOW`/`DENY` (longer than `approve_timeout`).

### 5. Connection order
Finish the handshake (receive `ALLOW`) and send `RES` (receive `OK`) before opening video, audio, mouse, keyboard and touch, exactly as before.

## On the computer
- Settings has **Connection Security** (on/off) and **Connection PIN** (empty = no PIN); changes apply immediately.
- With security off (`enabled = false`) everything works as before: old apps still connect, but so can anyone on the network.
- Connections from this computer itself (127.0.0.1) need no handshake.
- `trusted_devices` in `config.cfg` is the list of device ids set to "Always allow"; clear it to ask again.
- The Python build uses the same protocol and the same `[security]` section (`python/tools/security.py`). Differences: there is no window, so Allow / Always / Deny is asked on the console (a / l / d); if it is not running in an interactive console and the device is not trusted, it replies `DENY,NO_UI`. The PIN is set in `config.cfg` (`[security] pin`) and needs a restart to change.

## Limits to be aware of
- This protects a local network: the PIN only stops strangers from connecting, **data is not encrypted**, and the IP can be spoofed by someone already on the same network. Use a trusted network.
- A 4-digit PIN can be brute-forced if an attacker captures one handshake; use a longer PIN on an untrusted network.

## Device list (Settings > Devices list)
- `trusted_devices` = devices set to "Always allow"; `rejected_devices` = blocked devices, for which the server replies `DENY,USER` right after a correct PIN without asking; `device_names` = display names (`id=name|id=name`).
- **Remove** in the list makes the device be asked again like a new one. Changes apply on the next connection and do not close open connections.
- The Python build reads and writes the same keys (edit `config.cfg`; there is no UI).
