use android_activity::AndroidApp;
use jni::errors::{Error, Result};
use jni::objects::{JObject, JValue};

use crate::open::with_activity;

const PERMISSION_GRANTED: i32 = 0;
const BATTERY_STATUS_CHARGING: i32 = 2;
const RINGER_MODE_SILENT: i32 = 0;
const RINGER_MODE_VIBRATE: i32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
    Normal,
    Vibrate,
    Silent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryStage {
    Low,
    Mid,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Network {
    G2,
    G3,
    G4,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// 0 none, 1 very low, 2 low, 3 medium, 4 high, 5 max.
    pub signal_bars: u8,
    pub network: Option<Network>,
    /// Carrier name, "Emergency calls only", or "No Service".
    pub service: String,
    pub unread_sms: bool,
    pub sound: Sound,
    pub battery: BatteryStage,
    pub charging: bool,
}

impl Default for Status {
    fn default() -> Self {
        Self {
            signal_bars: 0,
            network: None,
            service: "No Service".to_string(),
            unread_sms: false,
            sound: Sound::Normal,
            battery: BatteryStage::Mid,
            charging: false,
        }
    }
}

pub fn read(app: &AndroidApp) -> Status {
    with_activity(app, |env, activity| {
        env.with_local_frame(64, |env| Ok::<_, Error>(gather(env, activity)))
    })
    .unwrap_or_default()
}

fn gather(env: &mut jni::JNIEnv, activity: &JObject) -> Status {
    let mut status = Status::default();
    read_battery(env, activity, &mut status);
    read_sound(env, activity, &mut status);
    read_radio(env, activity, &mut status);
    read_sms(env, activity, &mut status);
    clear_exception(env);
    status
}

fn read_battery(env: &mut jni::JNIEnv, activity: &JObject, status: &mut Status) {
    if let Err(err) = apply_battery(env, activity, status) {
        eprintln!("and_home: status battery: {err}");
        clear_exception(env);
        status.battery = BatteryStage::Mid;
        status.charging = false;
    }
}

fn apply_battery(env: &mut jni::JNIEnv, activity: &JObject, status: &mut Status) -> Result<()> {
    let action = env.new_string("android.intent.action.BATTERY_CHANGED")?;
    let filter = env.new_object(
        "android/content/IntentFilter",
        "(Ljava/lang/String;)V",
        &[JValue::Object(action.as_ref())],
    )?;
    let none = JObject::null();
    let intent = env
        .call_method(
            activity,
            "registerReceiver",
            "(Landroid/content/BroadcastReceiver;Landroid/content/IntentFilter;)Landroid/content/Intent;",
            &[JValue::Object(&none), JValue::Object(&filter)],
        )?
        .l()?;
    if intent.is_null() {
        return Ok(());
    }
    let level = int_extra(env, &intent, "level")?;
    let scale = int_extra(env, &intent, "scale")?;
    let state = int_extra(env, &intent, "status")?;
    if level < 0 || scale <= 0 {
        return Ok(());
    }
    let percent = (i64::from(level) * 100 / i64::from(scale)).clamp(0, 100) as i32;
    status.battery = if percent <= 33 {
        BatteryStage::Low
    } else if percent <= 66 {
        BatteryStage::Mid
    } else {
        BatteryStage::High
    };
    status.charging = state == BATTERY_STATUS_CHARGING;
    Ok(())
}

fn int_extra(env: &mut jni::JNIEnv, intent: &JObject, name: &str) -> Result<i32> {
    let key = env.new_string(name)?;
    env.call_method(
        intent,
        "getIntExtra",
        "(Ljava/lang/String;I)I",
        &[JValue::Object(key.as_ref()), JValue::Int(-1)],
    )?
    .i()
}

fn read_sound(env: &mut jni::JNIEnv, activity: &JObject, status: &mut Status) {
    if let Err(err) = apply_sound(env, activity, status) {
        eprintln!("and_home: status sound: {err}");
        clear_exception(env);
        status.sound = Sound::Normal;
    }
}

fn apply_sound(env: &mut jni::JNIEnv, activity: &JObject, status: &mut Status) -> Result<()> {
    let audio = system_service(env, activity, "audio")?;
    let mode = env.call_method(&audio, "getRingerMode", "()I", &[])?.i()?;
    status.sound = match mode {
        RINGER_MODE_SILENT => Sound::Silent,
        RINGER_MODE_VIBRATE => Sound::Vibrate,
        _ => Sound::Normal,
    };
    Ok(())
}

fn read_radio(env: &mut jni::JNIEnv, activity: &JObject, status: &mut Status) {
    if !permission_granted(env, activity, "android.permission.READ_PHONE_STATE") {
        return;
    }
    let telephony = match system_service(env, activity, "phone") {
        Ok(telephony) => telephony,
        Err(err) => {
            eprintln!("and_home: status phone: {err}");
            clear_exception(env);
            return;
        }
    };
    if let Err(err) = apply_network(env, &telephony, status) {
        eprintln!("and_home: status network: {err}");
        clear_exception(env);
        status.network = None;
    }
    if let Err(err) = apply_signal(env, &telephony, status) {
        eprintln!("and_home: status signal: {err}");
        clear_exception(env);
        status.signal_bars = 0;
    }
    if let Err(err) = apply_service(env, &telephony, status) {
        eprintln!("and_home: status service: {err}");
        clear_exception(env);
        status.service = "No Service".to_string();
        status.network = None;
    }
}

fn apply_service(env: &mut jni::JNIEnv, telephony: &JObject, status: &mut Status) -> Result<()> {
    let state_obj = env
        .call_method(
            telephony,
            "getServiceState",
            "()Landroid/telephony/ServiceState;",
            &[],
        )?
        .l()?;
    if state_obj.is_null() {
        status.service = "No Service".to_string();
        status.network = None;
        return Ok(());
    }
    let state = env.call_method(&state_obj, "getState", "()I", &[])?.i()?;
    // ServiceState: IN_SERVICE=0, OUT_OF_SERVICE=1, EMERGENCY_ONLY=2, POWER_OFF=3.
    match state {
        0 => {
            let name = env
                .call_method(telephony, "getNetworkOperatorName", "()Ljava/lang/String;", &[])?
                .l()?;
            status.service = jstring(env, &name).unwrap_or_default();
            if status.service.is_empty() {
                status.service = "No Service".to_string();
            }
        }
        2 => {
            status.service = "Emergency calls only".to_string();
            status.network = None;
        }
        _ => {
            status.service = "No Service".to_string();
            status.network = None;
        }
    }
    Ok(())
}

fn jstring(env: &mut jni::JNIEnv, value: &JObject) -> Result<String> {
    if value.is_null() {
        return Ok(String::new());
    }
    let java = unsafe { jni::objects::JString::from_raw(value.as_raw()) };
    let text = env.get_string(&java)?.to_string_lossy().into_owned();
    let _ = java.into_raw();
    Ok(text)
}

fn apply_network(env: &mut jni::JNIEnv, telephony: &JObject, status: &mut Status) -> Result<()> {
    // getNetworkType is the data connection. It is 0 when mobile data is off,
    // so the voice radio is the connection the status row should show.
    let data = env
        .call_method(telephony, "getNetworkType", "()I", &[])?
        .i()?;
    let kind = if data != 0 {
        data
    } else {
        match env.call_method(telephony, "getVoiceNetworkType", "()I", &[]) {
            Ok(value) => value.i()?,
            Err(_) => {
                clear_exception(env);
                0
            }
        }
    };
    status.network = network_kind(kind);
    Ok(())
}

fn network_kind(kind: i32) -> Option<Network> {
    // TelephonyManager network types through API 27. EDGE is a 2G radio.
    match kind {
        1 | 2 | 4 | 7 | 11 | 16 => Some(Network::G2),
        3 | 5 | 6 | 8 | 9 | 10 | 12 | 14 | 15 | 17 => Some(Network::G3),
        13 | 19 => Some(Network::G4),
        _ => None,
    }
}

fn apply_signal(env: &mut jni::JNIEnv, telephony: &JObject, status: &mut Status) -> Result<()> {
    match cached_signal(env, telephony) {
        Ok(Some(level)) => {
            status.signal_bars = level;
            return Ok(());
        }
        Ok(None) => {}
        Err(_) => clear_exception(env),
    }
    if let Some(level) = cell_signal(env, telephony)? {
        status.signal_bars = level;
    }
    Ok(())
}

fn cached_signal(env: &mut jni::JNIEnv, telephony: &JObject) -> Result<Option<u8>> {
    // Present on Android 8.1 as a framework method. getAllCellInfo is often empty there.
    let strength = env
        .call_method(
            telephony,
            "getSignalStrength",
            "()Landroid/telephony/SignalStrength;",
            &[],
        )?
        .l()?;
    if strength.is_null() {
        return Ok(None);
    }
    let level = env.call_method(&strength, "getLevel", "()I", &[])?.i()?;
    let asu = env
        .call_method(&strength, "getGsmSignalStrength", "()I", &[])?
        .i()?;
    if let Some(bars) = asu_bars(asu) {
        if bars > 0 {
            return Ok(Some(bars));
        }
    }
    if let Ok(value) = env.call_method(&strength, "getLteSignalStrength", "()I", &[]) {
        if let Some(bars) = asu_bars(value.i()?) {
            if bars > 0 {
                return Ok(Some(bars));
            }
        }
    } else {
        clear_exception(env);
    }
    if (0..=4).contains(&level) {
        Ok(Some(level_bars(level)))
    } else {
        Ok(None)
    }
}

fn asu_bars(asu: i32) -> Option<u8> {
    if !(0..99).contains(&asu) {
        return None;
    }
    if asu == 0 {
        return Some(0);
    }
    let bars = if asu <= 31 {
        (asu * 5 + 30) / 31
    } else {
        (asu.min(97) * 5 + 96) / 97
    };
    Some(bars.clamp(1, 5) as u8)
}

fn level_bars(level: i32) -> u8 {
    match level {
        1 => 1,
        2 => 2,
        3 => 4,
        4 => 5,
        _ => 0,
    }
}

fn cell_signal(env: &mut jni::JNIEnv, telephony: &JObject) -> Result<Option<u8>> {
    let cells = env
        .call_method(telephony, "getAllCellInfo", "()Ljava/util/List;", &[])?
        .l()?;
    if cells.is_null() {
        return Ok(None);
    }
    let size = env.call_method(&cells, "size", "()I", &[])?.i()?;
    let mut best: Option<u8> = None;
    for index in 0..size {
        let info = env
            .call_method(
                &cells,
                "get",
                "(I)Ljava/lang/Object;",
                &[JValue::Int(index)],
            )?
            .l()?;
        if info.is_null() {
            continue;
        }
        let registered = env.call_method(&info, "isRegistered", "()Z", &[])?.z()?;
        if !registered {
            let _ = env.delete_local_ref(info);
            continue;
        }
        let strength = env
            .call_method(
                &info,
                "getCellSignalStrength",
                "()Landroid/telephony/CellSignalStrength;",
                &[],
            )?
            .l()?;
        if strength.is_null() {
            let _ = env.delete_local_ref(info);
            continue;
        }
        let asu = env.call_method(&strength, "getAsuLevel", "()I", &[])?.i()?;
        let level = env.call_method(&strength, "getLevel", "()I", &[])?.i()?;
        let bars = match asu_bars(asu) {
            Some(bars) if bars > 0 => bars,
            _ => level_bars(level),
        };
        best = Some(best.map_or(bars, |current| current.max(bars)));
        let _ = env.delete_local_ref(strength);
        let _ = env.delete_local_ref(info);
    }
    Ok(best)
}

fn read_sms(env: &mut jni::JNIEnv, activity: &JObject, status: &mut Status) {
    if !permission_granted(env, activity, "android.permission.READ_SMS") {
        return;
    }
    match unread_inbox(env, activity) {
        Ok(unread) => status.unread_sms = unread,
        Err(err) => {
            eprintln!("and_home: status sms: {err}");
            clear_exception(env);
            status.unread_sms = false;
        }
    }
}

fn unread_inbox(env: &mut jni::JNIEnv, activity: &JObject) -> Result<bool> {
    let resolver = env
        .call_method(
            activity,
            "getContentResolver",
            "()Landroid/content/ContentResolver;",
            &[],
        )?
        .l()?;
    let address = env.new_string("content://sms/inbox")?;
    let uri = env
        .call_static_method(
            "android/net/Uri",
            "parse",
            "(Ljava/lang/String;)Landroid/net/Uri;",
            &[JValue::Object(address.as_ref())],
        )?
        .l()?;
    let projection = env.new_object_array(
        1,
        "java/lang/String",
        env.new_string("read")?,
    )?;
    let selection = env.new_string("type=1")?;
    let sort = env.new_string("date DESC")?;
    let none = JObject::null();
    let cursor = env
        .call_method(
            &resolver,
            "query",
            "(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;",
            &[
                JValue::Object(&uri),
                JValue::Object(&projection),
                JValue::Object(selection.as_ref()),
                JValue::Object(&none),
                JValue::Object(sort.as_ref()),
            ],
        )?
        .l()?;
    if cursor.is_null() {
        return Ok(false);
    }
    let found = env.call_method(&cursor, "moveToFirst", "()Z", &[])?.z()?;
    let unread = if found {
        let column = env.call_method(&cursor, "getColumnIndex", "(Ljava/lang/String;)I", &[
            JValue::Object(env.new_string("read")?.as_ref()),
        ])?.i()?;
        column >= 0 && env.call_method(&cursor, "getInt", "(I)I", &[JValue::Int(column)])?.i()? == 0
    } else {
        false
    };
    if env.call_method(&cursor, "close", "()V", &[]).is_err() {
        clear_exception(env);
    }
    Ok(unread)
}

fn permission_granted(env: &mut jni::JNIEnv, activity: &JObject, name: &str) -> bool {
    match check_permission(env, activity, name) {
        Ok(granted) => granted,
        Err(err) => {
            eprintln!("and_home: status permission: {err}");
            clear_exception(env);
            false
        }
    }
}

fn check_permission(env: &mut jni::JNIEnv, activity: &JObject, name: &str) -> Result<bool> {
    let permission = env.new_string(name)?;
    let code = env
        .call_method(
            activity,
            "checkSelfPermission",
            "(Ljava/lang/String;)I",
            &[JValue::Object(permission.as_ref())],
        )?
        .i()?;
    Ok(code == PERMISSION_GRANTED)
}

fn system_service<'a>(
    env: &mut jni::JNIEnv<'a>,
    activity: &JObject,
    name: &str,
) -> Result<JObject<'a>> {
    let service = env.new_string(name)?;
    let object = env
        .call_method(
            activity,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[JValue::Object(service.as_ref())],
        )?
        .l()?;
    if object.is_null() {
        Err(Error::NullPtr("system service"))
    } else {
        Ok(object)
    }
}

fn clear_exception(env: &jni::JNIEnv) {
    if env.exception_check().unwrap_or(true) {
        let _ = env.exception_clear();
    }
}
