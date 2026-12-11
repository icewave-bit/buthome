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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub signal_bars: u8,
    pub network: String,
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
            network: String::new(),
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
        status.network.clear();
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
        status.network.clear();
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
        status.network.clear();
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
            status.network.clear();
        }
        _ => {
            status.service = "No Service".to_string();
            status.network.clear();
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
    let kind = env
        .call_method(telephony, "getNetworkType", "()I", &[])?
        .i()?;
    // TelephonyManager: EDGE=2, UMTS=3, HSDPA=8, HSUPA=9, HSPA=10, LTE=13, HSPAP=15.
    status.network = match kind {
        2 => "E".to_string(),
        3 | 8 | 9 | 10 | 15 => "3G".to_string(),
        13 => "4G".to_string(),
        _ => String::new(),
    };
    Ok(())
}

fn apply_signal(env: &mut jni::JNIEnv, telephony: &JObject, status: &mut Status) -> Result<()> {
    let cells = env
        .call_method(telephony, "getAllCellInfo", "()Ljava/util/List;", &[])?
        .l()?;
    if cells.is_null() {
        return Ok(());
    }
    let size = env.call_method(&cells, "size", "()I", &[])?.i()?;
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
            return Ok(());
        }
        let level = env.call_method(&strength, "getLevel", "()I", &[])?.i()?;
        status.signal_bars = level.clamp(0, 4) as u8;
        return Ok(());
    }
    Ok(())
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
