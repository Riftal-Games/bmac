import { crc32 } from "node:zlib";

/** The package of the game, the only app an APK import asks Google Play about. */
export const GAME = "com.mojang.minecraftpe";

const u16 = (...values: number[]) => {
  const bytes = Buffer.alloc(values.length * 2);
  values.forEach((value, index) => bytes.writeUInt16LE(value, index * 2));
  return bytes;
};
const u32 = (...values: number[]) => {
  const bytes = Buffer.alloc(values.length * 4);
  values.forEach((value, index) => bytes.writeUInt32LE(value >>> 0, index * 4));
  return bytes;
};

export type ManifestFields = {
  package: string;
  versionCode: number;
  /** A base APK names its version. */
  versionName?: string;
  /** A split APK names itself. */
  split?: string;
};

/**
 * A binary AndroidManifest.xml with a `manifest` element alone, holding `fields`, in the chunk layout of
 * launcher-core's test fixtures (apk/fixture.rs).
 */
export function binaryManifest(fields: ManifestFields): Buffer {
  const chunk = (type: number, header: Buffer, body: Buffer) =>
    Buffer.concat([u16(type, 8 + header.length), u32(8 + header.length + body.length), header, body]);
  const node = (type: number, body: Buffer) => chunk(type, u32(1, 0xffffffff), body);

  const { versionName, split } = fields;
  // The names that have resource ids come first, to line up with the resource map.
  const ids = [0x0101021b, ...(versionName === undefined ? [] : [0x0101021c])];
  const strings = [
    "versionCode",
    ...(versionName === undefined ? [] : ["versionName"]),
    "android",
    "http://schemas.android.com/apk/res/android",
    "manifest",
    "package",
    fields.package,
    ...(versionName === undefined ? [] : [versionName]),
    ...(split === undefined ? [] : ["split", split]),
  ];
  const at = (text: string) => strings.indexOf(text);
  const encoded = strings.map((text) => Buffer.concat([u16(text.length), Buffer.from(text, "utf16le"), u16(0)]));
  const offsets = encoded.map((_, index) => encoded.slice(0, index).reduce((sum, bytes) => sum + bytes.length, 0));
  const data = Buffer.concat(encoded);
  const padded = Buffer.concat([data, Buffer.alloc((4 - (data.length % 4)) % 4)]);
  const pool = chunk(
    0x0001,
    u32(strings.length, 0, 0, 28 + strings.length * 4, 0),
    Buffer.concat([u32(...offsets), padded]),
  );

  const none = 0xffffffff;
  const android = at("http://schemas.android.com/apk/res/android");
  // ns, name, rawValue, then a Res_value: size, a zero byte and the type, data.
  const attribute = (ns: number, name: string, raw: number, type: number, value: number) =>
    Buffer.concat([u32(ns, at(name), raw), u16(8, type << 8), u32(value)]);
  const text = (ns: number, name: string, value: string) => attribute(ns, name, at(value), 0x03, at(value));
  const attributes = [
    attribute(android, "versionCode", none, 0x10, fields.versionCode),
    ...(versionName === undefined ? [] : [text(android, "versionName", versionName)]),
    text(none, "package", fields.package),
    ...(split === undefined ? [] : [text(none, "split", split)]),
  ];
  const namespace = u32(at("android"), android);
  return chunk(
    0x0003,
    Buffer.alloc(0),
    Buffer.concat([
      pool,
      chunk(0x0180, Buffer.alloc(0), u32(...ids)),
      node(0x0100, namespace),
      node(
        0x0102,
        Buffer.concat([u32(none, at("manifest")), u16(20, 20, attributes.length, 0, 0, 0), ...attributes]),
      ),
      node(0x0103, u32(none, at("manifest"))),
      node(0x0101, namespace),
    ]),
  );
}

/** A zip of stored entries, which is all an APK is to an import. */
function zip(entries: [string, Buffer][]): Buffer {
  const files: Buffer[] = [];
  const directory: Buffer[] = [];
  let offset = 0;
  for (const [name, bytes] of entries) {
    const path = Buffer.from(name);
    // Version needed, flags, method, time, date (1 January 1980), then CRC and both sizes.
    const common = Buffer.concat([u16(20, 0, 0, 0, 0x21), u32(crc32(bytes), bytes.length, bytes.length)]);
    const local = Buffer.concat([u32(0x04034b50), common, u16(path.length, 0), path, bytes]);
    directory.push(
      Buffer.concat([u32(0x02014b50), u16(20), common, u16(path.length, 0, 0, 0, 0), u32(0, offset), path]),
    );
    files.push(local);
    offset += local.length;
  }
  const central = Buffer.concat(directory);
  const count = entries.length;
  const end = Buffer.concat([u32(0x06054b50), u16(0, 0, count, count), u32(central.length, offset), u16(0)]);
  return Buffer.concat([...files, central, end]);
}

/** A made-up, unsigned APK: a manifest and the files in `entries`. Nothing in it comes from a real APK. */
export const madeUpApk = (fields: ManifestFields, entries: Record<string, string>) =>
  zip([
    ["AndroidManifest.xml", binaryManifest(fields)],
    ...Object.entries(entries).map(([name, text]): [string, Buffer] => [name, Buffer.from(text)]),
  ]);

/** `apk` with the mock's signature, the one wdio.conf.ts has the app trust. */
export async function signApk(apk: Buffer): Promise<Buffer> {
  const url = `${process.env.BMAC_E2E_MOCK_URL}/__mock/sign-apk`;
  const response = await fetch(url, { method: "POST", body: new Uint8Array(apk) });
  if (!response.ok) throw new Error(`mock_google answered /__mock/sign-apk with ${response.status}`);
  return Buffer.from(await response.arrayBuffer());
}
