//! The one Android device bmac presents to Google: Google-Play-API's default profile with `arm64-v8a` as the only
//! ABI, the profile the shipped macOS launcher sends (ADR-006 decision 7).
//! Values from Google-Play-API (github.com/minecraft-linux/Google-Play-API) at commit 873b957, Apache-2.0;
//! subject to ADR-005.
//!
//! No device ids: no MAC, MEID or serial, and logging id 0. [`crate::google::proto`] has no field for any of them.

mod lists;
#[cfg(test)]
mod tests;

use crate::google::proto::{
    AndroidBuildProto, AndroidCheckinProto, AndroidCheckinRequest, DeviceConfigurationProto,
    FeatureWithGlVersion,
};

/// Bumped whenever a value here changes, so a stored check-in made with an older profile is redone (ADR-006
/// decision 10).
pub const PROFILE_VERSION: u32 = 1;

// Scalars from `include/playapi/device_info.h:48-114`, except the ABI, which is what upstream's macOS UI sends.
/// Android's `device_type` for a tablet.
const DEVICE_TYPE: i32 = 3;
const FINGERPRINT: &str = "diy/desktop/desktop:6.0/DSKTOP/desktop:user/release-keys";
const BUILD_ID: &str = "DSKTOP";
const PRODUCT: &str = "desktop";
const BRAND: &str = "diy";
const BOOTLOADER: &str = "unknown";
const CLIENT: &str = "android-google";
const BUILD_TIMESTAMP: i64 = 1_480_546_800;
const GOOGLE_SERVICES: i32 = 251_333_035;
const VENDING_VERSION: i32 = 84_582_130;
const VENDING_VERSION_STRING: &str = "45.8.21-31 [0] [PR] 747433787";
const DEVICE: &str = "D001";
const SDK: i32 = 36;
const VERSION_STRING: &str = "6.0.1";
const MODEL: &str = "DIY_D001";
const MANUFACTURER: &str = "diy";
const BUILD_PRODUCT: &str = "desktop";
const ABI: &str = "arm64-v8a";
/// OpenGL ES 3.2.
const GL_ES_VERSION: i32 = 0x30002;
const LOCALE: &str = "en_US";
const TIME_ZONE: &str = "America/New_York";
const ROAMING: &str = "WIFI::";

/// Which request a [`device_configuration`] is for. Upstream gives every feature a GL ES version on check-in only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigFor {
    Checkin,
    UploadDeviceConfig,
}

/// `User-Agent` for Play API requests.
pub fn finsky_user_agent() -> String {
    format!(
        "Android-Finsky/{VENDING_VERSION_STRING} (api=3,versionCode={VENDING_VERSION},sdk={SDK},device={DEVICE},\
         hardware={PRODUCT},product={BUILD_PRODUCT},platformVersionRelease={VERSION_STRING},buildId={BUILD_ID},\
         isWideScreen=0,supportedAbis={ABI})"
    )
}

/// `User-Agent` for check-in.
pub fn checkin_user_agent() -> String {
    format!("Dalvik/2.1.0 (Linux; U; Android {VERSION_STRING}; {MODEL} Build/{BUILD_ID})")
}

pub fn device_configuration(purpose: ConfigFor) -> DeviceConfigurationProto {
    let strings = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let feature_gles = (purpose == ConfigFor::Checkin).then_some(0);
    DeviceConfigurationProto {
        // finger, qwerty, no navigation, xlarge
        touch_screen: Some(3),
        keyboard: Some(2),
        navigation: Some(1),
        screen_layout: Some(4),
        has_hard_keyboard: Some(false),
        has_five_way_navigation: Some(false),
        screen_density: Some(420),
        gl_es_version: Some(GL_ES_VERSION),
        system_shared_library: strings(&lists::SHARED_LIBRARIES),
        system_available_feature: strings(&lists::FEATURES),
        native_platform: vec![ABI.to_string()],
        screen_width: Some(1080),
        screen_height: Some(2424),
        system_supported_locale: strings(&lists::LOCALES),
        smallest_screen_width_dp: Some(1080),
        low_ram_device: Some(false),
        total_memory_bytes: Some(4_093_796_352),
        max_num_of_cpu_cores: Some(4),
        new_system_available_feature: lists::FEATURES
            .iter()
            .map(|name| FeatureWithGlVersion {
                name: Some(name.to_string()),
                gl_es_version: feature_gles,
            })
            .collect(),
        screen_layout2: Some(2),
        keyguard_device_secure: Some(false),
    }
}

/// The profile's part of a check-in request, with upstream's `version` 3 and `fragment` 0.
/// [`crate::google::checkin`] adds `checkin.lastCheckinMsec`, the event, the account cookies and the ids Google
/// returned earlier.
pub fn checkin_request() -> AndroidCheckinRequest {
    let build = AndroidBuildProto {
        id: Some(FINGERPRINT.into()),
        product: Some(PRODUCT.into()),
        carrier: Some(BRAND.into()),
        bootloader: Some(BOOTLOADER.into()),
        client: Some(CLIENT.into()),
        timestamp: Some(BUILD_TIMESTAMP),
        google_services: Some(GOOGLE_SERVICES),
        device: Some(DEVICE.into()),
        sdk_version: Some(SDK),
        model: Some(MODEL.into()),
        manufacturer: Some(MANUFACTURER.into()),
        build_product: Some(BUILD_PRODUCT.into()),
        ota_installed: Some(false),
    };
    AndroidCheckinRequest {
        checkin: Some(AndroidCheckinProto {
            build: Some(build),
            roaming: Some(ROAMING.into()),
            user_number: Some(0),
            device_type: Some(DEVICE_TYPE),
            voice_capable: Some(false),
            ..Default::default()
        }),
        locale: Some(LOCALE.into()),
        // Upstream's macOS UI never generates a logging id and sends 0.
        logging_id: Some(0),
        time_zone: Some(TIME_ZONE.into()),
        device_configuration: Some(device_configuration(ConfigFor::Checkin)),
        user_serial_number: Some(0),
        version: Some(3),
        fragment: Some(0),
        ..Default::default()
    }
}
