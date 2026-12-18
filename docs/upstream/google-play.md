# Google Play download protocol, as upstream speaks it

Research for ADR-006 (spike S-6), done 2026-12-17. Every request in ADR-002 steps 2 to 5 is listed with the fields
upstream sends and the fields bmac needs from the answer. Read from source only: no request was made to any Google
endpoint, no account was used and no APK was fetched.

Source keys `[gpa]`, `[ui]`, `[sign]`, `[mb]` are the repos and commits in ADR-002's table; they were re-cloned at those
commits for this spike. Extra keys used here:

| Key | Repo | Commit | Licence (as declared) |
|---|---|---|---|
| gpa | github.com/minecraft-linux/Google-Play-API | `873b957403ec9c8aa4c45a277c985a68ff1176bf` | Apache-2.0 (`LICENSE`); no `NOTICE` file |
| ui | github.com/minecraft-linux/mcpelauncher-ui-qt, branch `ng` | `62fba0d760dcabcf8aa9b54e5539fc8d8fd140a9` | GPL-3.0, read for behaviour only |
| sign | github.com/minecraft-linux/playdl-signin-ui-qt | `e51b73fa93497d8499cc8b77307335da6c5df5a4` | MIT |
| mg | github.com/microg/GmsCore | `e217497deb2a5ef914076a149495b57e41051392` | Apache-2.0 (SPDX header in the file read) |
| agp | gitlab.com/AuroraOSS/gplayapi | `5bca6968a1c955b88a311a3b571296fd12464727` | GPL-3.0, read for behaviour only |
| as | gitlab.com/AuroraOSS/AuroraStore | `425156ec0f96de17a07e97a3fee2735b54cff172` | GPL-3.0, read for behaviour only |
| ggo | github.com/Juby210/gplayapi-go | `b768db9a39c568c5d6951a6719b43b355bd9ec78` | MIT |
| dl | github.com/doug-leith/android-protobuf-decoding | `c869440ae43bf2bd28acf003023e29285db4dfe5` | none found |
| egp | github.com/egirault/googleplay-api | `c463cbe5896ed5a0923ed3a06029376ad229b6eb` | README says "BSD license"; no licence file |

Licence facts are subject to ADR-005. Values marked "from `[gpa]`" are the ones bmac would take from an Apache-2.0 file.

## Flow on the shipped macOS launcher

The macOS app is the `[ui]` Qt launcher, built for x86_64 and run under Rosetta on Apple silicon ([mb]
`.github/workflows/main.yml:707,712`). Its Google Play code is Google-Play-API (`[gpa]`). In order:

1. Sign-in window: Google's page `accounts.google.com/embedded/setup/v2/android?...` sets an `oauth_token` cookie
   ([sign] `src/googleloginwindow.cpp:24,366-368`). S-7 covers the window.
2. Token exchange (R1): `oauth_token` for a long-lived account token ([ui] `googleloginhelper.cpp:97-121`).
3. Check-in (R3), only when no `android_id` is stored ([ui] `googleplayapi.cpp:128-133`); it first fetches an `ac2dm`
   service token (R2).
4. Play API setup, only when `toc_cookie` or `device_config_token` is empty ([ui] `googleplayapi.cpp:136-164`):
   `androidmarket` service token (R2), `userSettings` (R4), `toc` (R5) twice, then if asked `uploadDeviceConfig` (R6),
   `toc` again, and `acceptTos` (R7) with no user step.
5. Delivery (R8) for the package and version code ([ui] `googleapkdownloadtask.cpp:37-42`; licence check:
   `googleplayapi.cpp:176-183`).
6. APK GETs (R9) for the base and each split ([ui] `googleapkdownloadtask.cpp:229-280`).

Google-Play-API's own CLI runs the same steps, but asks `[y/N]` after printing `tosContent` unless `--accept-tos` is
given, and refuses in non-interactive mode without it ([gpa] `src/common.cpp:235-276`).

## Common rules

| Rule | Value | Source |
|---|---|---|
| Form encoding | `key=value` pairs joined with `&`, each key and value percent-encoded by `curl_easy_escape` (everything but `A-Za-z0-9-._~`) | [gpa] `lib/playapi/util/http.cpp:16-32` |
| Form content type | Not set by the code; libcurl's default for `CURLOPT_POSTFIELDS` is `application/x-www-form-urlencoded` | [gpa] `lib/playapi/util/http.cpp:132-135`; curl.se/libcurl/c/CURLOPT_POSTFIELDS.html |
| Timeout | 10 s per API request; none for APK GETs | [gpa] `include/playapi/util/http.h:71`; [ui] `googleapkdownloadtask.cpp:156` |
| Redirects | Not followed for API requests; followed for APK GETs | [gpa] `include/playapi/util/http.h:72`; [ui] `googleapkdownloadtask.cpp:155` |
| `Expect:` | Removed on every POST that has headers | [gpa] `lib/playapi/util/http.cpp:138-139` |
| Status | Auth, check-in and Play API answers are parsed whatever the status; only Play API 401 is special (R2 refresh, then retry, with no retry limit) | [gpa] `lib/playapi/login.cpp:61-79`, `lib/playapi/checkin.cpp:149-155`, `lib/playapi/api.cpp:96-106` |
| Error text | Upstream puts the URL and the response body into exception text | [gpa] `lib/playapi/util/http.cpp:181-184`, `lib/playapi/login.cpp:81-84` |

