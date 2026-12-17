// Field numbers and user agents from Google-Play-API (github.com/minecraft-linux/Google-Play-API) at commit
// 873b957, Apache-2.0; subject to ADR-005.

use std::collections::{BTreeSet, HashSet};

use prost::Message;

use super::*;

/// The top-level field numbers bmac's profile puts in a check-in request: `checkin`, `locale`, `loggingId`,
/// `timeZone`, `version`, `deviceConfiguration`, `fragment`, `userSerialNumber`. Anything else, an id above all,
/// must fail the test.
const CHECKIN_FIELDS: [u32; 8] = [4, 6, 7, 12, 14, 18, 20, 22];

fn varint(bytes: &mut &[u8]) -> u64 {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = bytes.split_first().expect("varint cut short");
        *bytes = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            break;
        }
    }
    value
}

/// The field numbers at the top level of a protobuf message, read from the wire without prost.
fn top_level_fields(mut bytes: &[u8]) -> BTreeSet<u32> {
    let mut fields = BTreeSet::new();
    while !bytes.is_empty() {
        let key = varint(&mut bytes);
        fields.insert((key >> 3) as u32);
        let skip = match key & 7 {
            0 => {
                varint(&mut bytes);
                0
            }
            1 => 8,
            2 => varint(&mut bytes) as usize,
            5 => 4,
            other => panic!("unexpected wire type {other}"),
        };
        bytes = &bytes[skip..];
    }
    fields
}

/// The two fields of `DeviceConfigurationProto` Play needs for arm64 libraries, by gsf.proto's numbers rather than
/// [`DeviceConfigurationProto`]'s, so a wrong tag there fails.
#[derive(Clone, PartialEq, prost::Message)]
struct Arm64Fields {
    #[prost(int32, optional, tag = "8")]
    gl_es_version: Option<i32>,
    #[prost(string, repeated, tag = "11")]
    native_platform: Vec<String>,
}

#[test]
fn device_configuration_decodes_with_arm64_and_gles_3_2() {
    let bytes = device_configuration(ConfigFor::Checkin).encode_to_vec();
    let wire = Arm64Fields::decode(bytes.as_slice()).unwrap();
    assert_eq!(wire.native_platform, ["arm64-v8a"]);
    assert_eq!(wire.gl_es_version, Some(0x30002));

    let config = DeviceConfigurationProto::decode(bytes.as_slice()).unwrap();
    assert_eq!(config.touch_screen, Some(3));
    assert_eq!(config.screen_density, Some(420));
    assert_eq!(
        (config.screen_width, config.screen_height),
        (Some(1080), Some(2424))
    );
    assert_eq!(config.system_shared_library.len(), 46);
    assert_eq!(config.system_available_feature.len(), 150);
    assert_eq!(config.system_supported_locale.len(), 139);
    assert_eq!(config.new_system_available_feature.len(), 150);
    assert!(
        config
            .system_available_feature
            .iter()
            .any(|f| f == "android.hardware.opengles.aep")
    );
    assert!(
        config
            .new_system_available_feature
            .iter()
            .all(|f| f.gl_es_version == Some(0)),
        "check-in sends GL ES version 0 on every feature"
    );
}

#[test]
fn upload_config_sends_no_gles_version_per_feature() {
    let config = device_configuration(ConfigFor::UploadDeviceConfig);
    assert_eq!(config.new_system_available_feature.len(), 150);
    assert!(
        config
            .new_system_available_feature
            .iter()
            .all(|f| f.gl_es_version.is_none())
    );
    assert_eq!(config.native_platform, ["arm64-v8a"]);
}

#[test]
fn lists_have_no_duplicates() {
    for list in [
        &lists::SHARED_LIBRARIES[..],
        &lists::FEATURES[..],
        &lists::LOCALES[..],
    ] {
        assert_eq!(list.iter().collect::<HashSet<_>>().len(), list.len());
    }
}

#[test]
fn checkin_request_sends_no_device_ids() {
    let bytes = checkin_request().encode_to_vec();
    assert_eq!(top_level_fields(&bytes), BTreeSet::from(CHECKIN_FIELDS));

    let request = AndroidCheckinRequest::decode(bytes.as_slice()).unwrap();
    assert_eq!(request.logging_id, Some(0));
    assert_eq!(request.locale.as_deref(), Some("en_US"));
    assert_eq!(request.time_zone.as_deref(), Some("America/New_York"));
    assert_eq!(request.user_serial_number, Some(0));
    assert_eq!((request.version, request.fragment), (Some(3), Some(0)));
    let config = request.device_configuration.unwrap();
    assert_eq!(config.native_platform, ["arm64-v8a"]);
    let checkin = request.checkin.unwrap();
    assert_eq!(checkin.device_type, Some(3));
    assert_eq!(checkin.roaming.as_deref(), Some("WIFI::"));
    assert_eq!(checkin.voice_capable, Some(false));
    let build = checkin.build.unwrap();
    assert_eq!(
        build.id.as_deref(),
        Some("diy/desktop/desktop:6.0/DSKTOP/desktop:user/release-keys")
    );
    assert_eq!(build.sdk_version, Some(36));
    assert_eq!(build.model.as_deref(), Some("DIY_D001"));
    assert_eq!(build.timestamp, Some(1_480_546_800));
}

#[test]
fn field_check_catches_an_android_id() {
    let mut bytes = checkin_request().encode_to_vec();
    // Field 2 (`id`), varint 42.
    bytes.extend_from_slice(&[0x10, 42]);
    let fields = top_level_fields(&bytes);
    assert!(fields.contains(&2));
    assert_ne!(fields, BTreeSet::from(CHECKIN_FIELDS));
}

#[test]
fn truncated_request_is_an_error() {
    let bytes = checkin_request().encode_to_vec();
    // prost writes fields in tag order, so these bytes end inside the `checkin` message (field 4).
    assert!(AndroidCheckinRequest::decode(&bytes[..10]).is_err());
}

#[test]
fn finsky_user_agent_matches_adr_006() {
    assert_eq!(
        finsky_user_agent(),
        "Android-Finsky/45.8.21-31 [0] [PR] 747433787 (api=3,versionCode=84582130,sdk=36,device=D001,\
         hardware=desktop,product=desktop,platformVersionRelease=6.0.1,buildId=DSKTOP,isWideScreen=0,\
         supportedAbis=arm64-v8a)"
    );
}

#[test]
fn checkin_user_agent_matches_adr_006() {
    assert_eq!(
        checkin_user_agent(),
        "Dalvik/2.1.0 (Linux; U; Android 6.0.1; DIY_D001 Build/DSKTOP)"
    );
}
