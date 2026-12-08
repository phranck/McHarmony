//! What the Harmony Touch the protocol was measured on reported, for the tests of this crate and
//! of the app. The app turns on the `fixtures` feature for its tests only.

use crate::sysinfo::{Model, SysInfo};

/// The firmware version of the Touch the protocol was measured on.
pub const TOUCH_FIRMWARE: &str = "4.15.330";

/// The hlapi request the probe wrote to the measured Touch, which the Touch answered. It is 56
/// bytes long, so it fits into one data packet.
pub const TOUCH_PROVISION_INFO_REQUEST: &str =
    "vnd.logitech.setup/vnd.logitech.account?getprovisioninfo";

/// The measured Touch's answer to `vnd.logitech.setup/vnd.logitech.syncRemoteChanges`, exactly as
/// it arrived. It holds no account data.
pub const TOUCH_REVERSE_SYNC_ANSWER: &str = r#"Response,{"errorMessage":"OK","mime":"vnd.logitech.setup\/vnd.logitech.syncRemoteChanges","result":null,"errorCode":"200"}"#;

/// The measured Touch's answer to a proxy read that held `proxy://Finished` only, exactly as it
/// arrived: the request list is a JSON text inside `result`, every `/` is written `\/`, and the
/// verb is `POST`. It holds no account data.
pub const TOUCH_FINISHED_POLL_ANSWER: &str = r#"Response,{"errorMessage":"OK","mime":"vnd.logitech.proxy\/vnd.logitech.request?read","result":"{\"requests\":[{\"verb\":\"POST\",\"uri\":\"proxy:\\\/\\\/Finished\"}]}","errorCode":"200"}"#;

/// The measured Touch's answer to a `Content-Length` announcement written with a done packet,
/// exactly as it arrived. Unlike its other answers it carries `errorCode` as the number `200`
/// and no `errorMessage` or `mime`. It holds no account data.
pub const TOUCH_CONTENT_LENGTH_ANSWER: &str = r#"Response,{"result":null,"errorCode":200}"#;

/// The measured Touch's answer to a `vnd.logitech.proxy/vnd.logitech.response?write` request
/// written with a done packet, exactly as it arrived. It holds no account data.
pub const TOUCH_RESPONSE_WRITE_ANSWER: &str = r#"Response,{"errorMessage":"OK","mime":"vnd.logitech.proxy\/vnd.logitech.response?write","result":null,"errorCode":"200"}"#;

/// The measured Touch's answer to the file request for `index.json` without the developer flag,
/// exactly as it arrived on 2026-12-07: the status code `594` and a `null` result. It holds no
/// account data.
pub const TOUCH_PRODUCTION_MODE_ANSWER: &str = r#"Response,{"errorMessage":"Cannot access this API in production mode.","mime":"vnd.logitech.connect\/vnd.logitech.jsonfiletransfer?get","result":null,"errorCode":"594"}"#;

/// The `index.json` the measured Touch sent on 2026-12-07 with the developer flag set, as the
/// `result` of its answer carried it, with every resource id and every etag replaced by an
/// invented value of the same form. It lists 9 JSON resources, among them one `CD_` and one `CS_`
/// file, and 50 images, and it writes every `/` as `\/`, as the Touch does.
pub const TOUCH_INDEX: &str = include_str!("fixtures/touch-index.json");

/// The JSON resources [`TOUCH_INDEX`] lists, as file names in the order a read requests them.
pub const TOUCH_INDEX_JSON_FILES: [&str; 9] = [
    "ActivityList.json",
    "CD_11111152.json",
    "CS_aaaaaaaaaaaaaaaaaaaaaa68.json",
    "ContentUser.json",
    "Context.json",
    "DeviceList.json",
    "MapList.json",
    "ProtocolList.json",
    "Settings.json",
];

/// The `ButtonKey` of every `HardRemoteButton` in the `MapList.json` the measured Touch sent on
/// 2026-12-07, each name once, in alphabetical order. A key name is the same on every Touch, so it
/// holds no account data.
pub const TOUCH_KEY_NAMES: [&str; 26] = [
    "Blue",
    "ChannelDown",
    "ChannelUp",
    "DVR",
    "DirectionDown",
    "DirectionLeft",
    "DirectionRight",
    "DirectionUp",
    "Exit",
    "FastForward",
    "Green",
    "Guide",
    "Info",
    "Menu",
    "Pause",
    "Play",
    "PrevChannel",
    "Record",
    "Red",
    "Rewind",
    "Select",
    "Stop",
    "VolumeDown",
    "VolumeMute",
    "VolumeUp",
    "Yellow",
];

/// The `ButtonKey` of every `GestureRemoteButton` in the same `MapList.json` as
/// [`TOUCH_KEY_NAMES`], each name once, in alphabetical order.
pub const TOUCH_GESTURE_NAMES: [&str; 5] =
    ["SwipeDown", "SwipeLeft", "SwipeRight", "SwipeUp", "Tap"];

/// Returns the system information of the measured Touch.
#[must_use]
pub fn touch() -> SysInfo {
    SysInfo {
        model: Model::HarmonyTouch,
        firmware: TOUCH_FIRMWARE.to_owned(),
    }
}

/// Returns the `/sys/sysinfo` the measured Touch sent, with the serial number replaced by zeros.
#[must_use]
pub fn touch_sysinfo() -> String {
    format!(
        "skin 0x63\nusb_product_id 0xc12b\nfw_ver {TOUCH_FIRMWARE}\narch 0x11\n\
         serial_number 0000000000\nstatus normal\nhw_ver 01.00\nlink_type hid\n\
         usb_vendor_id 0x046d\nlink_packet_length 64\nfw_type 0x00\nram_size 64MB\n\
         link_hw usb\nfeature Infrared\n"
    )
}
