//! Play API messages for device setup and delivery (R4 to R8 in `docs/upstream/google-play.md`).
//!
//! Field numbers are from Google-Play-API at commit 873b957 (Apache-2.0), files named on each struct, except the
//! two `sha256` fields; subject to ADR-005. Messages that carry a token or a download URL show no field in `Debug`.

use std::fmt;

use super::DeviceConfigurationProto;

/// `ResponseWrapper`, play_respone.proto:108-117. Every Play API answer is one.
#[derive(Clone, PartialEq, prost::Message)]
pub struct ResponseWrapper {
    #[prost(message, optional, tag = "1")]
    pub payload: Option<Payload>,
    #[prost(message, optional, tag = "2")]
    pub commands: Option<ServerCommands>,
}

/// `Payload`, play_respone.proto:96-107.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Payload {
    #[prost(message, optional, tag = "6")]
    pub toc_response: Option<TocResponse>,
    #[prost(message, optional, tag = "21")]
    pub delivery_response: Option<DeliveryResponse>,
    #[prost(message, optional, tag = "22")]
    pub accept_tos_response: Option<AcceptTosResponse>,
    #[prost(message, optional, tag = "28")]
    pub upload_device_config_response: Option<UploadDeviceConfigResponse>,
}

/// `ServerCommands`, play_respone.proto:14-19.
#[derive(Clone, PartialEq, prost::Message)]
pub struct ServerCommands {
    /// A text Google wants shown, sent with an error.
    #[prost(string, optional, tag = "2")]
    pub display_error_message: Option<String>,
}

/// `TocResponse`, play_toc.proto:35-57.
#[derive(Clone, PartialEq, prost::Message)]
#[prost(skip_debug)]
pub struct TocResponse {
    #[prost(string, optional, tag = "3")]
    pub tos_content: Option<String>,
    #[prost(string, optional, tag = "6")]
    pub tos_checkbox_text_marketing_emails: Option<String>,
    #[prost(string, optional, tag = "7")]
    pub tos_token: Option<String>,
    #[prost(bool, optional, tag = "11")]
    pub requires_upload_device_config: Option<bool>,
    #[prost(string, optional, tag = "22")]
    pub cookie: Option<String>,
}

impl fmt::Debug for TocResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TocResponse(<redacted>)")
    }
}

/// `UploadDeviceConfigRequest`, play_device_config.proto:28-35. `gcmRegistrationId` [3] is never sent, as
/// upstream sends none, and `accountInfo` [7] is left out with every other device id (ADR-006 decision 7).
#[derive(Clone, PartialEq, prost::Message)]
pub struct UploadDeviceConfigRequest {
    #[prost(message, optional, tag = "1")]
    pub device_configuration: Option<DeviceConfigurationProto>,
    #[prost(message, optional, tag = "4")]
    pub data_service_subscriber: Option<DataServiceSubscriber>,
    #[prost(message, optional, tag = "6")]
    pub short_description: Option<ShortDescription>,
}

/// `DataServiceSubscriber`, play_device_config.proto:13-15. Sent present and empty.
#[derive(Clone, PartialEq, prost::Message)]
pub struct DataServiceSubscriber {}

/// `ShortDescription`, play_device_config.proto:16-24, without `serialHash` [4].
#[derive(Clone, PartialEq, prost::Message)]
pub struct ShortDescription {
    #[prost(string, optional, tag = "2")]
    pub brand: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub fingerprint: Option<String>,
    #[prost(int32, optional, tag = "5")]
    pub user_count: Option<i32>,
    #[prost(string, optional, tag = "6")]
    pub manufacturer: Option<String>,
    #[prost(string, optional, tag = "7")]
    pub security_patch: Option<String>,
}

/// `UploadDeviceConfigResponse`, play_device_config.proto:36-38.
#[derive(Clone, PartialEq, prost::Message)]
#[prost(skip_debug)]
pub struct UploadDeviceConfigResponse {
    #[prost(string, optional, tag = "1")]
    pub upload_device_config_token: Option<String>,
}

impl fmt::Debug for UploadDeviceConfigResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("UploadDeviceConfigResponse(<redacted>)")
    }
}

/// `AcceptTosResponse`, play_respone.proto:93-94. Empty: its presence is the answer.
#[derive(Clone, PartialEq, prost::Message)]
pub struct AcceptTosResponse {}

/// `DeliveryResponse`, play_download.proto:91-94.
#[derive(Clone, PartialEq, prost::Message)]
#[prost(skip_debug)]
pub struct DeliveryResponse {
    #[prost(int32, optional, tag = "1")]
    pub status: Option<i32>,
    #[prost(message, optional, tag = "2")]
    pub app_delivery_data: Option<AndroidAppDeliveryData>,
}

/// `AndroidAppDeliveryData`, play_download.proto:72-90 (lines 73-75, 77, 87). `sha256` [19] is not in that file; it
/// is from gplayapi-go at b768db9 (MIT), gpproto/GooglePlay.proto:24.
#[derive(Clone, PartialEq, prost::Message)]
#[prost(skip_debug)]
pub struct AndroidAppDeliveryData {
    #[prost(int64, optional, tag = "1")]
    pub download_size: Option<i64>,
    #[prost(string, optional, tag = "2")]
    pub signature: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub download_url: Option<String>,
    #[prost(message, repeated, tag = "5")]
    pub download_auth_cookie: Vec<HttpCookie>,
    #[prost(message, repeated, tag = "15")]
    pub split_delivery_data: Vec<SplitDeliveryData>,
    #[prost(string, optional, tag = "19")]
    pub sha256: Option<String>,
}

/// `SplitDeliveryData`, play_download.proto:63-71 (lines 64, 65, 67, 68). `sha256` [9] is from gplayapi-go at
/// b768db9 (MIT), gpproto/GooglePlay.proto:36.
#[derive(Clone, PartialEq, prost::Message)]
#[prost(skip_debug)]
pub struct SplitDeliveryData {
    #[prost(string, optional, tag = "1")]
    pub id: Option<String>,
    #[prost(int64, optional, tag = "2")]
    pub download_size: Option<i64>,
    #[prost(string, optional, tag = "4")]
    pub signature: Option<String>,
    #[prost(string, optional, tag = "5")]
    pub download_url: Option<String>,
    #[prost(string, optional, tag = "9")]
    pub sha256: Option<String>,
}

/// `HttpCookie`, play_common.proto:5-8.
#[derive(Clone, PartialEq, prost::Message)]
#[prost(skip_debug)]
pub struct HttpCookie {
    #[prost(string, optional, tag = "1")]
    pub name: Option<String>,
    #[prost(string, optional, tag = "2")]
    pub value: Option<String>,
}

macro_rules! redacted_debug {
    ($($name:ident),+) => {$(
        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(concat!(stringify!($name), "(<redacted>)"))
            }
        }
    )+};
}

redacted_debug!(
    DeliveryResponse,
    AndroidAppDeliveryData,
    SplitDeliveryData,
    HttpCookie
);
