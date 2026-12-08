# Harmony Touch USB protocol

This document describes how a desktop computer talks to a Logitech Harmony Touch over USB. The frames, the handshake, reading files and writing the `getprovisioninfo` request were tested on a Touch with firmware 4.15.330. The reverse sync was run on that Touch twice, and what it showed is described below. The rest of the sync flow is read from the scripts of Logitech's Harmony Desktop app. How the configuration is read from the remote, and the format of its files, come from the log and the backup of Freebeam, another app that read the same Touch, and from McHarmony's own reads of that Touch, which "How McHarmony reads the configuration" describes.

The protocol family is the one the open source project [concordance](https://github.com/jaymzh/concordance) calls "MH". The Touch speaks it with additions that Logitech's own desktop app uses for its cloud sync.

## The device

The Touch shows up as a USB HID device with vendor id `0x046D` and product id `0xC12B`. Its only interface sits on the vendor usage page `0xFF00`. Input and output reports are 64 bytes long and carry no report id. On macOS an app opens the device without a driver and without administrator rights. On Linux the kernel binds no HID driver to Logitech's Harmony product ids `0xC110` to `0xC14F`, so the Touch gets no hidraw node. An app reaches it through libusb on its USB device node instead, which a normal user may open only when a udev rule allows it. The README holds that rule.

Inside, the remote runs an ARM Linux with a Lua user interface. Its configuration lives in JSON files. A file read over USB does not reach them, but a request on the hlapi channel does, as "Reading the configuration" below describes. The remote identifies itself as skin 99 and architecture 17 in its system info.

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

The Touch counts the data packets of a burst with seven bits, from 0 to 127. Only the low six bits are compared, so this shows only in a burst of more than 64 packets. There the packet numbered 127 starts with `FF`, the byte that also starts every command frame. In McHarmony's first read of a long file on 2026-12-07, the Touch sent the packets `FF BE`, `80 BE` and `81 BE` in a row. A report that starts with `FF` is a command frame only when its second byte lacks the top bit, because the length byte of every data packet from the remote has it set. Of the commands, only the control command `0xFF` has it, and that command is sent only during the handshake, never during a read.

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

The Touch counts its handles up with every open, so the next open in the same connection gets the handle 2.

A file longer than 50 data packets also comes in one burst. In Freebeam's log, described under "Reading the configuration", the host announced 51 packets, and the Touch answered with the count of the whole file: `01 81` for 7913 bytes, one plus 128 data packets, and `02 06 52` for 100249 bytes, one plus 1617 data packets. A count above 255 is a two-byte number. McHarmony announces its bursts as libconcord does. Its first read of such a file, the answer to the request for `index.json`, came in one burst and ran past the packet numbered 127, as "Frames" describes.

`/sys/sysinfo` holds the model, the skin and the firmware version.

## Writing a file

1. Open the file with mode `W` and the size of the data as a four-byte number. The frame declares two parameters, although three follow. Logitech's desktop app writes it this way, and the Touch answered it with a handle. libconcord declares three.
2. Send a write burst with the handle and the packet count. The remote does not answer this frame on its own.
3. Send the data packets. A data packet from the host has the same layout as one from the remote, a sequence number, a length byte and up to 62 bytes, but both header bytes keep the top bit clear. The packets take their sequence numbers from the host's counter, like command frames.
4. Wait for the remote to answer the burst with a `0x03` frame.
5. Close the handle.

The desktop app's scripts write `/sys/hlapi` in bursts counted in one of two ways.

- A request is one burst counted with a one-byte number, one plus the data packets, and the burst ends with its last data packet.
- An answer the host posts during a sync is counted with a two-byte number, one plus the data packets plus one, and the byte `7E` follows the last data packet as a done packet. The done packet takes no sequence number. The `postresponse` template splits a posted write into bursts of at most 500 data packets within one open. Each burst has its own announcement with its own count and its own done packet, and the template reads one answer after the last burst.

The Touch has taken the first form. These are the frames the host sent for the request `vnd.logitech.setup/vnd.logitech.account?getprovisioninfo`, 56 bytes long, with the handle 1. The data packet shows only its header. The Touch answered the open, the burst and the close.

```text
FF 01 03 02 80 /sys/hlapi 00 80 57 00 04 00 00 00 38
FF 03 04 02 01 01 01 02
05 38
FF 07 06 01 01 01
```

The Touch has taken the second form as well, for the two posted writes of a reverse sync described below: it answered each burst, and the reads that followed returned the answers. Both writes fit into one burst. The frames of these bursts were not recorded. The answer to a posted burst carries `FE` in place of a sequence number, as the write below shows, and the answer to a plain burst was not recorded, so McHarmony does not check the sequence number of either. Files other than `/sys/hlapi` have not been written to the Touch.

On 2026-12-08 the Touch took a posted write of 510 data packets in two bursts within one open, 500 and 10 data packets, each with its own two-byte count and done packet. The write was the read-only request `getprovisioninfo` with an added argument `&padding=` that filled it. The Touch answered each burst right after its done packet, so McHarmony waits for the answer to every burst before it sends the next. These are the frames of that write with the handle `0x65`. The data packets are left out.

```text
FF 01 03 02 80 /sys/hlapi 00 80 57 00 04 00 00 7B 84
FF 01 83 02 01 65 04 00 00 00 74 ...
FF 03 04 02 01 65 02 01 F6
7E
FF 03 FE 01 01 65
FF 03 39 02 01 65 02 00 0C
7E
FF 03 FE 01 01 65
FF 07 04 01 01 65
FF 07 84 01 01 65
```

The trace kept the first 12 bytes of each answer, so the open answer is cut off. It declared two parameters, the handle and a four-byte number. The answer to each burst carries `FE` in place of a sequence number and repeats the handle. The second announcement takes the host sequence number after the 500 data packets of the first burst, and the close the one after the second burst's data packets. The Touch then offered an answer of 23 bytes in `/sys/hlapi`, which held no `errorCode` and no `result`. That answer was not stored, so it is not known whether the firmware refused the padded request.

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

After each of the two reverse syncs run on 2026-12-07, the Touch answered the handshake and `/sys/sysinfo` as before.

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

`mcharmony-capture <file>` runs a reverse sync and stores every hlapi exchange, so that what the remote sends can be studied. It is built only with the feature `capture-tool` of the protocol crate. It runs the handshake, reads `/sys/sysinfo`, and then the reverse sync above. Every request of the remote is answered as the desktop app answers a request it has nothing for: `proxy://Finished` and `proxy://Abort` with status 200 and the URI, every other request with status 200, the URI, the content type and a fresh etag, and never with a resource. The host hands the remote nothing of its own.

The file gets one JSON line per exchange, with the request the host wrote and the remote's raw answer, written and flushed as soon as the exchange happened. The poll answers hold every request with its resource exactly as the remote sent it. The tool never overwrites a file. Because the file may hold the remote's configuration and account data, it belongs outside the repository. The console shows each request masked, so no id or email address appears there.

The capture stops when the remote sends `proxy://Finished` or `proxy://Abort`, after `MAX_EMPTY_POLLS` polls in a row without requests, after `MAX_ROUNDS` polls with requests, at the first error, or when a poll's `result` has a form other than the JSON text above. The limits are constants in `crates/mcharmony-protocol/src/proxy.rs`. Ctrl-C ends the process at once, and the file then holds every exchange up to that moment.

## Reading the configuration

[Freebeam](https://github.com/freebeamremote/freebeam), a closed source desktop app for Harmony remotes, reads the whole configuration from the Touch over USB. It logs every frame it sends, and it keeps what it read as a backup ZIP file. This section describes what its log and its backup show for two reads of a Touch with firmware 4.15.330 on 2026-12-06, and what the firmware image 4.15.330 for the Touch adds to it. Freebeam's program itself was not examined. McHarmony's own reads of the Touch are described in "`/tde/enable`" and "How McHarmony reads the configuration".

The log has two limits. It shows at most 46 bytes of a data packet's payload, so longer requests are cut off. It names the size of each answer, but not its content.

### What Freebeam sends

Each read runs these steps.

1. The handshake, a read of `/sys/sysinfo` and the `getprovisioninfo` request.
2. A write of `1` to `/tde/enable`.
3. A file request for `index.json`, then one for every JSON resource that `index.json` lists, in the order it lists them.
4. A file request for `preferences`.
5. A write of `0` to `/tde/enable`. The log then says "developer file API disabled".

The write to `/tde/enable` uses the frames below, with the handle the Touch gave. The data byte is `31`, the text `1`. The write that ends the read is the same with `30`, the text `0`.

```text
> FF 01 00 03 80 /tde/enable 00 80 W 00 04 00 00 00 01
< FF 01 80 02 01 <handle> 04 00 00 00 01
> FF 03 01 02 01 <handle> 02 00 02
> 02 01 31
< FF 03 82 01 01 <handle>
> FF 07 03 01 01 <handle>
< FF 07 83 01 01 <handle>
```

Freebeam starts the sequence numbers at 0 for every open of `/tde/enable` and `/sys/hlapi`, and the Touch accepts that. Its open declares three parameters, and its write burst counts with a two-byte number. The `getprovisioninfo` write shown under "Writing a file" declares two parameters and counts with one byte.

### The file request

A file request is an hlapi request. For a resource, its text is this, with the file name at the end.

```text
vnd.logitech.connect/vnd.logitech.jsonfiletransfer?get&path=resources&file=index.json
```

For `preferences`, the path is `luaworks/provision`. In every request, Freebeam's log shows 46 of the first packet's 62 bytes and the whole second packet, such as `sources&file=index.json`. The missing 16 bytes come from the firmware image 4.15.330 that Logitech's update service offers for the Touch. Its Lua runtime registers a handler for `connect.jsonfiletransfer` with the methods `get` and `put`, and the handler reads the parameters `path` and `file`. `get` reads the file, and only `put` writes, with a further parameter `content`. This fills the gap with `sfer?get&path=re`, and the result has every length the log shows.

The handler answers with these status codes besides success.

| Code | Meaning, as the handler's message or check says |
|------|--------------------------------------------------|
| `594` | "Cannot access this API in production mode." The handler checks the developer flag first. |
| `595` | The parameter `file` is missing. |
| `596` | The parameter `path` is missing. |
| `597` | The parameter `content` of `put` is missing. |
| `598` | Reading or writing the file failed. |
| `599` | The request has no parameters. |

On 2026-12-07, the Touch answered McHarmony's request for `index.json`, sent while the flag was not set, with this answer of 167 bytes.

```text
Response,{"errorMessage":"Cannot access this API in production mode.","mime":"vnd.logitech.connect\/vnd.logitech.jsonfiletransfer?get","result":null,"errorCode":"594"}
```

Freebeam writes the request as a burst counted with a two-byte number, one plus the data packets plus one. A data packet with the length 0 ends the burst and takes the next sequence number, such as `04 00`. The desktop app ends such a burst with `7E` instead. This is the write of the request for `index.json`, 85 bytes long, with the data packets cut as in the log.

```text
> FF 01 00 03 80 /sys/hlapi 00 80 W 00 04 00 00 00 55
< FF 01 80 02 01 <handle> 04 <size of the previous answer>
> FF 03 01 02 01 <handle> 02 00 04
> 02 3E vnd.logitech.connect/vnd.logitech.jsonfiletran...
> 03 17 sources&file=index.json
> 04 00
< FF 03 84 01 01 <handle>
> FF 07 05 01 01 <handle>
< FF 07 85 01 01 <handle>
```

The answer to an open of `/sys/hlapi` for writing names the size of the answer that was read last. The answer is then read from `/sys/hlapi` in one burst, as "Reading a file" describes.

These are the requests of one read and the sizes of their answers, in the order Freebeam sent them. Both reads brought the same sizes.

| File | Answer in bytes |
|------|-----------------|
| `index.json` | 7913 |
| `MapList.json` | 100249 |
| `Context.json` | 1103 |
| `ProtocolList.json` | 7148 |
| `CD_<ContentProfileKey>.json` | 3807 |
| `DeviceList.json` | 63395 |
| `Settings.json` | 1765 |
| `ContentUser.json` | 2179 |
| `ActivityList.json` | 3388 |
| `CS_<lineup id>.json` | 140381 |
| `preferences` | 451 |

The backup holds each file as its own ZIP member, and every answer is longer than its file. Escaping every quote and backslash of the file as in a JSON string, with every other character kept as UTF-8, leaves each answer between 125 and 184 bytes longer than the result. That fits an answer of the form `Response,{...}` that carries the file as a JSON text in `result`, as a poll answer does. McHarmony's read confirmed that the file comes as text in `result`, as "How McHarmony reads the configuration" describes.

### `/tde/enable`

What is measured, from Freebeam's log: the Touch takes `1` and `0` with the frames above and answers every one of them. While the value is `1`, the file requests are answered. After both reads, the Touch answered the handshake, `/sys/sysinfo`, `getprovisioninfo` and a reverse sync on the next connection, and on 2026-12-07 McHarmony read it as before.

What McHarmony measured on 2026-12-07, with its own frames: `/tde/enable` can be read, and it held `0`. The Touch took the write of `1`, and the request for `index.json` was then answered with data. The read failed in the middle of that answer, as "Frames" describes, so the write of `0` was not sent. The Touch then left the USB bus. On the next connection `/tde/enable` still held `1`, so the flag outlasted that. The Touch took the write of `0`, and the read after it gave `0`.

What the sources say:

- In the firmware image 4.15.330 for the Touch, the check for production mode asks whether the file `/etc/tdeenable` exists, through the attributes of the path rather than its content. The boot script starts an SSH server only if `/etc/tdeenable` can be read and `/usr/sbin/dropbear` exists. The stock image has no `/usr/sbin/dropbear`, so on a stock Touch the flag starts nothing at boot. The hardware layer's program names both `/tde/enable` and `/etc/tdeenable`.
- Logitech's desktop app lists a template named `toggledebugmode` for skin 99, the Touch. The template calls the path `/tde/enable` the file that enables debug mode. It opens the path for reading and reads its value, and then opens it for writing and writes one byte, `toggle.value`. The template passes the packets it read to a class named `ToggleDebugAction` and never sets `toggle.value` itself. That this class works out the byte from the value it read is an inference. The excerpts of the app's script never name the template, so nothing shows the app using it during a sync.
- HarmonyNG, replacement firmware for Harmony remotes, writes `1` or `0` to `/tde/enable` in a function whose description says it sets the file `/etc/tdeenable` on the device. Its rooting guide puts a payload on the remote, "arms" `/tde/enable` and reboots. Its software revert, which removes HarmonyNG and puts back the stock boot script, also removes "the boot trigger `/etc/tdeenable`" together with the SSH files. For a Harmony Ultimate with firmware 4.15.330, it says that `/etc` lies on a writable flash layer, that the hardware factory reset (Menu and Off held for about 20 seconds) wipes that layer, and that `/etc/tdeenable` is gone afterwards.
- Freebeam calls the switch the "developer file API". Its backup records that the switch was turned off at the end. Its website does not mention the switch.

What follows from that, without being measured on a Touch:

- `1` sets a flag that the firmware keeps as `/etc/tdeenable` on flash. A `1` that is not taken back would therefore survive a reboot.
- At boot, the flag starts whatever HarmonyNG's rooting staged before. What the firmware does at boot with the flag set and nothing staged is not known.
- Writing `0` takes the flag back, as Freebeam does after every read and as HarmonyNG's function offers. The hardware factory reset also removes it.

On 2026-12-07, after Freebeam's last `0`, the Touch refused McHarmony's file requests with `594`. So after a `0`, the check for production mode no longer sees the flag.

What is not known: whether `0` deletes `/etc/tdeenable` or keeps it with another value that the check treats as no flag, what else the flag changes on the remote, and what the firmware does when a host fails between the two writes, apart from the flag staying set.

### How McHarmony reads the configuration

`read_configuration` in `crates/mcharmony-protocol/src/configuration.rs` and the tool `mcharmony-read-config <directory>` read the configuration in these steps.

1. The handshake and a read of `/sys/sysinfo`.
2. A read of `/tde/enable`. When it fails, or the read was canceled already, nothing is written.
3. A write of `1` to `/tde/enable`.
4. The file request for `index.json`, then one for every resource of type `application/json` it lists, in the order of their names. Images are not read, because this request cannot bring them, as "Images through the file request" shows. Neither is `preferences`, which `index.json` does not list.
5. A new session: every report still waiting is dropped until none arrives for 500 ms, then the handshake, a read of `/tde/enable`, a write of `0`, and a read of `/tde/enable` that must give `0`.

Once step 3 has been sent, step 5 runs on every path: after a refused file request, after an answer whose `result` is not text, after a burst that brings more packets than it counted, after a failed write of `1`, after a cancel, and after a panic, which continues once the flag is cleared. It runs in a new session because a read that fails in the middle of a burst leaves data packets behind, which would otherwise be taken for the answers to the clear. `mcharmony-read-config --clear-flag` runs step 5 on its own and prints the value of `/tde/enable` before and after. Ctrl-C, SIGTERM and SIGHUP set the tool's cancel, which takes effect before the next file request. When the write of `0` or the read after it fails, or the read gives another value, the read reports that the flag may still be set, and that report takes precedence over any earlier error.

The writes to `/tde/enable` use the frames that the hlapi requests use, as "Writing a file" shows them: an open that declares two parameters, and a burst counted with one byte that ends with its data packet. Freebeam's open declares three, and its burst counts with two bytes. The Touch has taken McHarmony's form for `/sys/hlapi` and for both values of `/tde/enable`.

The tool stores each file under the name it was requested with, and only after the flag has been cleared and confirmed. Its console shows every name that holds an id masked.

On 2026-12-07 the tool read the configuration of the Touch with firmware 4.15.330 in one run. `/tde/enable` held `0` before, `1` before the clear and `0` after it, and the new session for the clear found no report waiting. Every answer carried `200` as its status code and the file as text in `result`. `index.json`, 6372 bytes, listed 9 JSON resources and 50 images. The JSON resources were `ActivityList.json` (2913 bytes), one `CD_` file (3210 bytes), one `CS_` file (120264 bytes), `ContentUser.json` (1828 bytes), `Context.json` (870 bytes), `DeviceList.json` (56558 bytes), `MapList.json` (89208 bytes), `ProtocolList.json` (6191 bytes) and `Settings.json` (1420 bytes). The tests read the measured `index.json` with every id and etag replaced, from `crates/mcharmony-protocol/src/fixtures/touch-index.json`.

A backup holds `index.json` unchanged, so it records every image the remote lists with its name, its type and its etag, but not the image itself.

### Images through the file request

The file request cannot bring an image, because the Touch cuts its answer off at the first NUL byte of the file. Every PNG file has one at byte 8, where the length of its first chunk begins. The images therefore need another path, which issue #24 follows.

An image would be requested under its name in `index.json` with `.png` added, such as `file=0123456789abcdef01234567.png`. The firmware image 4.15.330 shows why. Its resource manager stores a resource of type `image/png` under its name with `.png`, as it stores a JSON resource with `.json`. The handler of `get` reads the file through `system.loadDataFile`, which opens it in mode `r` and reads it with `read("*a")`, and hands it on as the answer's `result` without base64.

On 2026-12-08, McHarmony set the flag on the Touch with firmware 4.15.330, read `index.json`, and requested the first image it listed, a station logo, under its name with `.png`. `/tde/enable` held `0` before, `1` before the clear and `0` after it. The answer arrived without a transport error and was 116 bytes long. It holds no id. Here it is in full, with each byte that is not printable written as its hexadecimal value in angle brackets:

```text
Response,{"errorMessage":"OK","mime":"vnd.logitech.connect\/vnd.logitech.jsonfiletransfer?get","result":"<89>PNG\r\n<1A>\n
```

The answer ends after the eight bytes of the PNG signature `89 50 4E 47 0D 0A 1A 0A`. It has no closing quote, no `errorCode` and no closing brace, so it is not a JSON object. The encoder wrote `0D` and `0A` as the escapes `\r` and `\n`, but `1A` as the raw byte, which JSON does not allow in a string, and `89` as the raw byte, which is not UTF-8. The next byte of the file, the first of the length `00 00 00 0D`, is NUL, and there the answer stops. Earlier that day, a read of the whole configuration stopped at its first image request, because that answer was not `Response,` and a JSON object either. Its bytes were not kept.

### The configuration files

The formats below come from the members of Freebeam's backup, which hold the files as the Touch sent them. Freebeam's own JSON copies of the same files differ in formatting and are not used here. The names are checked against the desktop app's script where it uses them: `ActivityList`, `DeviceList` and `MapList` are its "hub resource names", and it reads `DevicesWithFeatures`, `ButtonMapSurfaceId`, `HardRemoteButton` and `dialPositions` under the same names. All example values below are invented.

These rules hold in every file.

- A file is one line of JSON. Every `/` in every file is written as `\/`, as the Touch does in its hlapi answers. `MapList.json` and `ProtocolList.json` hold no `/` at all. Some station names hold characters beyond ASCII, written as UTF-8.
- The order of keys is not fixed. The entries of `index.json` hold the same two keys in either order.
- An id is a number under a key that ends in `-`, such as `Id-` or `DeviceId-`. Where an object has no such id, the key appears without the `-` and holds `null`, as with `FunctionId` and `ButtonMapId`.
- A date has the form `/Date(<milliseconds since 1970>+0000)/`.
- `__type` names the kind of an object in a list that mixes kinds. The desktop app's script writes the same names with a suffix such as `:#Logitech.Harmony.Services.DataContract.UserButtonMapping`, and the files on the remote carry the short form.
- The ids of channel lineups and stations are 24 hexadecimal digits.

#### `index.json`

`index.json` lists the resources of the configuration. Each key is a resource name, and each value is a JSON text that has to be parsed a second time. It holds the resource's `etag` and its `type`, either `application/json` or `image/png`. Its JSON resources are the other files of this section except `preferences`, each with `.json` added to the name. The images are station logos, named by the station id, and pictures named by the account id and a guid, such as the pictures of the activities. Those pictures also appear with the suffix `_small`. The `index.json` McHarmony read on 2026-12-07 listed 50 images, all of type `image/png`: 44 station logos and 3 pictures, each picture also with `_small`. Neither Freebeam nor McHarmony reads the images. The groups of an etag are not always of full length.

```json
{"ActivityList":"{\"etag\":\"1a2b3c4d-0000-1111-2222-333344445555\",\"type\":\"application\\\/json\"}","0123456789abcdef01234567":"{\"type\":\"image\\\/png\",\"etag\":\"5e6f7a8-1b2c-3d4e-5f6-7a8b9c0d1e2f\"}"}
```

#### `ActivityList.json`

The activities. `Roles` names the device behind each part of an activity: `DisplayActivityRole`, `VolumeActivityRole`, `ChannelChangingActivityRole`, `PassThroughActivityRole` and `ControlsAppleTVActivityRole` were seen. `PowerOnOrder` and `PowerOffOrder` give the order in which the devices are switched. `SelectedInput` is the input the device is set to, or `null`. The meaning of `Type`, `ActivityGroup` and `State` is not known. `StartScreen` held `Favorites` and `Commands`.

```json
{
  "Activities": [
    {
      "Id-": 1000001,
      "AccountId-": 1234567,
      "Name": "Watch TV",
      "ActivityDisplayName": null,
      "Type": 1,
      "ActivityGroup": 1,
      "ActivityOrder": 0,
      "IsDefault": false,
      "IsMultiZone": false,
      "IsTuningDefault": true,
      "State": 0,
      "StartScreen": "Favorites",
      "SuggestedDisplay": "WatchTV",
      "BaseImageUri": "https://images.example.com/",
      "ImageKey": "Activity/1234567_00000000-0000-0000-0000-000000000001.png",
      "Icon": null,
      "DateCreated": "/Date(1400000000000+0000)/",
      "DateModified": "/Date(1700000000000+0000)/",
      "DefaultChannel": null,
      "DefaultStation": null,
      "DefaultStationName": null,
      "Alternatives": null,
      "Zones": null,
      "EnterActions": [],
      "LeaveActions": [],
      "Roles": [
        {
          "__type": "DisplayActivityRole",
          "Id-": 2000001,
          "DeviceId-": 3000001,
          "SelectedInput": {"Id-": 4000001, "Name": "HDMI 1", "ChannelNumber": null},
          "PowerOnOrder": 1,
          "PowerOffOrder": 1,
          "NextDevicePowerOnDelay": null
        }
      ]
    }
  ]
}
```

#### `DeviceList.json`

The devices, each with its settings, its features and its commands.

- `Device` holds the name, manufacturer, model, type, the delays between keys and between devices in milliseconds, the repeat counts, and `DeviceCapabilitiesWithPriority`.
- `DeviceFeatures` holds one object per feature. `InputFeature` lists the inputs and the IR commands that select each one. `PowerFeature` lists the IR commands for power on, power off and power toggle, with `IRPressAction` for a key press and `IRDelayAction` for a pause. `ChannelTuningFeature` holds how channel numbers are entered.
- `Commands` lists every command of the device. `Name` is what the remote shows, `ProtocolId` points into `ProtocolList.json`, and `KeyCode` holds the IR code.

`KeyCode` has the form `G:<protocol name>:(<start>)(<repeat>)(<finish>):<number>`. Each group in brackets holds hexadecimal codes or the word `Repeat`, joined by `_`, or nothing. The groups appear to match the `Start`, `Repeat` and `Finish` parts of the protocol's `KeyCode` in `ProtocolList.json`. The meaning of the last number is not known. Every command seen had `TransportType` 1, and every device `Transport` 1.

```json
{
  "DevicesWithFeatures": [
    {
      "Device": {
        "Id-": 3000001,
        "Name": "Example TV",
        "FriendlyName": null,
        "Manufacturer": "Example",
        "Model": "TV-100",
        "ParentDevice-": 500001,
        "ParentDeviceId": null,
        "ParentDeviceManufacturer": "Example",
        "ParentDeviceModel": "TV-100",
        "DeviceType": 1,
        "DeviceTypeDisplayName": "Television",
        "DeviceOrder": 0,
        "DeviceClassification": 0,
        "DeviceSearchType": 1,
        "DeviceAddedDate": "/Date(1400000000000+0000)/",
        "DeviceProfileUri": "svcs.example.com/res/device/3000001-example",
        "ContentProfileKey": 3000001,
        "GlobalDeviceVersionId-": 600001,
        "GlobalLanguageVersionId-": 700001,
        "Icon": 1,
        "SuggestedDisplay": "DEFAULT",
        "State": 1,
        "SetupState": 1,
        "Transport": 1,
        "ControlPort": 0,
        "DongleIndex": 0,
        "DongleRFID": 0,
        "Characterization": -1,
        "CopiedDeviceSource": -1,
        "PrivateAddType": 0,
        "InterKeyDelay": 500,
        "DefaultInterKeyDelay": 500,
        "HoldInterKeyDelay": 100,
        "InterDeviceDelay": 1000,
        "DefaultInterDeviceDelay": 1000,
        "HoldInterDeviceDelay": 0,
        "PressMinRepeats": 3,
        "DefaultPressMinRepeats": 3,
        "HoldMinRepeats": 0,
        "IsMultiCode": false,
        "IsInterKeyDelayOptimized": false,
        "IsKeyboardAssociated": false,
        "IsScartCableSupported": false,
        "DeviceCapabilitiesWithPriority": [
          {"DeviceCapability": 1, "Priority": 100, "HasCapability": false, "Capability": null}
        ],
        "ActivityIds": null,
        "AppLaunchConfigs": [],
        "AutoDetectedDevice": null,
        "BTAddress": null,
        "DecodedEdid": null,
        "EncodedEdid": null,
        "GroupName": null,
        "PictureId": null,
        "RegionalCharset": null,
        "RegisterSection": null,
        "RenewSection": null,
        "Tokens": null
      },
      "DeviceFeatures": [
        {
          "__type": "InputFeature",
          "Id": 0,
          "DeviceId-": 3000001,
          "GlobalDeviceVersionId-": 600001,
          "State": 1,
          "InputType": 1,
          "InputDelay": 1000,
          "DefaultInputDelay": 1000,
          "CanSkipInputs": 0,
          "HasAdditionalActions": false,
          "IsActiveInput": null,
          "DateModified": null,
          "StartActions": [],
          "NextActions": [],
          "PreviousActions": [],
          "FinishActions": [],
          "Inputs": [
            {
              "Id": 0,
              "InputName": "HDMI 1",
              "InputOrder": 1,
              "IsActiveInput": true,
              "IsOnline": false,
              "IsAutoSwitch": null,
              "HasAdditionalActions": false,
              "ActionId": 0,
              "ActionName": null,
              "ActionSetTypeId": 1,
              "DevActionType": 0,
              "PressDuration": 0,
              "Attributes": null,
              "PortTypes": [],
              "StateName": null,
              "StateValue": null,
              "Actions": [
                {"__type": "IRPressAction", "ActionId": 0, "Order": 1, "IRCommandName": "InputHdmi1", "Duration": null}
              ]
            }
          ]
        },
        {
          "__type": "PowerFeature",
          "Id": 1,
          "DeviceId-": 3000001,
          "GlobalDeviceVersionId-": 600001,
          "State": 1,
          "PowerTypeId": 1,
          "PowerOnDelay": 5000,
          "DefaultPowerOnDelay": 5000,
          "ConnectedAppPowerOnDelay": 0,
          "IsPowerAlwaysOn": false,
          "IsPoweredOnBetweenActivities": false,
          "HasAdditionalActions": false,
          "DateModified": null,
          "PowerOnSetType": 0,
          "PowerOnActionId": 0,
          "PowerOnActions": [
            {"__type": "IRPressAction", "ActionId": 0, "Order": 1, "IRCommandName": "PowerOn", "Duration": null}
          ],
          "PowerOffSetType": 0,
          "PowerOffActionId": 0,
          "PowerOffActions": [
            {"__type": "IRPressAction", "ActionId": 0, "Order": 1, "IRCommandName": "PowerOff", "Duration": 2000},
            {"__type": "IRDelayAction", "ActionId": 0, "Order": 2, "Delay": 500}
          ],
          "PowerToggleActionId": 0,
          "PowerToggleActions": [],
          "PowerOnResetActions": [],
          "PowerOnResetInputName": null
        },
        {
          "__type": "ChannelTuningFeature",
          "DeviceId-": 3000001,
          "GlobalDeviceVersionId-": 600001,
          "State": 1,
          "FixedDigits": 3,
          "DateModified": null,
          "StartActions": null,
          "FinishActions": [],
          "GreaterTenActions": null,
          "GreaterHundredActions": null
        }
      ],
      "Commands": [
        {
          "Id-": 800001,
          "Name": "PowerOn",
          "CommandTypeId": "PowerOn",
          "FunctionId-": 10,
          "FunctionGroupId": 1,
          "ProtocolId": 1,
          "KeyCode": "G:Example 32 Bit:()(0x12345678)():3",
          "TransportType": 1,
          "IsLearned": false,
          "DateTaught": null,
          "Parameters": null,
          "Raw": null
        }
      ]
    }
  ]
}
```

#### `MapList.json`

What every key and every touch screen button does. `ButtonMaps` holds one map per activity, `ActivityButtonMap` with `ActivityId-`, and one per device, `DeviceButtonMap` with `DeviceId-`. A map lists its `Buttons`.

- `HardRemoteButton` is a physical key, named in `ButtonKey`, such as `VolumeUp`, `DirectionUp`, `Select`, `Red` or `Guide`.
- `SoftRemoteButton` is a button on the touch screen. `TextOnRemote` is its label, and `MenuItem` places it at `IndexInMenu` in the menu named `Activity.<activity id>` or `Device.<device id>`.
- `GestureRemoteButton` is a gesture on the touch screen, named in `ButtonKey`: `SwipeUp`, `SwipeDown`, `SwipeLeft`, `SwipeRight` and `Tap` were seen.

`ButtonAction` says what a press does, and `ButtonLongPressAction` and `ButtonDoublePressAction` say what a long and a double press do, or hold `null`. A `ButtonCommandAction` sends the command `CommandName` of the device `DeviceId-`. A `ButtonClientAction` runs a function of the remote itself named in `ActionName`, such as `Numpad`, and was seen on touch screen buttons only. `ButtonMapIdentifier` had the form `16417Activity<activity id>` or `16417Device<device id>`. The desktop app's script lists `16417` as the surface id of the Juniper remote, skin 99, which is the Touch. `EventType` was 0 or 1 in a `ButtonAction`, 2 in every long press and 3 in every double press. The meaning of `ButtonState` and `FunctionGroupType` is not known. `FunctionMaps` was `null`.

```json
{
  "ButtonMaps": [
    {
      "__type": "ActivityButtonMap",
      "ActivityId-": 1000001,
      "ButtonMapId-": 9000001,
      "ButtonMapIdentifier": "16417Activity1000001",
      "ButtonMapSurfaceId-": 9100001,
      "SurfaceId-": 9100001,
      "RemoteId-": 9200001,
      "DateModified": null,
      "Sequences": [],
      "Buttons": [
        {
          "__type": "HardRemoteButton",
          "ButtonId": 0,
          "ButtonKey": "VolumeUp",
          "ButtonState": 0,
          "FunctionGroupType": 0,
          "ButtonAction": {"__type": "ButtonCommandAction", "Id": 0, "Order": 0, "EventType": 1, "DeviceId-": 3000001, "CommandName": "VolumeUp", "FunctionId-": 20},
          "ButtonLongPressAction": null,
          "ButtonDoublePressAction": null
        },
        {
          "__type": "SoftRemoteButton",
          "ButtonId": 1000000001,
          "TextOnRemote": "Guide",
          "MenuItem": {"MenuName": "Activity.1000001", "IndexInMenu": 0},
          "ImageId-": 0,
          "ButtonImageKey": null,
          "ButtonImagePath": null,
          "ButtonState": 1,
          "FunctionGroupType": 0,
          "ButtonAction": {"__type": "ButtonCommandAction", "Id": 0, "Order": 0, "EventType": 0, "DeviceId-": 3000001, "CommandName": "Guide", "FunctionId-": 30},
          "ButtonLongPressAction": null,
          "ButtonDoublePressAction": null
        },
        {
          "__type": "GestureRemoteButton",
          "ButtonId": 1000000002,
          "ButtonKey": "SwipeUp",
          "ButtonImageKey": null,
          "ButtonState": 1,
          "FunctionGroupType": 0,
          "ButtonAction": {"__type": "ButtonCommandAction", "Id": 0, "Order": 0, "EventType": 1, "DeviceId-": 3000001, "CommandName": "VolumeUp", "FunctionId-": 20},
          "ButtonLongPressAction": null,
          "ButtonDoublePressAction": null
        }
      ]
    }
  ],
  "FunctionMaps": null
}
```

What the remote reads from a map comes from its engine's loader, `opt/luaworks/tasks/harmonyengine/loader/userconfigreader.lua` in firmware 4.15.330. It names a key by `ButtonKey` and a touch screen button by `IndexInMenu`. It reads a press only when the field holds an object, and a `ButtonCommandAction` only by `DeviceId-` and `CommandName`, which it lowercases. It keeps the commands of `DeviceList.json` under their lowercased `Name` as well. Where a key has no press but a long press, the engine makes the long press its press. The path that turns a key's press into the command it sends reads none of `ButtonId`, `ButtonState` and `EventType`. `EventType` appears among the loader's string constants only beside its handling of home control actions, `HomeControlPressAction`. The screens in `opt/luadraws` show a command's icon by its `FunctionId-`, hide a button whose `ButtonState` is 4, and mark a button the remote's own editing adds, changes or removes with `ButtonState` 2, 3 or 4. A button they build themselves starts with `ButtonState` 1 and `FunctionGroupType` 0.

The measured configuration shows what an edit keeps consistent:

- An activity's name is its `Name` in `ActivityList.json`, and a device's name is the `Name` of its `Device` in `DeviceList.json`. No other file names either of them, because maps and menus refer to them by id.
- Every action of an activity's map sends a command of a device that plays a role in the activity, and every action of a device's map a command of that device.
- An action carries the `FunctionId-` of its command, or `"FunctionId": null` where the command has that instead. A device's map also held actions whose command is not among the device's `Commands`.
- `EventType` is 1 in every press of a key, 2 in every long press and 3 in every double press. `Id` and `Order` are 0.
- No button has all three presses `null`.
- A key holds a long or a double press only beside a press, because the engine makes a lone long press the key's press.
- The keys of an activity's map carry their own `ButtonId` and `ButtonState` 1. Most keys of a device's map carry `ButtonId` 0 and `ButtonState` 0.

`ConfigurationFiles::apply` in `crates/mcharmony-config/src/edit.rs` follows these rules. It writes an added key with `ButtonId` 0, `ButtonState` 1 and `FunctionGroupType` 0, and removes a key whose last press it removes. It refuses a long or a double press for a key without a press, and the removal of a key's press while its long or double press does something. During a sync the remote stores every resource with `json.encode` again, so the order of keys in an edited file does not reach the remote.

#### `ProtocolList.json`

The IR protocols the commands use. A protocol has its `CarrierFrequency` in hertz and one or more `IRSegments`. A segment has a `Header`, a `Payload` and a `Trailer`. Header and trailer are lists of atoms, each a `Value`, which appears to be a duration in microseconds, with `Type` 1 for a pulse and 0 for a pause. The payload sends `NumberOfBits` bits, each encoded by the atoms of its `BitType` in `Encodings`. `CodeSegments` holds fixed sequences such as a repeat frame. `KeyCode` names the segments sent at the start of a key press, while it is held, and at its end.

```json
{
  "Protocols": [
    {
      "__type": "IrProtocol",
      "Id-": 1,
      "Name": "Example 32 Bit",
      "CarrierFrequency": 38000,
      "IsPublic": true,
      "IsPadded": true,
      "IsFullSequence": true,
      "SendingType": 0,
      "HoldDelay": null,
      "PressMinimumRepeats": 1,
      "HoldMinimumRepeats": null,
      "NumberOfLinkedLanguage": 0,
      "Rating": null,
      "Status": null,
      "ControlSection": null,
      "Attributes": [],
      "Flags": [],
      "RelatedProtocols": [],
      "IRSegments": [
        {
          "Name": "Example 32 Bit",
          "TotalLength": 108000,
          "Header": [{"Value": 9000, "Type": 1, "MinValue": null, "MaxValue": null}, {"Value": 4500, "Type": 0, "MinValue": null, "MaxValue": null}],
          "Payload": {
            "NumberOfBits": 32,
            "EncodingType": 0,
            "ToggleBit": null,
            "Encodings": [
              {"BitType": 0, "Atoms": [{"Value": 560, "Type": 1, "MinValue": null, "MaxValue": null}, {"Value": 560, "Type": 0, "MinValue": null, "MaxValue": null}]},
              {"BitType": 1, "Atoms": [{"Value": 560, "Type": 1, "MinValue": null, "MaxValue": null}, {"Value": 1690, "Type": 0, "MinValue": null, "MaxValue": null}]}
            ]
          },
          "Trailer": [{"Value": 560, "Type": 1, "MinValue": null, "MaxValue": null}]
        }
      ],
      "CodeSegments": [
        {
          "Name": "Example 32 Bit KeyCodeRepeat",
          "TotalLength": 0,
          "Header": [{"Value": 9000, "Type": 1, "MinValue": null, "MaxValue": null}, {"Value": 2250, "Type": 0, "MinValue": null, "MaxValue": null}],
          "Payload": null,
          "Trailer": [{"Value": 560, "Type": 1, "MinValue": null, "MaxValue": null}, {"Value": 96000, "Type": 0, "MinValue": null, "MaxValue": null}],
          "Atoms": [{"Value": 9000, "Type": 1, "MinValue": null, "MaxValue": null}, {"Value": 2250, "Type": 0, "MinValue": null, "MaxValue": null}]
        }
      ],
      "KeyCode": {
        "Start": [{"SegmentType": 1, "SegmentName": "Example 32 Bit"}],
        "Repeat": [{"SegmentType": 0, "SegmentName": "Example 32 Bit KeyCodeRepeat"}],
        "Finish": null
      }
    }
  ]
}
```

#### `Settings.json`

The remote's own settings. Each entry has a `SettingId`, a `Name`, its `Values` as a list of texts, a `DefaultValue` and the allowed number of values. These names were seen, with their ids: `UserImages` 1, `BackgroundImage` 2, `TwelveHourClock` 3, `ScreenBrightness` 4, `ScreenTimeout` 5, `IsWiFiEnabled` 6, `ScreenLockFlag` 11, `EditLock` 12, `KeyBrightness` 13, `AccelFlag` 16 and `TimeZoneFlag` 17.

```json
{
  "RemoteName": "Harmony Touch",
  "UserImageBucketUri": "https://images.example.com/UserImages/100/",
  "DefaultImageBucketUri": "https://images.example.com/DefaultImages/100/",
  "Settings": [
    {"SettingId": 13, "Name": "KeyBrightness", "Values": ["35"], "DefaultValue": "35", "MinCount": 0, "MaxCount": 1}
  ]
}
```

#### `Context.json`

The account and the place the remote belongs to. It holds personal data: the account's email address, its account and household ids and URIs, the country, the language, the time zone and the coordinates of the household. None of it belongs in a log, a test fixture or an issue.

```json
{
  "AccountId-": 1234567,
  "HouseholdId-": 7654321,
  "AccountUri": "svcs.example.com/res/account/1234567-example",
  "GlobalRemoteUri": "svcs.example.com/res/globalremote/7777777-example",
  "HouseholdUserProfileUri": "svcs.example.com/res//household/7654321-example/user/default",
  "HouseholdDeviceProfileUri": null,
  "Email": "owner@example.com",
  "Name": "",
  "CountryCode": "US",
  "Language": "en-US",
  "KeyboardLocale": null,
  "Locale": {"Location": {"Latitude": 0.0, "Longitude": 0.0}, "TimeZone": "america/new_york", "UserTimeZone": null},
  "Mode": 0,
  "DataConsent": false,
  "LatestSLAAccepted": false,
  "LatestSLAAcceptedDate": null,
  "SetupSession": {"Type": 0, "Client": null, "SetupType": null, "IsStale": true},
  "ConfigVersion": null,
  "CustomerId": null,
  "InstallerId": null,
  "RemoteJid": null
}
```

#### `CS_<lineup id>.json`

A channel lineup, the list of channels a TV service offers. The file name carries the lineup's id. Each channel has a `number`, which is a text, and a `station` with its id, short and full name and `attributes` such as `HD` or `SD`. One channel carried `popular` and `popularRank`.

```json
{
  "id": "0123456789abcdef01234567",
  "lineupId": "100000-S",
  "msoId": "200000",
  "name": "Example Satellite",
  "operatorName": "Example Operator",
  "location": "Example Country",
  "serviceType": "SATELLITE",
  "channels": [
    {"number": "101", "popular": true, "popularRank": 1, "station": {"id": "89abcdef0123456789abcdef", "shortName": "EX1", "fullName": "Example One", "attributes": ["HD"]}}
  ]
}
```

#### `CD_<ContentProfileKey>.json`

The favorite channels of one device. The file name carries the `ContentProfileKey` the device has in `DeviceList.json`, which on the measured Touch equals the device's id. `services` maps a lineup id to its `dialPositions`, each a channel `number` as text, a `station` id, and `added`.

```json
{
  "id": "fedcba9876543210fedcba98",
  "device_profile_uri": "svcs.example.com/res/device/3000001-example",
  "services": {
    "0123456789abcdef01234567": {
      "dialPositions": [{"number": "1", "station": "89abcdef0123456789abcdef", "added": false}]
    }
  }
}
```

#### `ContentUser.json`

The household's content profile. `preferences` maps a device id to a lineup id to the list of favorite `stations`. `location` holds the locale, the country and a postal code, which is personal data.

```json
{
  "id": "0011223344556677889900aa",
  "user_profile_uri": "svcs.example.com/res//household/7654321-example/user/default",
  "location": {"locale": "en-US", "postalCode": "00000", "country": "US"},
  "preferences": {
    "3000001": {"0123456789abcdef01234567": {"stations": [{"id": "89abcdef0123456789abcdef"}]}}
  }
}
```

#### `preferences`

The account the remote is bound to. It holds `email`, `accountId`, `remoteId`, `discoveryServerUri`, `configStale`, `authToken`, `mode`, `susChannel` and `language`. Compared with the `getprovisioninfo` answer, it has `remoteId`, `discoveryServerUri`, `configStale` and `authToken`, an access token for Logitech's services, and it lacks `activeRemoteId`, `discoveryServer`, `se` and `username`. The token is a credential. The configuration itself lies in the other files.

```json
{"email":"owner@example.com","accountId":"1234567","remoteId":9200001,"discoveryServerUri":"https:\/\/svcs.example.com\/Discovery\/Discovery.svc","configStale":false,"authToken":"<token>","mode":0,"susChannel":"production","language":"en-US"}
```

## Restoring a backup

A backup is restored through a full sync. The remote asks for each resource of its configuration, and McHarmony answers from the backup. Nothing in this section has run on a Touch. It comes from the firmware image 4.15.330 for the Touch, whose scripts in `opt/luaworks` are Lua bytecode and whose scripts in `opt/luadraws` are Lua source, and from Logitech's desktop app. The function is `restore_configuration` in `crates/mcharmony-protocol/src/restore.rs`, and the command line tool `mcharmony-restore` runs it.

### What the firmware does in a full sync

The firmware handles `vnd.logitech.setup/vnd.logitech.sync` in `startSync`. While a sync is running it answers with the status `202` and the message `Sync in progress`. Otherwise it starts a sync, empties its queue of requests and answers with `200`.

The sync then runs in two phases. In the first, a remote in the offline mode `0` or `1` queues one `get` for each of these resources, with the entity tag it holds for it.

```text
harmony://Account/<account id>/ActivityList
harmony://Account/<account id>/DeviceList
harmony://Account/<account id>/MapList?excludeFunctionMaps=true
harmony://Remote/<remote id>/Context
harmony://Account/<account id>/Remote/<remote id>/Settings
harmony://Account/<account id>/ProtocolList
```

A remote in the modes `3` and `4` also asks for `harmony://Account/<account id>/CapabilityList`. A poll hands the host every queued request at once, each with `uri`, `verb` and, where the remote holds one, `etag`. Once the last of these requests is answered, the firmware reloads its configuration. From which folder it loads then, the new one of the running sync or the one in place, is not known, so it is not known whether the remote shows the restored resources before the sync finishes.

In the second phase the remote's interface asks for the content and the images. In this order it asks for the household's user content, `content://1.0/user;<HouseholdUserProfileUri>`, the content of each device with favorite channels, the channel lineup of each favorite service, `content://1.0/service/<service id>`, and then the images. The images are the pictures of the activities at `BaseImageUri` and `ImageKey` with their `_small` versions, station logos as `content-image://1.0/station/<station id>/image;maxX=54;maxY=54;type=png`, custom pictures as `content-image://1.0/image/<id>`, and pictures of scenes and albums as `content-image://1.0/externalImage/<URL-encoded URL>`. Once every image is answered, the interface sends `proxy.finished`, the firmware ends the sync, and the next poll brings `proxy://Finished`.

The firmware stores each answered resource under a name it takes from the URI. A `harmony://` resource is named by the letters and digits after the last `/`, so `MapList?excludeFunctionMaps=true` becomes `MapList`. The user content becomes `ContentUser`, the content of a device becomes `CD_` and the `ContentProfileKey` of the device whose id stands between a `/` and a `-` in the URI, and a lineup becomes `CS_` and the service id. A station logo is named by the part before the last `/`, another `content-image://` image by the last part up to its last `.`, and an image on the web by its file name before `.png`. These are the names in `index.json`.

During a sync the firmware writes the resources into a separate folder. When the sync finishes, it renames its resource folder aside, puts the new folder in its place and deletes the old one, and it moves the old folder back when a rename fails. When the sync aborts, it drops the new folder. So the stored configuration changes only at the end of a sync that finishes.

The firmware takes the answers as follows.

| Answer | What the firmware does |
|--------|------------------------|
| `200` with `etag` and `resource` to a `harmony://` request | Stores the resource, which it writes back as JSON, under the entity tag. |
| `304` | Keeps the resource it holds. |
| `200` with `etag` and `resource` to a `content://` request | Stores the resource as JSON. |
| `200` with `etag` and `resource` to an image request | Decodes the resource from base64 and stores the bytes with the `body-type`, or `image/png` without one. |
| A status from `400` to `599` to any request but an image | Aborts the sync. The interface then sends `proxy.abort`, and the next poll brings `proxy://Abort`. |

### How McHarmony restores a backup

1. It checks the backup: `index.json` must list the six resources of the first phase, every JSON resource it lists must be there as a file that parses, and `Context.json` must hold `AccountId-` and `GlobalRemoteUri`. A backup that fails sends nothing.
2. It reads the remote's current configuration as "How McHarmony reads the configuration" describes, so the developer flag is set for the read and cleared afterwards, and hands it to the caller to save. When the save fails, it stops.
3. It compares `AccountId-` and `GlobalRemoteUri` in both `Context.json` files and stops when they differ, because the URIs of the sync carry the account id and the remote id.
4. It sends `vnd.logitech.setup/vnd.logitech.sync`. When the remote answers with another status than `200`, it stops, so a sync that is already running is left alone. When the answer is missing or cannot be read, the request was written and a sync may run, so McHarmony makes the remote abort as step 7 describes. McHarmony does not set the clock as the desktop app does.
5. It answers the polls. A request gets the backup's resource under the name the firmware gives it, with status `200`, the URI, the backup's entity tag, the `body-type` `application/json` and the resource as parsed JSON. A backup holds no image bytes, so every image request gets `304` and the request's entity tag, and the remote keeps its own image. A request for any other resource the backup does not hold gets the same answer. Answers longer than 500 data packets are written in several bursts.
6. When the restore is canceled, or the remote asks with another verb than `get`, every further request for a configuration resource gets `500`, which makes the remote abort and keep its configuration. Image requests still get `304`, because the firmware does not abort on an image answer. A cancel therefore stops the sync only while the remote still asks for a resource of the first phase or for content. A cancel after the remote's last such request cannot stop it. When no request got `500`, the remote finishes with the whole backup and its own images, and the restore ends without an error and says so.
7. It ends when the remote sends `proxy://Finished`. When a request got `500` and the remote still finishes, the restore ends with an error, because which configuration the remote holds then is not known, and the saved current configuration is the way back. When a write or a read fails during the sync, when the remote stops asking or asks past the loop's limit before it finishes, and when the code that shows the progress fails, McHarmony starts a new session and answers every request with `500` until the remote sends `proxy://Abort` or stops asking. The error then says whether the remote confirmed the abort, finished the sync instead, or did neither. After a panic of the progress code, no error is returned, because the panic goes on. A last progress line carries the abort's result instead. The tool `mcharmony-restore` prints a warning naming the saved file when the remote finished after a refused request, finished instead of aborting, or did not confirm the abort.

The sync itself writes nothing but hlapi requests, and it does not touch the developer flag.

## Open

A successful answer to a file request carries the status code `200` and the file as text in `result`. Of its other keys, only the cut off answer to an image request was kept, and it begins with `errorMessage` holding `OK` and `mime` naming the request without its parameters. How a host can read an image file whole is not known.

For `/tde/enable`, it is not known what else the flag changes on the remote and whether `0` deletes `/etc/tdeenable`.

In the configuration files, the meaning of these fields is not known: `Type`, `ActivityGroup` and `State` of an activity, `ButtonState` and `FunctionGroupType` of a button, the number at the end of a `KeyCode`, and the values of `DeviceCapability`.

The resources behind `content://`, `harmony://`, `/CommandList` and `/Context` that the remote asks for during a full sync have not been seen, so it is not known whether they have the format of the files. The reverse syncs did not bring them: two ran on the Touch with firmware 4.15.330 on 2026-12-07, and neither brought a request for a resource. Whether a reverse sync sends resources after changes made on the remote itself was not tried.

It is not known how the firmware takes a `get` answered without a resource.

A restore has not run on a Touch. Not measured are the mode the Touch syncs in, the answer to `vnd.logitech.setup/vnd.logitech.sync`, the requests of a full sync and their order, from which folder the firmware reloads its configuration once the first phase is answered, whether the Touch takes the answers of "Restoring a backup" as its firmware's scripts suggest, and whether a sync that the host stops answering ends on the remote by itself. Each burst of the posted write of 510 data packets on 2026-12-08 got an answer, as "Writing a file" shows, but the Touch's answer to that request held no `errorCode` and no `result`, so whether the firmware took the whole request of a write in two bursts is not measured. The second phase asks for the content of a device with a URI that the scripts build in `favMgr`, which was not examined, so the form `/<device id>-` is taken from the firmware's pattern alone.

Access on Linux through libusb has not been tried with a Touch.
