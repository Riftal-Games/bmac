//! Hand-written prost structs for the check-in and Play messages bmac writes and reads (ADR-006 decision 1).
//!
//! Field numbers are from Google-Play-API at commit 873b957 (Apache-2.0), `proto/gsf.proto`; subject to ADR-005.
//! Each struct declares only the fields bmac sends or reads. Device ids (`imei`, `macAddr`, `meid`, `serialNumber`,
//! `esn`, `macAddrType`) are left out on purpose, so no code path can send one (ADR-006 decision 7). The only id
//! sent is the android id Google itself assigned at an earlier check-in.
//!
//! Check-in messages carry tokens, so their `Debug` shows no field.

use std::fmt;

pub mod play;

/// `AndroidCheckinRequest`, gsf.proto:8-34.
#[derive(Clone, PartialEq, prost::Message)]
#[prost(skip_debug)]
pub struct AndroidCheckinRequest {
    /// The android id from an earlier check-in.
    #[prost(int64, optional, tag = "2")]
    pub id: Option<i64>,
    #[prost(message, optional, tag = "4")]
    pub checkin: Option<AndroidCheckinProto>,
    #[prost(string, optional, tag = "6")]
    pub locale: Option<String>,
    #[prost(int64, optional, tag = "7")]
    pub logging_id: Option<i64>,
    /// `[<e-mail>]`, then the `ac2dm` service token.
    #[prost(string, repeated, tag = "11")]
    pub account_cookie: Vec<String>,
    #[prost(string, optional, tag = "12")]
    pub time_zone: Option<String>,
    #[prost(fixed64, optional, tag = "13")]
    pub security_token: Option<u64>,
    #[prost(int32, optional, tag = "14")]
    pub version: Option<i32>,
    #[prost(message, optional, tag = "18")]
    pub device_configuration: Option<DeviceConfigurationProto>,
    #[prost(int32, optional, tag = "20")]
    pub fragment: Option<i32>,
    #[prost(int32, optional, tag = "22")]
    pub user_serial_number: Option<i32>,
    #[prost(string, optional, tag = "25")]
    pub device_data_version_info: Option<String>,
}

impl fmt::Debug for AndroidCheckinRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AndroidCheckinRequest(<redacted>)")
    }
}

/// `AndroidCheckinResponse`, gsf.proto:35-47.
#[derive(Clone, PartialEq, prost::Message)]
#[prost(skip_debug)]
pub struct AndroidCheckinResponse {
    #[prost(int64, optional, tag = "3")]
    pub time_msec: Option<i64>,
    #[prost(fixed64, optional, tag = "7")]
    pub android_id: Option<u64>,
    #[prost(fixed64, optional, tag = "8")]
    pub security_token: Option<u64>,
    #[prost(string, optional, tag = "12")]
    pub device_data_version_info: Option<String>,
}

impl fmt::Debug for AndroidCheckinResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AndroidCheckinResponse(<redacted>)")
    }
}

/// `AndroidCheckinProto`, gsf.proto:110-123.
#[derive(Clone, PartialEq, prost::Message)]
pub struct AndroidCheckinProto {
    #[prost(message, optional, tag = "1")]
    pub build: Option<AndroidBuildProto>,
    #[prost(int64, optional, tag = "2")]
    pub last_checkin_msec: Option<i64>,
    #[prost(message, repeated, tag = "3")]
    pub event: Vec<AndroidEventProto>,
    #[prost(string, optional, tag = "8")]
    pub roaming: Option<String>,
    #[prost(int32, optional, tag = "9")]
    pub user_number: Option<i32>,
    #[prost(int32, optional, tag = "14")]
    pub device_type: Option<i32>,
    #[prost(bool, optional, tag = "18")]
    pub voice_capable: Option<bool>,
}

/// `AndroidEventProto`, gsf.proto; field numbers as `docs/upstream/google-play.md` R3 records them.
#[derive(Clone, PartialEq, prost::Message)]
pub struct AndroidEventProto {
    #[prost(string, optional, tag = "1")]
    pub tag: Option<String>,
    #[prost(int64, optional, tag = "3")]
    pub time_msec: Option<i64>,
}

