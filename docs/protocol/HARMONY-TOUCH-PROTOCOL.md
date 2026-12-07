# Harmony Touch USB protocol

This document describes how a desktop computer talks to a Logitech Harmony Touch over USB. The frames, the handshake, reading files and writing the `getprovisioninfo` request were tested on a Touch with firmware 4.15.330. The reverse sync was run on that Touch twice, and what it showed is described below. The rest of the sync flow is read from the scripts of Logitech's Harmony Desktop app.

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
| `0x03` | Write a burst | Handle, then the number of packets in the burst, counted as one plus the data packets that follow, and one more where a done packet ends the burst. |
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

1. Open the file with mode `W` and the size of the data as a four-byte number. The frame declares two parameters, although three follow. Logitech's desktop app writes it this way, and the Touch answered it with a handle. libconcord declares three.
2. Send a write burst with the handle and the packet count. The remote does not answer this frame on its own.
3. Send the data packets. A data packet from the host has the same layout as one from the remote, a sequence number, a length byte and up to 62 bytes, but both header bytes keep the top bit clear. The packets take their sequence numbers from the host's counter, like command frames.
4. Wait for the remote to answer the burst with a `0x03` frame.
5. Close the handle.

The desktop app's scripts write `/sys/hlapi` in one burst and count it in one of two ways.

- A request is counted with a one-byte number, one plus the data packets, and the burst ends with its last data packet.
- An answer the host posts during a sync is counted with a two-byte number, one plus the data packets plus one, and the byte `7E` follows the last data packet as a done packet. The done packet takes no sequence number.

The Touch has taken the first form. These are the frames the host sent for the request `vnd.logitech.setup/vnd.logitech.account?getprovisioninfo`, 56 bytes long, with the handle 1. The data packet shows only its header. The Touch answered the open, the burst and the close.

```text
FF 01 03 02 80 /sys/hlapi 00 80 57 00 04 00 00 00 38
FF 03 04 02 01 01 01 02
05 38
FF 07 06 01 01 01
```

The Touch has taken the second form as well, for the two posted writes of a reverse sync described below: it answered each burst, and the reads that followed returned the answers. The frames of these bursts were not recorded. Which sequence number the answer to a burst carries is not settled, so McHarmony does not check it. Files other than `/sys/hlapi` have not been written to the Touch.

## The hlapi channel

`/sys/hlapi` is not a file but a request channel. Logitech's desktop app uses it for everything the cloud sync needs.

1. Write the request to `/sys/hlapi`, as described above.
2. Close the handle.
3. Read `/sys/hlapi`. The content is the answer.

The remote may work on a request before it answers. The scripts allow between 25 and 120 seconds for one step, and McHarmony waits `HLAPI_TIMEOUT` in `crates/mcharmony-protocol/src/hlapi.rs` for each answer to a command frame of an hlapi exchange.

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

According to its scripts, the desktop app runs a sync in these steps.

1. It checks whether the remote is bound to an account and binds it when it is not.
2. It checks the firmware.
3. It sets the language.
4. It runs a reverse sync.
5. It polls the proxy for requests as the reverse sync below does, and answers each one.

According to the same scripts, a reverse sync runs in these steps.

1. Write `vnd.logitech.setup/vnd.logitech.syncRemoteChanges`. The answer only has to be a valid `Response`.
2. Poll with `vnd.logitech.proxy/vnd.logitech.request?read&sessionId=<guid>`, with a new guid for every poll. The guid has the hex form 8-4-4-4-12.
3. A poll without requests is repeated after three seconds, up to 20 times.
4. A poll with requests is answered in two writes, each counted with a done packet. The first is `Content-Length: <n>`, where `n` is the length of the URL-encoded answers in bytes. The second is `vnd.logitech.proxy/vnd.logitech.response?write&sessionId=<guid>&responses=<answers>` with the guid of the poll.
5. The sync ends after the answers to a poll that held `proxy://Finished` or `proxy://Abort` are written.

In the scripts an hlapi write holds only the values of the request's properties, without their names, so the `Content-Length` announcement is a request of its own.

On the Touch, all five steps were measured, with `proxy://Finished` as the only request. It answered `syncRemoteChanges` with `errorCode` 200 and `result` `null`. A poll answer carries the request list in `result` as a JSON text, not as an object, so the text is parsed a second time. The answer also names the request in `mime`, writes every `/` as `\/`, and the Touch sent `proxy://Finished` with the verb `POST`. This is the poll answer the Touch sent, exactly as it arrived.