## R1. Token exchange: `POST https://android.clients.google.com/auth`

Called as `perform_with_access_token(oauth_token, email, true)` with service `ac2dm` and app `com.google.android.gsf`
([ui] `googleloginhelper.cpp:108`; [gpa] `lib/playapi/login.cpp:115-119`).

| Part | Field | Value | Source |
|---|---|---|---|
| Header | `User-Agent` | `GoogleAuth/1.4 (<build.product> <build.id>); gzip`, so `GoogleAuth/1.4 (desktop DSKTOP); gzip` | [gpa] `lib/playapi/login.cpp:15` |
| Header | `app` | `com.google.android.gsf` | [gpa] `lib/playapi/login.cpp:43` |
| Header | `device` | `android_id` in hex, only if the login object knows one. The `[ui]` never sets it, so it is not sent | [gpa] `lib/playapi/login.cpp:34-37`; [ui] has no `set_checkin_data` call on the login (`grep`), only on the Play API (`googleplayapi.cpp:134`) |
| Body | `accountType` | `HOSTED_OR_GOOGLE` | [gpa] `lib/playapi/login.cpp:18` |
| Body | `Token` | the `oauth_token` cookie value | [gpa] `lib/playapi/login.cpp:23` |
| Body | `ACCESS_TOKEN` | `1` | [gpa] `lib/playapi/login.cpp:24-25` |
| Body | `Email` | only when the sign-in window reported one | [gpa] `lib/playapi/login.cpp:26-27` |
| Body | `add_account` | `1`. The constructor sets `is_add_account` from `is_access_token`, so this follows `ACCESS_TOKEN` | [gpa] `lib/playapi/login.cpp:28-29`, `include/playapi/login.h:36-40` |
| Body | `androidId` | as the `device` header: not sent by `[ui]` | [gpa] `lib/playapi/login.cpp:34-35` |
| Body | `has_permission`, `source` | `1`, `android` | [gpa] `lib/playapi/login.cpp:39,41` |
| Body | `service`, `app` | `ac2dm`, `com.google.android.gsf` | [gpa] `lib/playapi/login.cpp:40,42,117` |
| Body | `device_country`, `lang`, `sdk_version` | `us`, `en_US`, `36` (device profile) | [gpa] `lib/playapi/login.cpp:44-46` |
| Body | `client_sig` | `38918a453d07199354f8b19af05ec6562ced5788` (the `google` certificate, the default for every call in this flow) | [gpa] `lib/playapi/login.cpp:47-50`, `include/playapi/login.h:30,38` |
| Body | `system_partition` | `1` | [gpa] `lib/playapi/login.cpp:51` |
| Body | `droidguard_results` | `null`; the comment says the server otherwise answers HTTP 400 `Error=MissingDroidguard` | [gpa] `lib/playapi/login.cpp:52-53` |
| Response | format | `key=value` lines, `\r` stripped | [gpa] `lib/playapi/login.cpp:65-77` |
| Response | `Error` | present means failure; its value is the reason | [gpa] `lib/playapi/login.cpp:78-79` |
| Response | `Auth` | required; the `ac2dm` service token, cached with its expiry | [gpa] `lib/playapi/login.cpp:80-97` |
| Response | `Expires` | seconds; if absent, 1 h for `oauth2:` tokens, else 14 days | [gpa] `lib/playapi/login.cpp:88-96` |
| Response | `Token` | required; the long-lived account token (bmac's Keychain item) | [gpa] `lib/playapi/login.cpp:98-102` |
| Response | `Email` | required; the account e-mail | [gpa] `lib/playapi/login.cpp:103-107` |

## R2. Service token: `POST https://android.clients.google.com/auth`

`fetch_service_auth_cookie` with the account token. Same headers and constant fields as R1, with these differences
([gpa] `lib/playapi/login.cpp:126-134`):

| Part | Field | Value | Source |
|---|---|---|---|
| Body | `Token` | the account token from R1 | [gpa] `lib/playapi/login.cpp:23,133` |
| Body | `ACCESS_TOKEN`, `add_account` | not sent | [gpa] `lib/playapi/login.cpp:24-29,133` |
| Body | `Email`, `check_email` | the account e-mail, `1` | [gpa] `lib/playapi/login.cpp:26-27,30-31` |
| Body | `service`, `app` (and `app` header) | `ac2dm` / `com.google.android.gsf` for check-in; `androidmarket` / `com.android.vending` for the Play API | [gpa] `lib/playapi/checkin.cpp:25`, `lib/playapi/api.cpp:16` |
| Response | `Auth`, `Expires`, `Error` | as R1. `Token` and `Email` are not required here | [gpa] `lib/playapi/login.cpp:78-108` |
| Caching | | Check-in always forces a fresh `ac2dm` token; the Play API reuses a cached `androidmarket` token and forces a new one after a 401 | [gpa] `lib/playapi/checkin.cpp:25`, `lib/playapi/api.cpp:16,24-31,99-103` |

## R3. Check-in: `POST https://android.clients.google.com/checkin`

Body is a gzip-compressed `AndroidCheckinRequest` ([gpa] `proto/gsf.proto:8-34`). Field numbers in brackets.

| Part | Field | Value | Source |
|---|---|---|---|
| Header | `Content-type` | `application/x-protobuffer` (this spelling, unlike the Play API's `x-protobuf`) | [gpa] `lib/playapi/checkin.cpp:136` |
| Header | `Content-encoding` | `gzip`; body compressed with zlib `deflateInit2(..., 31, ...)`, which writes a gzip wrapper | [gpa] `lib/playapi/checkin.cpp:138,147`, `lib/playapi/util/http.cpp:73-97` |
| Header | `Accept-encoding` | `gzip`; libcurl decodes the answer (`CURLOPT_ENCODING gzip,deflate`) | [gpa] `lib/playapi/checkin.cpp:137,139` |
| Header | `User-Agent` | `Dalvik/2.1.0 (Linux; U; Android <version_string>; <model> Build/<build.id>)`, so `Dalvik/2.1.0 (Linux; U; Android 6.0.1; DIY_D001 Build/DSKTOP)` | [gpa] `lib/playapi/checkin.cpp:141-143` |
| Body | `version` [14], `fragment` [20] | `3`, `0` | [gpa] `lib/playapi/checkin.cpp:46-47` |
| Body | `checkin` [4] `.deviceType` [14] | profile `type` as int: tablet = `3` | [gpa] `lib/playapi/checkin.cpp:49`, `include/playapi/device_info.h:13-15,48` |
| Body | first check-in: `checkin.lastCheckinMsec` [2], `checkin.event` [3] | `0`; one event `tag` [1] `event_log_start`, `timeMsec` [3] = now minus a random 30 s to 5 min | [gpa] `lib/playapi/checkin.cpp:50-55` |
| Body | later check-in: `lastCheckinMsec`, `securityToken` [13], `deviceDataVersionInfo` [25], `id` [2] | stored `time`, `security_token`, `device_data_version_info`, `android_id` | [gpa] `lib/playapi/checkin.cpp:56-64` |
| Body | `digest` [3] | only if `gservices_digest` is set; empty in the profile, so not sent | [gpa] `lib/playapi/checkin.cpp:61-62`, `include/playapi/device_info.h:104` |
| Body | `checkin.build` [1] | `id` [1] fingerprint, `product` [2], `carrier` [3] (= brand), `radio` [4] (empty, skipped), `bootloader` [5], `device` [9], `model` [11], `manufacturer` [12], `buildProduct` [13], `timestamp` [7], `sdkVersion` [10], `otaInstalled` [14], `client` [6], `googleServices` [8], `googlePackage` [15] (none), `securityPatch` [19] (empty, skipped) | [gpa] `lib/playapi/checkin.cpp:66-98`, `proto/gsf.proto:81-102` |
| Body | `deviceConfiguration` [18] | `DeviceConfigurationProto` from the profile, with `glEsVersion` on every feature entry (see "Device profile") | [gpa] `lib/playapi/checkin.cpp:100`, `lib/playapi/device_info.cpp:314-348` |
| Body | `checkin.voiceCapable` [18] | `false` | [gpa] `lib/playapi/checkin.cpp:101` |
| Body | `locale` [6], `timeZone` [12] | `en_US`, `America/New_York` | [gpa] `lib/playapi/checkin.cpp:103-104` |
| Body | `loggingId` [7] | `random_logging_id`. Only `generate_fields()` fills it; `[ui]` never calls that, so it sends `0` | [gpa] `lib/playapi/checkin.cpp:105`, `lib/playapi/device_info.cpp:309-311`; [ui] has no `generate_fields` call (`grep`) |
| Body | `checkin.roaming` [8], `cellOperator` [6], `userNumber` [9], `userSerialNumber` [22] | `WIFI::`; operators empty (skipped); `0`; `0` | [gpa] `lib/playapi/checkin.cpp:107-114` |
| Body | `macAddrType` [19], `macAddr` [9], `meid` [10], `serialNumber` [16] | Sent only when generated. `[ui]` never generates them, so it sends none. The `[gpa]` CLI does (`generate_fields()`: random locally-administered MAC as 12 hex digits with type `wifi`) | [gpa] `lib/playapi/checkin.cpp:116-123`, `lib/playapi/device_info.cpp:262-312`, `src/common.cpp:193`; [ui] `googleloginhelper.cpp:137-138` (profile reset to defaults) |
| Body | `accountCookie` [11] | two strings per account: `[<email>]`, then the `ac2dm` `Auth` token from R2 | [gpa] `lib/playapi/checkin.cpp:24-33,126-133` |
| Response | `AndroidCheckinResponse` | protobuf (`proto/gsf.proto:35-47`) | [gpa] `lib/playapi/checkin.cpp:153-155` |
| Response | `timeMsec` [3] | stored as `time` | [gpa] `lib/playapi/checkin.cpp:160` |
| Response | `androidId` [7] (`fixed64`) | stored; sent as lowercase hex without leading zeros | [gpa] `lib/playapi/checkin.cpp:14-18,161` |
| Response | `securityToken` [8] (`fixed64`) | stored | [gpa] `lib/playapi/checkin.cpp:162` |
| Response | `deviceDataVersionInfo` [12] | stored; becomes `X-DFE-Device-Checkin-Consistency-Token` | [gpa] `lib/playapi/checkin.cpp:163`, `lib/playapi/api.cpp:80-81` |

`[ui]` checks in once per account and ABI list and never again ([ui] `googleplayapi.cpp:42-52,128-133`).

## Play API requests (R4 to R8)

Base URL `https://android.clients.google.com/fdfe/` ([gpa] `include/playapi/api.h:58`). The answer to every request is
a `ResponseWrapper` ([gpa] `proto/play_respone.proto:108-117`).

### Headers on every Play API request

| Header | Value | Source |
|---|---|---|
| `User-Agent` | `Android-Finsky/<vending_version_string> (api=3,versionCode=<vending_version>,sdk=<sdk>,device=<build.device>,hardware=<build.product>,product=<build.build_product>,platformVersionRelease=<version_string>,buildId=<build.id>,isWideScreen=<0/1>,supportedAbis=<native platforms joined by ;>)`. With the profile below: `Android-Finsky/45.8.21-31 [0] [PR] 747433787 (api=3,versionCode=84582130,sdk=36,device=D001,hardware=desktop,product=desktop,platformVersionRelease=6.0.1,buildId=DSKTOP,isWideScreen=0,supportedAbis=arm64-v8a)` | [gpa] `lib/playapi/api.cpp:38-59` |
| `Authorization` | `GoogleLogin auth=<androidmarket Auth>` | [gpa] `lib/playapi/api.cpp:66` |
| `Accept-Language` | locale with `_` turned into `-`: `en-US` | [gpa] `lib/playapi/api.cpp:69-71` |
| `X-DFE-Device-Id` | `android_id` in hex, when known | [gpa] `lib/playapi/api.cpp:72-73` |
| `X-DFE-Content-Filters` | empty value. libcurl does not send a header with nothing after the colon (checked locally: curl 8.7.1 against a listener on 127.0.0.1 sent `X-Other: v` but not `X-DFE-Content-Filters: `), so in practice it is absent | [gpa] `lib/playapi/api.cpp:74-75`; curl.se/libcurl/c/CURLOPT_HTTPHEADER.html |
| `X-DFE-Network-Type` | `4` | [gpa] `lib/playapi/api.cpp:76-77` |
| `X-DFE-Request-Params` | `timeoutMs=2500` | [gpa] `lib/playapi/api.cpp:78` |
| `X-DFE-Client-Id` | `am-android-google` | [gpa] `lib/playapi/api.cpp:79` |
| `X-DFE-Device-Checkin-Consistency-Token` | `deviceDataVersionInfo` from R3, when not empty | [gpa] `lib/playapi/api.cpp:80-81`, `include/playapi/api.h:25` |
| `X-DFE-Device-Config-Token` | from R6, when not empty; only on `toc`, `uploadDeviceConfig` (and `bulkDetails`) | [gpa] `lib/playapi/api.cpp:82-83,137,145`, `include/playapi/api.h:29` |
| `X-DFE-Cookie` | `toc_cookie` from R5, when not empty | [gpa] `lib/playapi/api.cpp:84-85`, `include/playapi/api.h:28` |
| `X-DFE-Encoded-Targets` | base64 (standard alphabet, padded) of `EncodedTargets{version=1, supportedTarget, otherTarget}` with delta-coded experiment ids. Always this header, never `X-DFE-Supported-Targets`, because experiment `12610177` is in the static list. With no targets known yet the value is `CAE=` (bytes `08 01`) | [gpa] `lib/playapi/experiments.cpp:10,39-57`, `include/playapi/experiments.h:15`, `lib/playapi/util/base64.cpp:7`, `proto/play_common.proto:223-227` |
| `Content-Type` | `application/x-protobuf`, only on `uploadDeviceConfig` | [gpa] `lib/playapi/api.cpp:67-68,144` |

Targets from any answer's `targets` [6] replace the known lists ([gpa] `lib/playapi/api.cpp:110-113`); `[ui]` stores
them as `experiments` ([ui] `googleplayapi.cpp:81,92`).

Response fields bmac reads on every answer: `payload` [1]; `commands` [2] `.displayErrorMessage` [2], a text Google
may send with an error ([gpa] `proto/play_respone.proto:14-19,108-110`). Upstream ignores `commands`.

### R4. `GET userSettings`

| Part | Field | Value | Source |
|---|---|---|---|
| Request | path, options | `userSettings`, default options | [gpa] `lib/playapi/api.cpp:131-133` |
| Response | none read | upstream calls it before the first `toc` and discards the answer | [ui] `googleplayapi.cpp:144`; [gpa] `src/common.cpp:236` |

### R5. `GET toc`

| Part | Field | Value | Source |
|---|---|---|---|
| Request | path, options | `toc`; sends `X-DFE-Device-Config-Token` and `X-DFE-Cookie` | [gpa] `lib/playapi/api.cpp:135-140` |
| Response | `payload.tocResponse` [6] | `TocResponse` | [gpa] `proto/play_respone.proto:99`, `proto/play_toc.proto:35-57` |
| Response | `cookie` [22] | stored as `toc_cookie` | [gpa] `proto/play_toc.proto:56`; [ui] `googleplayapi.cpp:146-147,156` |
| Response | `requiresUploadDeviceConfig` [11] | `true` means run R6, then `toc` again | [gpa] `proto/play_toc.proto:46`; [ui] `googleplayapi.cpp:149-156` |
| Response | `tosContent` [3] | terms text Google wants accepted (shown to the user by the `[gpa]` CLI) | [gpa] `proto/play_toc.proto:38`, `src/common.cpp:249-252` |
| Response | `tosToken` [7] | passed to R7 | [gpa] `proto/play_toc.proto:42`, `src/common.cpp:270` |
| Response | `tosCheckboxTextMarketingEmails` [6] | text for the optional marketing e-mail opt-in | [gpa] `proto/play_toc.proto:41`, `src/common.cpp:265-268` |

`[ui]` calls `toc` once, stores the cookie, calls it again to read `requiresUploadDeviceConfig`, and only on that
branch looks at the terms ([ui] `googleplayapi.cpp:145-163`).

FINDING (T-023, 2026-12-18, first run against the real Google): after a successful `acceptTos`, `toc` keeps sending
`tosContent` and `tosToken` in every answer, with the same terms text. So terms in a `toc` answer do not mean they are
still unaccepted. Upstream `[ui]` never meets this: it reads the terms only on the setup branch above and runs setup
only while `toc_cookie` or `device_config_token` is empty (flow step 4). bmac keeps a SHA-256 of the raw `tosContent`
the user accepted (`accepted_terms`, T-027) and treats those exact terms as accepted; any other terms are shown to the
user again.

### R6. `POST uploadDeviceConfig`

| Part | Field | Value | Source |
|---|---|---|---|
| Request | headers | `Content-Type: application/x-protobuf`; sends `X-DFE-Device-Config-Token` | [gpa] `lib/playapi/api.cpp:142-145` |
| Body | `deviceConfiguration` [1] | profile `DeviceConfigurationProto`, `glEsVersion` only on features that have one (none do) | [gpa] `lib/playapi/api.cpp:148-149`, `lib/playapi/device_info.cpp:340-345`, `proto/play_device_config.proto:29` |
| Body | `gcmRegistrationId` [3] | not sent (empty) | [gpa] `lib/playapi/api.cpp:150-151` |
| Body | `shortDescription` [6] | `brand` [2] `diy`, `manufacturer` [6] `diy`, `fingerprint` [3], `userCount` [5] `1`, `securityPatch` [7] empty string (set, so present) | [gpa] `lib/playapi/api.cpp:152-156`, `proto/play_device_config.proto:16-24` |
| Body | `dataServiceSubscriber` [4] | present and empty | [gpa] `lib/playapi/api.cpp:157` |
| Response | `payload.uploadDeviceConfigResponse` [28] `.uploadDeviceConfigToken` [1] | stored as `device_config_token` | [gpa] `proto/play_respone.proto:104`, `proto/play_device_config.proto:36-38`; [ui] `googleplayapi.cpp:150-151` |

### R7. `POST acceptTos`

| Part | Field | Value | Source |
|---|---|---|---|
| Request | headers | default options (no `Content-Type` set by the code; libcurl sends the form type) | [gpa] `lib/playapi/api.cpp:164-169` |
| Body | `toscme` | `true` or `false`: marketing e-mails. `[ui]` always sends `false` | [gpa] `lib/playapi/api.cpp:166`; [ui] `googleplayapi.cpp:158` |
| Body | `tost` | `tosToken` from R5 | [gpa] `lib/playapi/api.cpp:167` |
| Response | `payload.acceptTosResponse` [22] | must be present (empty message) | [gpa] `proto/play_respone.proto:93-94,103`; [ui] `googleplayapi.cpp:159-160` |

FLAG: `[ui]` calls this with no user step ([ui] `googleplayapi.cpp:157-158`). The `[gpa]` CLI shows `tosContent` and
asks first ([gpa] `src/common.cpp:249-271`). bmac follows the CLI (ADR-002 decision, T-014).

### R8. `GET delivery`

Query string built as a form ([gpa] `lib/playapi/api.cpp:195-220`), called as `delivery(package, versionCode, "")`
([ui] `googleapkdownloadtask.cpp:37`).

| Part | Field | Value | Source |
|---|---|---|---|
| Query | `doc` | package, `com.mojang.minecraftpe` | [gpa] `lib/playapi/api.cpp:200` |
| Query | `ot` | `1` | [gpa] `lib/playapi/api.cpp:201` |
| Query | `st` | library token; empty in `[ui]`, so not sent | [gpa] `lib/playapi/api.cpp:202-203` |
| Query | `vc` | version code | [gpa] `lib/playapi/api.cpp:204-205` |
| Query | `bvc`, `pf`, `shh`, `ch`, `dtok` | not sent (defaults) | [gpa] `lib/playapi/api.cpp:206-218`, `include/playapi/api.h:91-95` |
| Query | `fdcf` | sent twice: `fdcf=1&fdcf=2` | [gpa] `lib/playapi/api.cpp:215-216` |
| Response | `payload.deliveryResponse` [21] | `DeliveryResponse` | [gpa] `proto/play_respone.proto:102`, `proto/play_download.proto:91-94` |
| Response | `status` [1] | not read upstream. Named values: `1` SUCCESS, `2` NOT_SUPPORTED, `3` NOT_PURCHASED, `7` APP_REMOVED, `9` APP_NOT_SUPPORTED | [gpa] `proto/play_download.proto:92`; [mg] `vending-app/src/main/proto/DeliveryResponse.proto:14-20` |
| Response | `appDeliveryData` [2] `.downloadUrl` [3] | base APK URL. Empty or missing means "not offered": no licence, or that version is not served to this account ([ui] error text) | [gpa] `proto/play_download.proto:75`; [ui] `googleapkdownloadtask.cpp:38-42`, `googleplayapi.cpp:176-183` |
| Response | `.downloadSize` [1] | base APK size in bytes | [gpa] `proto/play_download.proto:73`; [ui] `googleapkdownloadtask.cpp:95,140` |
| Response | `.signature` [2] | see "What `signature` is" | [gpa] `proto/play_download.proto:74` |
| Response | `.downloadAuthCookie` [5] | repeated `HttpCookie{name [1], value [2]}`; upstream uses entry 0 for every file | [gpa] `proto/play_download.proto:77`, `proto/play_common.proto:5-8`; [ui] `googleapkdownloadtask.cpp:245,274-277` |
| Response | `.gzippedDownloadUrl` [13], `.gzippedDownloadSize` [14] | gzip-wrapped alternative; the libcurl path prefers it and inflates while writing, the Qt-network path and the dry run use `downloadUrl`. macOS builds use the libcurl path: `GOOGLEPLAYDOWNLOADER_USEQT` is not defined anywhere in [ui] `CMakeLists.txt` |  [gpa] `proto/play_download.proto:85-86`; [ui] `googleapkdownloadtask.cpp:92,135-149,162-175,234,238` |
| Response | `.splitDeliveryData` [15] | repeated `SplitDeliveryData`: `id` [1], `downloadSize` [2], `gzippedDownloadSize` [3], `signature` [4], `downloadUrl` [5], `gzippedDownloadUrl` [6] | [gpa] `proto/play_download.proto:63-71,87`; [ui] `googleapkdownloadtask.cpp:276-278` |
| Response | `.sha256` [19] (base), split `.sha256` [9] | absent from `[gpa]`'s proto (its `AndroidAppDeliveryData` stops at field 17 and `SplitDeliveryData` at 7, `proto/play_download.proto:63-90`), so a `[gpa]`-based client never sees them. Named in [ggo] `GooglePlay.proto:24,36` (MIT) and, for splits, [mg] `vending-app/src/main/proto/DeliveryResponse.proto:50` (Apache-2.0) | see "What `signature` is" |

## R9. APK download: `GET <downloadUrl>`

| Part | Field | Value | Source |
|---|---|---|---|
| Header | `Accept-Encoding` | `identity` | [ui] `googleapkdownloadtask.cpp:150`; [gpa] `src/gplaydl.cpp:102` |
| Header | `Cookie` | `<downloadAuthCookie[0].name>=<value>` | [ui] `googleapkdownloadtask.cpp:151`; [gpa] `src/gplaydl.cpp:103` |
| Header | `User-Agent` | `AndroidDownloadManager/<version_string> (Linux; U; Android <version_string>; <model> Build/<build.id>)`, so `AndroidDownloadManager/6.0.1 (Linux; U; Android 6.0.1; DIY_D001 Build/DSKTOP)` | [ui] `googleapkdownloadtask.cpp:152-154`; [gpa] `src/gplaydl.cpp:104-105` |
| Redirects | followed | libcurl sends custom `Cookie` headers only to the host of the first URL (curl.se/docs/CVE-2022-27776.html) | [ui] `googleapkdownloadtask.cpp:155` |
| Response | status | must be 200 | [ui] `googleapkdownloadtask.cpp:196-206` |
| Checks | none | no size or hash comparison; size is used for progress only | [ui] `googleapkdownloadtask.cpp:139-147,182-207` |

## What `signature` is

`AndroidAppDeliveryData.signature` [2] and `SplitDeliveryData.signature` [4] are strings ([gpa]
`proto/play_download.proto:67,74`). `[gpa]` and `[ui]` never read them (`grep -i "signature\|sha"` over `lib/`, `src/`
and the `[ui]` sources finds only the settings cipher). Other sources:

| Source | What it says | Licence |
|---|---|---|
| [mg] `vending-app/src/main/proto/DeliveryResponse.proto:44,50` | split field 4 is `sha1`, field 9 is `sha256`. The base message there does not name field 2 | Apache-2.0 |
| [ggo] `gpproto/GooglePlay.proto:7,24,31,36` | base field 2 `sha1`, base field 19 `sha256`; split field 4 `sha1`, split field 9 `sha256` | MIT |
| [agp] `lib/src/main/proto/v1/GooglePlay.proto:14,31,47,52` | same names and numbers as [ggo] | GPL-3.0 |
| [agp] `lib/src/main/kotlin/com/aurora/gplayapi/internal/CertificateHashes.kt:9`, `internal/GzipBase64.kt:11-17,66-86`, `mapping/DeliveryMapper.kt:125-126,193-194` | the strings are base64 of the raw digest; the decoder accepts the URL-safe and the standard alphabet, with or without padding, and the result is turned into lowercase hex | GPL-3.0 |
| [agp] `lib/src/test/kotlin/com/aurora/gplayapi/mapping/DeliveryMapperTest.kt:43-63` | test: base64 of bytes `AB CD` maps to `abcd` | GPL-3.0 |
| [as] `app/src/main/java/com/aurora/store/data/work/DownloadWorker.kt:1037-1072` | Aurora Store checks each downloaded file: SHA-256 when Play sent one, else SHA-1, compared as lowercase hex | GPL-3.0 |
| [dl] `finsky_protobuf/android_app_delivery.proto:19,40`, [egp] (origin of `[gpa]`'s `gsf.proto`, see `proto/gsf.proto:3-5`) | name the fields `signature` with no meaning given | none / BSD per README |

No source says the field is a cryptographic signature (for example of the APK signing certificate). The sources that
give a meaning agree it is a base64 file digest. None states which base64 alphabet Play uses, or whether the digest is
of the plain or the gzipped file; Aurora Store checks the file it fetched from `downloadUrl`.

## Device profile upstream presents on Apple silicon

`[ui]` resets the profile to Google-Play-API's defaults before every use ([ui] `googleloginhelper.cpp:137-138`) and,
with default settings, changes two things (ChromeOS mode, "show unsupported" and a single-arch build change the
feature, library or ABI lists, `googleloginhelper.cpp:139-160`): `native_platforms` and `build_sdk_version` (already 36) ([ui] `googleloginhelper.cpp:151-161`).
The macOS UI runs translated, and then lists only `arm64-v8a` as compatible ([ui] `supportedandroidabis.cpp:52-59`,
`CMakeLists.txt:29,83-84`; [mb] `.github/workflows/main.yml:707,712`). So every value below except `nativePlatform`
is from `[gpa]` (Apache-2.0). The `[gpa]` default for `native_platforms` is `x86`, `armeabi-x7a` (sic), `armeabi`
([gpa] `include/playapi/device_info.h:80`), which would get no arm64 libraries.

| Field (proto number) | Value | Source |
|---|---|---|
| device type (checkin [14]) | tablet = 3 | [gpa] `include/playapi/device_info.h:13-15,48` |
| build fingerprint | `diy/desktop/desktop:6.0/DSKTOP/desktop:user/release-keys` | [gpa] `include/playapi/device_info.h:49` |
| build id, product, brand, bootloader, client | `DSKTOP`, `desktop`, `diy`, `unknown`, `android-google` | [gpa] `include/playapi/device_info.h:50-55` |
| build timestamp, Google services version | `1480546800`, `251333035` | [gpa] `include/playapi/device_info.h:56-57` |
| Play Store (vending) version, version string | `84582130`, `45.8.21-31 [0] [PR] 747433787` | [gpa] `include/playapi/device_info.h:58-59` |
| build device, SDK, version string, model, manufacturer, build product | `D001`, `36`, `6.0.1`, `DIY_D001`, `diy`, `desktop` | [gpa] `include/playapi/device_info.h:60-65` |
| OTA installed, Google packages, security patch | `false`, none, empty | [gpa] `include/playapi/device_info.h:66-68` |
| `touchScreen` [1], `keyboard` [2], `navigation` [3], `screenLayout` [4] | finger = 3, qwerty = 2, nonav = 1, xlarge = 4 | [gpa] `include/playapi/device_info.h:19-38,70-73` |
| `hasHardKeyboard` [5], `hasFiveWayNavigation` [6] | `false`, `false` | [gpa] `include/playapi/device_info.h:74-75` |
| `screenDensity` [7] | `420` | [gpa] `include/playapi/device_info.h:76` |
| `glEsVersion` [8] | `0x30002` (196610, OpenGL ES 3.2) | [gpa] `include/playapi/device_info.h:77` |
| `systemSharedLibrary` [9] | 46 names (Pixel-style list) | [gpa] `include/playapi/device_info.h:78` |
| `systemAvailableFeature` [10] and `newSystemAvailableFeature` [26] | 150 feature names, each with GL ES version 0 (includes `android.hardware.opengles.aep`, `android.hardware.touchscreen`, `android.hardware.screen.landscape`) | [gpa] `lib/playapi/device_info.cpp:139-143,326-327,340-345` |
| `nativePlatform` [11] | `arm64-v8a` (only) | [ui] `googleloginhelper.cpp:151-160`, `supportedandroidabis.cpp:52-59`; overrides [gpa] `include/playapi/device_info.h:80` |
| `screenWidth` [12], `screenHeight` [13], `smallestScreenWidthDp` [18] | `1080`, `2424`, `1080` | [gpa] `include/playapi/device_info.h:81-82,85` |
| `systemSupportedLocale` [14] | 139 locale names | [gpa] `include/playapi/device_info.h:83` |
| `glExtension` [15] | none | [gpa] `include/playapi/device_info.h:84` |
| `lowRamDevice` [19], `totalMemoryBytes` [20], `maxNumOfCpuCores` [21] | `false`, `4093796352`, `4` | [gpa] `include/playapi/device_info.h:86-88` |
| `screenLayout2` [27], `keyguardDeviceSecure` [28] | `2`, `false` | [gpa] `lib/playapi/device_info.cpp:346-347`, `include/playapi/device_info.h:93` |
| voice capable, wide screen, OTA certs | `false`, `false`, none | [gpa] `include/playapi/device_info.h:89-91` |
| country, locale, time zone | `us`, `en_US`, `America/New_York` | [gpa] `include/playapi/device_info.h:94-96` |
| roaming, operators, user number, user serial | `WIFI::`, empty, `0`, `0` | [gpa] `include/playapi/device_info.h:98-102` |
| MAC type / MAC, MEID, serial | `wifi` / generate; MEID and serial not generated by default. Not sent by `[ui]` (see R3) | [gpa] `include/playapi/device_info.h:106-114` |

Provenance of `[gpa]`'s check-in messages: `proto/gsf.proto:3-5` says it was generated with [egp]'s `androproto.py`,
then edited, with microG's `checkin.proto` as a reference.

## What upstream stores

ADR-002 step 7 lists the stores. Two corrections from this reading:

- ADR-002 step 3 says the UI "generates a MAC address, MEID and serial number once and stores them". At `[ui]` `62fba0d`
  it stores the `generated_*` fields ([ui] `googleloginhelper.cpp:69-74`) but never calls `generate_fields()`, and
  `updateDevice()` resets the profile after loading them ([ui] `googleloginhelper.cpp:55-57,137-138`). The values
  stored and sent are empty, and `loggingId` is 0. It also reads `random_logging_id` from the `generated_serial_number`
  key ([ui] `googleloginhelper.cpp:65`). Only the `[gpa]` CLI generates ids ([gpa] `src/common.cpp:190-195`).
- `[ui]` saves `toc_cookie`, `device_config_token` and `experiments` only on the branch that accepts the terms
  ([ui] `googleplayapi.cpp:157-162`), so on every other branch it repeats R4 and R5 at each start.

## Differences that matter to a Rust client

- ureq 3.6 drops the `Cookie` header on every redirect, same host or not, and drops `Authorization` unless configured
  (`ureq-proto-0.7.2/src/client/redirect.rs:76-90`). libcurl keeps custom headers for the same host. If an APK URL
  redirects within its host and needs the cookie, ureq's automatic redirects would lose it.
- ureq returns an error for any non-2xx status by default, and bmac's `HttpError::Status` carries no body
  (`crates/launcher-core/src/http.rs` on main). The auth endpoint reports `Error=...` in the body of a 4xx answer
  ([gpa] `lib/playapi/login.cpp:52,78-79`), and Play API errors may carry `commands.displayErrorMessage`.
- ureq's default `gzip` feature already decodes `Content-Encoding: gzip` answers and is in bmac's tree through ureq
  (`ureq-3.6.0/Cargo.toml` `[features]`: `default = ["rustls", "gzip"]`, `gzip = ["dep:flate2"]`). The gzip request
  body for R3 is built by the caller.
- ureq reads `ALL_PROXY`, `HTTPS_PROXY`, `HTTP_PROXY` (and lower case) and `NO_PROXY` from the environment by default
  (`ureq-3.6.0/src/proxy.rs:232-249`, `src/config.rs:1073`). It does not read the macOS system proxy settings.
- `webpki-roots` 1.0.12 (CDLA-Permissive-2.0) contains GTS Root R1, R3 and R4
  (`webpki-roots-1.0.12/src/lib.rs:856,882,3535`).