/// `AndroidBuildProto`, gsf.proto:81-102.
#[derive(Clone, PartialEq, prost::Message)]
pub struct AndroidBuildProto {
    /// The build fingerprint.
    #[prost(string, optional, tag = "1")]
    pub id: Option<String>,
    #[prost(string, optional, tag = "2")]
    pub product: Option<String>,
    /// The brand.
    #[prost(string, optional, tag = "3")]
    pub carrier: Option<String>,
    #[prost(string, optional, tag = "5")]
    pub bootloader: Option<String>,
    #[prost(string, optional, tag = "6")]
    pub client: Option<String>,
    #[prost(int64, optional, tag = "7")]
    pub timestamp: Option<i64>,
    #[prost(int32, optional, tag = "8")]
    pub google_services: Option<i32>,
    #[prost(string, optional, tag = "9")]
    pub device: Option<String>,
    #[prost(int32, optional, tag = "10")]
    pub sdk_version: Option<i32>,
    #[prost(string, optional, tag = "11")]
    pub model: Option<String>,
    #[prost(string, optional, tag = "12")]
    pub manufacturer: Option<String>,
    #[prost(string, optional, tag = "13")]
    pub build_product: Option<String>,
    #[prost(bool, optional, tag = "14")]
    pub ota_installed: Option<bool>,
}

/// `DeviceConfigurationProto`, gsf.proto:52-80.
#[derive(Clone, PartialEq, prost::Message)]
pub struct DeviceConfigurationProto {
    #[prost(int32, optional, tag = "1")]
    pub touch_screen: Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub keyboard: Option<i32>,
    #[prost(int32, optional, tag = "3")]
    pub navigation: Option<i32>,
    #[prost(int32, optional, tag = "4")]
    pub screen_layout: Option<i32>,
    #[prost(bool, optional, tag = "5")]
    pub has_hard_keyboard: Option<bool>,
    #[prost(bool, optional, tag = "6")]
    pub has_five_way_navigation: Option<bool>,
    #[prost(int32, optional, tag = "7")]
    pub screen_density: Option<i32>,
    #[prost(int32, optional, tag = "8")]
    pub gl_es_version: Option<i32>,
    #[prost(string, repeated, tag = "9")]
    pub system_shared_library: Vec<String>,
    #[prost(string, repeated, tag = "10")]
    pub system_available_feature: Vec<String>,
    #[prost(string, repeated, tag = "11")]
    pub native_platform: Vec<String>,
    #[prost(int32, optional, tag = "12")]
    pub screen_width: Option<i32>,
    #[prost(int32, optional, tag = "13")]
    pub screen_height: Option<i32>,
    #[prost(string, repeated, tag = "14")]
    pub system_supported_locale: Vec<String>,
    #[prost(int32, optional, tag = "18")]
    pub smallest_screen_width_dp: Option<i32>,
    #[prost(bool, optional, tag = "19")]
    pub low_ram_device: Option<bool>,
    #[prost(int64, optional, tag = "20")]
    pub total_memory_bytes: Option<i64>,
    #[prost(int32, optional, tag = "21")]
    pub max_num_of_cpu_cores: Option<i32>,
    #[prost(message, repeated, tag = "26")]
    pub new_system_available_feature: Vec<FeatureWithGlVersion>,
    #[prost(int32, optional, tag = "27")]
    pub screen_layout2: Option<i32>,
    #[prost(bool, optional, tag = "28")]
    pub keyguard_device_secure: Option<bool>,
}

/// `DeviceConfigurationProto.FeatureWithGLVersion`, gsf.proto:53-56.
#[derive(Clone, PartialEq, prost::Message)]
pub struct FeatureWithGlVersion {
    #[prost(string, optional, tag = "1")]
    pub name: Option<String>,
    #[prost(int32, optional, tag = "2")]
    pub gl_es_version: Option<i32>,
}