```text
Response,{"errorMessage":"OK","mime":"vnd.logitech.proxy\/vnd.logitech.request?read","result":"{\"requests\":[{\"verb\":\"POST\",\"uri\":\"proxy:\\\/\\\/Finished\"}]}","errorCode":"200"}
```

The Touch answered the `Content-Length` announcement and the written answers as follows, exactly as it arrived. The first answer carries `errorCode` as a number, not as a text, and has no `errorMessage` or `mime`, so McHarmony accepts the success code in both forms.

```text
Response,{"result":null,"errorCode":200}
Response,{"errorMessage":"OK","mime":"vnd.logitech.proxy\/vnd.logitech.response?write","result":null,"errorCode":"200"}
```

In the scripts, a request carries `uri`, `verb` and, for a `put`, its resource as URL-encoded JSON with `+` for spaces. A request for a resource has not been seen on the Touch yet.

The answers to one poll are written back together, in the order of the requests, as JSON URL-encoded the way JavaScript's `encodeURIComponent` does it. The scripts build each answer this way. The values below are invented.

```json
{"responses":[{"statusCode":"200","uri":"content://Example/1","body-type":"application/json","etag":"00000000-0000-0000-0000-000000000000","resource":"..."}]}
```

The scripts write no status code other than 200. When a cloud call for `content://` fails, the desktop app still answers with status 200, the URI, the content type and a fresh etag, and leaves the resource out. When a `put` to `harmony://` fails, it stops answering that poll altogether. The answer to `proxy://Finished` and `proxy://Abort` holds only status 200 and the URI.

The scripts let the remote ask for these kinds of URI.

| URI | Content |
|-----|---------|
| `content://...` | Configuration content, read and written. |
| `harmony://...` | Account and remote resources, read and written. |
| `/CommandList` | The compiled configuration, encoded in base64. |
| `/Context` | The remote's context and language. |
| `content-image://...` and image URLs | Icons and pictures. |
| `proxy://Finished` | The sync is complete. |
| `proxy://Abort` | The sync was aborted. |

## Capturing a reverse sync

`mcharmony-capture <file>` runs a reverse sync and stores every hlapi exchange, so that what the remote sends can be studied. It runs the handshake, reads `/sys/sysinfo`, and then the reverse sync above. Every request of the remote is answered as the desktop app answers a request it has nothing for: `proxy://Finished` and `proxy://Abort` with status 200 and the URI, every other request with status 200, the URI, the content type and a fresh etag, and never with a resource. The host hands the remote nothing of its own.

The file gets one JSON line per exchange, with the request the host wrote and the remote's raw answer, written and flushed as soon as the exchange happened. The poll answers hold every request with its resource exactly as the remote sent it. The tool never overwrites a file. Because the file may hold the remote's configuration and account data, it belongs outside the repository. The console shows each request masked, so no id or email address appears there.

The capture stops when the remote sends `proxy://Finished` or `proxy://Abort`, after `MAX_EMPTY_POLLS` polls in a row without requests, after `MAX_ROUNDS` polls with requests, at the first error, or when a poll's `result` has a form other than the JSON text above. The limits are constants in `crates/mcharmony-protocol/src/proxy.rs`. Ctrl-C ends the process at once, and the file then holds every exchange up to that moment.

## Open

The JSON format of the resources behind `content://`, `harmony://`, `/CommandList` and `/Context` is not known yet. They are the configuration itself: devices, activities, commands and button assignments.

The reverse syncs run so far did not reveal them. Two reverse syncs ran on the Touch with firmware 4.15.330 on 2026-12-07. In the first, each of 20 polls held `proxy://Finished` only, and the run wrote no answer back. In the second, the first poll held `proxy://Finished` only, the answer to it was written, and the sync ended after four hlapi exchanges. Neither run brought a request for a resource. After each run the Touch answered the handshake and `/sys/sysinfo` as before, and after the first its owner saw at the device that it shows its activities and works as before. Whether a reverse sync sends resources after changes made on the remote itself was not tried. The next sources for the formats are a full sync of Logitech's desktop app recorded on the USB line, or the configuration files in a backup of the remote.

It is not known how the firmware takes a `get` answered without a resource.

Access on Linux has not been tried. The remote should appear as a hidraw device there, which a normal user can open only when a udev rule allows it.
