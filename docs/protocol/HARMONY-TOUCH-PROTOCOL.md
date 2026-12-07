# Harmony Touch USB protocol

This document describes how a desktop computer talks to a Logitech Harmony Touch over USB. The frames, the handshake, reading files and the `getprovisioninfo` request were tested on a Touch with firmware 4.15.330. The sync flow is read from the scripts of Logitech's Harmony Desktop app and has not been tested yet.

The protocol family is the one the open source project [concordance](https://github.com/jaymzh/concordance) calls "MH". The Touch speaks it with additions that Logitech's own desktop app uses for its cloud sync.

## The device

The Touch shows up as a USB HID device with vendor id `0x046D` and product id `0xC12B`. Its only interface sits on the vendor usage page `0xFF00`. Input and output reports are 64 bytes long and carry no report id. On macOS an app opens the device without a driver and without administrator rights.

Inside, the remote runs an ARM Linux with a Lua user interface. Its configuration lives in JSON files, but those files cannot be read over USB directly. The remote identifies itself as skin 99 and architecture 17 in its system info.

## Frames

A command frame starts with the service byte `0xFF`, then the command byte, then a sequence number, then the number of parameters, then the parameters themselves.

```text
FF <command> <sequence> <parameter count> <parameters...>
```

Each parameter is encoded in one of two ways. A number is a length byte followed by the value in big-endian order, so the handle 5 is `01 05` and a size of 300 is `04 00 00 01 2C`. A string is the byte `0x80` followed by the text and a terminating NUL.

The remote answers a command with a frame that repeats the service and command bytes and sets the top bit of the sequence number. A refused command comes back as `FF <command> FF 01 01 <code>`.

| Code | Meaning |
|------|---------|
| `0x04` | The file handle is not valid. |
| `0x0B` | The path is not offered over USB. |
| `0x0C` | The command was not understood. |
| `0x0D` | Too many files are open. |

File contents travel in data packets. A data packet starts with a sequence number and a length byte, followed by up to 62 bytes of data. The remote sets the top bit of both header bytes, so a full packet it sends starts with a byte like `85` and the length byte `BE`. Only the low six bits of either byte count.

Sequence numbers run from 0 to 63 and then wrap. The host keeps one counter, and every command frame it sends takes the next number from it. The data packets the remote sends do not take numbers from the host's counter. They count on from the sequence number of the read burst they answer, as the next section shows.

## Commands

| Byte | Command | Parameters |
|------|---------|------------|
| `0x00` | Handshake | Sent only during the handshake. |
| `0x01` | Open a file | Path string, mode string `R` or `W`, and for `W` the size as a four-byte number. |
| `0x03` | Write a burst | Handle, then the number of packets in the burst, counted as one plus the data packets that follow. |
| `0x04` | Read a burst | Handle, then the number of packets the remote may send. |
| `0x07` | Close a file | Handle. |
| `0xFF` | Control | `0x66` resets the file system state. `0x00` reboots the remote. |

The answer to an open carries the handle at byte 5 and the file size as a four-byte big-endian number at bytes 7 to 10.

McHarmony never sends a reboot, a factory reset or a firmware update unless the person using it asked for exactly that.

## Handshake

Before any file access, the host sends the same handshake as libconcord's `GetIdentity`.

1. `FF 00 00 01 01` five times, without reading an answer. The Touch answers none of them.
2. `FF FF 01 01 01 66`, then read one answer. The Touch answers `FF FF 81 00`.
3. `FF 00 02`, then read one answer. The Touch answers `FF 00 82 00`.

The five wake frames share the sequence number 0, so the host's counter continues at 3 after the handshake.

## Reading a file

1. Open the file with mode `R`. The answer carries the handle and the size.
2. Send a read burst with the handle and a packet count. The remote answers with the handle and the number of packets it sends, counted as one plus the data packets. Then the data packets follow.
3. Repeat the read burst until all bytes have arrived.
4. Close the handle. The remote answers with the handle.

The host announces the data packets it still needs plus one, at most 50 data packets per burst, as libconcord does. The Touch does not follow the announcement. The count in its answer decides how many data packets come, and the host reads exactly that many. For `/sys/sysinfo` the Touch sent all four data packets whether the host announced five, four or two.

The data packets of a burst carry the sequence numbers that follow the burst's own number. A packet with another number means one got lost. Because the host's counter does not move while the packets arrive, the close takes the number right after the burst's.

This is how the Touch read `/sys/sysinfo`, a file of 234 bytes, with the handle 1. The arrows show the direction, `>` from the host and `<` from the remote, and the data packets show only their header.

```text
> FF 01 03 02 80 /sys/sysinfo 00 80 52 00
< FF 01 83 02 01 01 04 00 00 00 EA
> FF 04 04 02 01 01 01 05
< FF 04 84 02 01 01 01 05
< 85 BE
< 86 BE
< 87 BE
< 88 B0
> FF 07 05 01 01 01
< FF 07 85 01 01 01
```

The Touch counts its handles up with every open, so the next open in the same connection gets the handle 2. A burst for a file longer than 50 data packets has not been tried on the Touch. McHarmony handles it as libconcord does.

`/sys/sysinfo` holds the model, the skin and the firmware version.

## Writing a file

1. Open the file with mode `W` and the size of the data.
2. Send a write burst command, then the data packets of that burst, and wait for the remote to acknowledge the burst.
3. Repeat for each burst of up to 50 packets.
4. Close the handle.

In libconcord the data packets the host writes take their numbers from the host's counter, like its command frames. Writing has not been tried on the Touch.

## The hlapi channel

`/sys/hlapi` is not a file but a request channel. Logitech's desktop app uses it for everything the cloud sync needs.

1. Write the request to `/sys/hlapi`, as described above.
2. Close the handle.
3. Read `/sys/hlapi`. The content is the answer.

The request is a query string with a service, a resource and arguments. The answer is the word `Response`, a comma, and a JSON object.

```text
vnd.logitech.setup/vnd.logitech.account?getprovisioninfo
```

```json
{"errorCode":"200","errorMessage":"OK","result":{"activeRemoteId":0,"accountId":"0","discoveryServer":"https://svcs.myharmony.com/Discovery/Discovery.svc","language":"en-US","mode":0}}
```

The real answer also carries the account's email address and user name. The values above are placeholders.

These requests are known from the desktop app.

| Request | Purpose |
|---------|---------|
| `vnd.logitech.setup/vnd.logitech.account?getprovisioninfo` | Reads the account the remote is bound to. |
| `vnd.logitech.setup/vnd.logitech.account?provision&provisionInfo=<json>` | Binds the remote to an account. |
| `vnd.logitech.setup/vnd.logitech.sync` | Starts a sync. The desktop app first writes `systime,true` to `/sys/time`. |
| `vnd.logitech.setup/vnd.logitech.setlanguage?language=<code>` | Sets the remote's language. |
| `vnd.logitech.setup/vnd.logitech.syncRemoteChanges` | Starts a reverse sync, which sends changes made on the remote to the cloud. |
| `vnd.logitech.setup/vnd.logitech.configChanged` | Tells the remote its configuration changed. |
| `vnd.logitech.proxy/vnd.logitech.request?read&sessionId=<guid>` | Fetches the next requests the remote wants answered. |
| `vnd.logitech.proxy/vnd.logitech.response?write&sessionId=<guid>&responses=<json>` | Hands the answers to those requests back to the remote. |

## The sync is a proxy

During a sync the remote does not reach the internet itself. It asks the host for resources through the proxy requests, and the desktop app fetches them from Logitech and hands them back. This is what lets McHarmony program the remote without an account: McHarmony answers the proxy requests itself.

The desktop app runs a sync in these steps.

1. It checks whether the remote is bound to an account and binds it when it is not.
2. It checks the firmware.
3. It sets the language.
4. It runs a reverse sync.
5. It polls the proxy for requests, up to 20 times, three seconds apart, and answers each one.

A proxy read answers with a list of requests.

```json
{"errorCode":"200","result":{"requests":[{"uri":"...","verb":"get","resource":"..."}]}}
```

Each answer written back has this shape, URL-encoded into the `responses` argument.

```json
{"responses":[{"statusCode":"200","uri":"...","body-type":"application/json","etag":"...","resource":"..."}]}
```

The remote asks for these kinds of URI.

| URI | Content |
|-----|---------|
| `content://...` | Configuration content, read and written. |
| `harmony://...` | Account and remote resources, read and written. |
| `/CommandList` | The compiled configuration, encoded in base64. |
| `/Context` | The remote's context and language. |
| `content-image://...` and image URLs | Icons and pictures. |
| `proxy://Finished` | The sync is complete. |
| `proxy://Abort` | The sync was aborted. |

## Open

The JSON format of the resources behind `content://`, `harmony://`, `/CommandList` and `/Context` is not known yet. They are the configuration itself: devices, activities, commands and button assignments. Capturing them is the first step of McHarmony's work.

Access on Linux has not been tried. The remote should appear as a hidraw device there, which a normal user can open only when a udev rule allows it.
