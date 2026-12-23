#!/usr/bin/env bash
# Names what in a game version the pinned engine or the launch files do not cover, from the files alone: it starts
# no game. docs/upstream/new-release.md step 4 says what each line means and what to do about a missing name.
#
# Usage: scripts/check-release.sh <version folder> <launch-files folder>
#   BMAC_CORE_CACHE  the engine cache scripts/fetch-core.sh filled (default ~/Library/Caches/bmac/core)
#
# Prints one line per check: OK, MISSING with the names, or NOT CHECKED with the reason. Exits 0 only when every
# check ran and found nothing, 1 when it got to the end and something is missing, and 2 otherwise, which says nothing
# about the version. Both folders and the engine's sources are only read. The lists of names it compares stay in a
# new folder under $TMPDIR, whose path is printed. Needs Xcode's command line tools.
set -euo pipefail

# Set right before each exit with a verdict. Whatever else ends the script, a missing tool, a full disk or a closed
# output, has to end it with 2: its own status could be the 1 of a missing name.
finished=0
finish() {
  local status=$?
  [ "$finished" -eq 0 ] || return 0
  [ "$status" -eq 2 ] || echo "FAIL check-release: stopped with $status before every check had run" >&2 || true
  exit 2
}
trap finish EXIT
trap 'exit 2' PIPE

if [ $# -ne 2 ]; then
  echo "usage: check-release.sh <version folder> <launch-files folder>" >&2
  exit 2
fi
version="${1%/}"
files="${2%/}"
self="$(readlink -f -- "$0")"
root="${self%/*}/.."

# comm needs both sides in one sort order. git status would otherwise refresh the index inside the engine's cache.
export LC_ALL=C GIT_OPTIONAL_LOCKS=0

# Names the engine looks for that 1.26.71.1 plays without. The engine keeps the spellings of older versions, so a
# name goes here once the engine has the new spelling beside it.
not_expected='
ANativeActivity_onCreate
Java_com_microsoft_xal_browser_WebView_urlOperationSucceeded
Java_com_mojang_minecraftpe_MainActivity_nativeCaretPosition
Java_com_mojang_minecraftpe_MainActivity_nativeInitializeLibHttpClient
Java_com_mojang_minecraftpe_MainActivity_nativeInitializeWithApplicationContext
Java_com_mojang_minecraftpe_MainActivity_nativeInitializeXboxLive
Java_com_mojang_minecraftpe_MainActivity_nativeRegisterThis
Java_com_mojang_minecraftpe_MainActivity_nativeUnregisterThis
Java_com_mojang_minecraftpe_MainActivity_nativeinitializeLibHttpClient
Java_com_mojang_minecraftpe_PlayIntegrity_nativePlayIntegrityComplete
_ZN11AppPlatform16hideMousePointerEv
_ZN11AppPlatform16showMousePointerEv
_ZN11AppPlatform17setFullscreenModeE14FullscreenMode
_ZN2gl21supportsImmediateModeEv
_ZN3rtc10LogMessage10LogToDebugENS_15LoggingSeverityE
_ZN3rtc10LogMessage14SetLogToStderrEb
_ZN3rtc10getifaddrsEPP7ifaddrs
_ZN3rtc11freeifaddrsEP7ifaddrs
_ZN4xbox8services5utils5sleepEj
_ZN5Mouse4feedEcassss
_ZN5Mouse4feedEccssss
_ZN8Keyboard17_gameControllerIdE
_ZN8Keyboard7_inputsE
_ZN8Keyboard7_statesE
_ZTV21AppPlatform_android23
bgfx_init
stbi_image_free
stbi_load_from_memory
'
# Only the engine's 32-bit builds use these.
not_expected+='
OPENSSL_cpuid_setup
_ZN31GeneralSettingsScreenController28_registerControllerCallbacksEv
_ZN3mce13RenderContext26setViewportWithFullScissorERKNS_12ViewportInfoE
_ZN4hbui10LogHandler8WriteLogEN6cohtml7Logging8SeverityEPKcj
_ZN6cohtml17VerifiyLicenseKeyEPKc
_Znaj
_Znwj
_ZnwjSt11align_val_t
'
# In libmaesdk.so, which bmac replaces, and hooked only when MCPELAUNCHER_DISABLE_TELEMETRY is set.
not_expected+='
_ZN9Microsoft12Applications6Events19TelemetrySystemBase5startEv
'
# The engine's linker provides the first six. The last two are the C functions loadLibM adds beside its list.
linker_provides='
dl_iterate_phdr
dladdr
dlclose
dlerror
dlopen
dlsym
sincos
sincosf
'

work="$(mktemp -d "${TMPDIR:-/tmp}/bmac-check-release.XXXXXX")"
echo "check-release: name lists in $work"

# Prints a text with its control characters as ?, so that a path or a file name cannot look like a line of output.
visible() {
  printf '%s\n' "${1//[[:cntrl:]]/?}"
}

die() {
  echo "FAIL check-release: could not run: $(visible "$1")" >&2
  exit 2
}

# Fails unless the file has a line: an empty list would make the comparison it feeds find nothing.
need() {
  [ -s "$work/$1" ] || die "found no $2"
}

# Sorts the lines of stdin into a list, without blank ones.
list() {
  sed '/^$/d' | sort -u >"$work/$1"
}

# Prints a pattern's matches, and nothing when there are none; any other failure of grep stands.
matches() {
  grep -hoE "$@" || [ $? -eq 1 ]
}

# Writes what a library exports, imports, imports weakly and needs, and how many imports it leaves undeclared, to
# <prefix>.{exports,imports,weak,needed,undeclared}. It reads the tables a linker reads, by address: in the text of nm
# or objdump, a name from the file could look like a row or a header. A character a name should not have becomes \x..,
# so each name is one word on one line.
#
# Google Play's PairIP protection leaves imports undeclared: it fills them in itself, and the engine's linker cannot
# load such a library. Two things show one: a slot in the table of imported functions, after 3 reserved slots, that no
# relocation fills, and an imported name that no relocation uses. An import can show either way or both, so the higher
# count is the one given.
read_elf() {
  xcrun python3 -I - "$@" <<'END'
import mmap, struct, sys

NEEDED, PLTRELSZ, PLTGOT, STRTAB, SYMTAB, RELA, RELASZ, STRSZ, REL, PLTREL, JMPREL = 1, 2, 3, 5, 6, 7, 8, 10, 17, 20, 23
RELRSZ, RELR, ANDROID_REL, ANDROID_RELA = 35, 36, 0x6000000F, 0x60000011
JUMP_SLOT = 1026
# These relocations fill two slots.
TLS_MODULE, TLS_DESCRIPTOR = 1028, 1031


def read(path, prefix):
    with open(path, "rb") as file:
        data = mmap.mmap(file.fileno(), 0, access=mmap.ACCESS_READ)

    def table(form, at, size):
        if at + size > len(data):
            raise ValueError("it is cut off")
        return list(struct.iter_unpack("<" + form, data[at : at + size]))

    if data[:7] != b"\x7fELF\2\1\1" or struct.unpack_from("<HH", data, 16) != (3, 183):
        raise ValueError("not an arm64 Android library")
    segments_at, sections_at = struct.unpack_from("<QQ", data, 32)
    segment_size, segment_count, section_size, section_count = struct.unpack_from("<HHHH", data, 54)
    segments = table("IIQQQQQQ", segments_at, segment_size * segment_count)
    sections = table("IIQQQQIIQQ", sections_at, section_size * section_count)

    def only(what, found):
        if len(found) != 1:
            raise ValueError(f"it has {len(found)} of its {what}, not one")
        return found[0]

    def offset(address, size):
        for kind, _, at, start, _, length, _, _ in segments:
            if kind == 1 and start <= address and address + size <= start + length:
                return at + address - start
        raise ValueError("a table is outside the file")

    segment = only("dynamic segment", [s for s in segments if s[0] == 2])
    dynamic_address = segment[3]
    dynamic = {}
    for tag, value in table("QQ", segment[2], segment[5]):
        if tag == 0:
            break
        dynamic.setdefault(tag, []).append(value)
    if any(tag in dynamic for tag in (REL, ANDROID_REL, ANDROID_RELA)):
        raise ValueError("its relocations are in a form this script does not read")

    def entry(tag):
        return only(f"dynamic entry {tag}", dynamic.get(tag, []))

    def relocations(start, size):
        if start not in dynamic and size not in dynamic:
            return []
        return table("QIIq", offset(entry(start), entry(size)), entry(size))

    def section_at(address):
        return only("section for a table", [s for s in sections if s[3] == address and s[1] != 8 and s[5]])

    text_at = offset(entry(STRTAB), entry(STRSZ))
    text = data[text_at : text_at + entry(STRSZ)]

    def name(at):
        letters = text[at : text.index(b"\0", at)]
        return "".join(chr(c) if 0x20 < c < 0x7F and c != 0x5C else f"\\x{c:02x}" for c in letters)

    size = section_at(entry(SYMTAB))[5]
    exports, imports, weak, undefined = set(), set(), set(), set()
    symbols = table("IBBHQQ", offset(entry(SYMTAB), size), size)
    for index, (at, info, _, section, _, _) in enumerate(symbols):
        # The first symbol stands for none, whatever its row holds.
        if index == 0:
            continue
        binding = info >> 4
        if section == 0 and at != 0:
            undefined.add(index)
            (weak if binding == 2 else imports).add(name(at))
        elif section != 0 and binding in (1, 2):
            exports.add(name(at))

    calls = relocations(JMPREL, PLTRELSZ)
    if calls and entry(PLTREL) != RELA:
        raise ValueError("its relocations are in a form this script does not read")
    others = relocations(RELA, RELASZ)
    used = {r[2] for r in calls} | {r[2] for r in others}
    if max(used, default=0) >= len(symbols):
        raise ValueError("a relocation names no symbol")

    needed = {name(at) for at in dynamic.get(NEEDED, [])}
    empty, own_table = 0, False
    if PLTGOT in dynamic:
        start, length = entry(PLTGOT), section_at(entry(PLTGOT))[5]
        end = start + length
        slots = [value for value, in table("Q", offset(start, length), length)]

        def filled(rows):
            found = set()
            for at, kind, symbol, _ in rows:
                if start <= at < end and (kind, symbol) != (JUMP_SLOT, 0):
                    found.add(at)
                    if kind in (TLS_MODULE, TLS_DESCRIPTOR):
                        found.add(at + 8)
            return found

        by_calls, by_others = filled(calls), filled(others)
        words = table("Q", offset(entry(RELR), entry(RELRSZ)), entry(RELRSZ)) if RELR in dynamic else []
        at = 0
        for (word,) in words:
            if word & 1:
                by_others.update(at + 8 * bit for bit in range(63) if word >> (bit + 1) & 1)
                at += 8 * 63
            else:
                by_others.add(word)
                at = word + 8
        own_table = True
        for index in range(3, len(slots)):
            at = start + 8 * index
            if at in by_calls:
                continue
            # The linker's own data, in a table that holds more than the imported functions.
            if at in by_others or slots[index] == dynamic_address:
                own_table = False
            else:
                empty += 1
    elif calls:
        raise ValueError("it has imported functions and no table for them")
    undeclared = max(empty, len(undefined - used))
    # Every protected library seen so far has a table of its own. What the protection leaves in a shared one is unknown.
    if undeclared == 0 and not own_table and "libpairipcore.so" in needed:
        undeclared = "?"

    lists = {"exports": exports, "imports": imports, "weak": weak, "needed": needed, "undeclared": {str(undeclared)}}
    for kind, names in lists.items():
        with open(f"{prefix}.{kind}", "w") as file:
            file.writelines(f"{line}\n" for line in sorted(names))


try:
    read(*sys.argv[1:])
except Exception as error:
    sys.exit(f"{error or type(error).__name__}")
END
}

# read_library <group> <library>: puts read_elf's lists in $work/<group>.<file name>.*
read_library() {
  local lib="$2" name="${2##*/}" reason
  case "$name" in
    *[!A-Za-z0-9._+-]*) die "unexpected file name: $lib" ;;
  esac
  [ -f "$lib" ] || die "no such library: $lib"
  reason="$(read_elf "$lib" "$work/$1.$name" 2>&1)" || die "cannot read $lib: $reason"
  need "$1.$name.exports" "exported names in $lib"
  need "$1.$name.imports" "imported names in $lib"
  need "$1.$name.undeclared" "count of undeclared imports in $lib"
}

commit="$(sed -n 's/^commit=//p' "$root/core.lock")"
[ -n "$commit" ] || die "core.lock names no engine commit"
engine="${BMAC_CORE_CACHE:-$HOME/Library/Caches/bmac/core}/$commit/src"
core="$engine/mcpelauncher-core"
client="$engine/mcpelauncher-client"
shim="$engine/libc-shim"
symbols="$engine/minecraft-imported-symbols/include/minecraft/imported"
bin="$engine/mcpelauncher-mac-bin/lib/arm64-v8a"

command -v xcrun >/dev/null || die "xcrun is missing; install Xcode's command line tools"
for tool in python3 nm clang++; do
  xcrun --find "$tool" >/dev/null || die "Xcode's $tool is missing"
done

# --- The game's libraries and the ones bmac puts in their place

own="$version/lib/arm64-v8a"
[ -f "$own/libminecraftpe.so" ] || die "no lib/arm64-v8a/libminecraftpe.so in $version"
for lib in "$own"/*.so; do
  read_library game "$lib"
done
read_library file "$files/mods/libmcpelauncher-updates.so"
read_library file "$files/mods/patches/libPlayFabMultiplayer.so"
substitutes=("$files"/substitutes/*/libmaesdk.so)
[ "${#substitutes[@]}" -eq 1 ] || die "more than one libmaesdk.so in $files/substitutes; leave the one to check"
read_library file "${substitutes[0]}"

# --- What the engine provides and replaces, from the commit in core.lock

[ "$(git -C "$engine" rev-parse HEAD || true)" = "$commit" ] ||
  die "no engine source at $commit in $engine; run scripts/fetch-core.sh"
# mcpelauncher-linker is not read and not in this list: it always shows changes on a case-insensitive disk.
parts=(epoll-shim libc-shim logger mcpelauncher-client mcpelauncher-core mcpelauncher-mac-bin
  minecraft-imported-symbols)
changed="$(git -C "$engine" status --porcelain --ignore-submodules=none -- "${parts[@]}")" ||
  die "git cannot read $engine"
[ -z "$changed" ] || die "the engine source differs from $commit: $(tr '\n' ' ' <<<"$changed")"

# Preprocessed, because libc-shim also lists names in comments and in blocks for Linux that a Mac build lacks.
for source in "$shim"/src/*.cpp; do
  xcrun --sdk macosx clang++ -arch arm64 -std=c++17 -E -P -I"$shim/include" -I"$engine/logger/include" \
    -I"$engine/epoll-shim/include" "$source" >"$work/shim.cpp" || die "clang++ cannot preprocess $source"
  matches '\{ *"[A-Za-z_][A-Za-z0-9_]*" *,' "$work/shim.cpp"
done | cut -d'"' -f2 | list shim-names
need shim-names "function names in libc-shim"

find "$core/src" "$client/src" \( -name '*.cpp' -o -name '*.h' \) ! -name fmod_utils.cpp -exec cat {} + |
  sed '/^[[:space:]]*\/\//d' >"$work/engine.cpp"
need engine.cpp "sources of the engine"

quoted_in() {
  matches '"[A-Za-z_][A-Za-z0-9_]*"' "$symbols/$1" | tr -d '"' | list "$1"
  need "$1" "function names in $1"
}
quoted_in android_symbols.h
quoted_in glesv2_symbols.h
quoted_in libm_symbols.h
matches 'syms\["[A-Za-z0-9_]+"\]' "$work/engine.cpp" | cut -d'"' -f2 | list set-names
need set-names "functions the client sets"

# The engine leaves out a libm name that macOS lacks.
sdk="$(xcrun --sdk macosx --show-sdk-path)" || die "no macOS SDK"
for lib in m c; do
  xcrun nm -g --arch arm64e --just-symbol-name "$sdk/usr/lib/system/libsystem_$lib.tbd" ||
    die "nm cannot read libsystem_$lib.tbd"
done >"$work/nm"
sed -n 's/^_//p' "$work/nm" | list macos-names
comm -12 "$work/libm_symbols.h" "$work/macos-names" | list libm-names
need libm-names "libm functions that macOS has"

# The client loads these two as Android libraries, for the functions with variable arguments.
read_library engine "$bin/libc.so"
read_library engine "$bin/liblog.so"
{
  cat "$work"/{shim-names,android_symbols.h,glesv2_symbols.h,set-names,libm-names} "$work"/engine.*.exports
  echo "$linker_provides"
} | list engine-provides
# The engine can put a macOS libfmod in place of the game's, but bmac's build ships none (docs/upstream/core-build.md).
{
  matches '(load_library|loadLibraryOS)\("lib[^"]+"' "$work/engine.cpp" | cut -d'"' -f2 | sed '/^libfmod\.so$/d'
  echo libdl.so
} | list engine-libraries
need engine-libraries "libraries the engine loads"
matches 'attachLibrary\("lib[^"]+"' "$work/engine.cpp" | cut -d'"' -f2 | sed 's/$/ JNI_OnLoad/' | list attached
need attached "libraries the engine attaches to its Java side"

# "<library> <name>" for each function the engine calls by name, and for each one it replaces.
{
  matches 'dlsym\([A-Za-z0-9_]+, *"[^"]+"' "$work/engine.cpp"
  sed '/^[[:space:]]*\/\//d' "$core/src/fmod_utils.cpp" | matches 'dlsym\(handle, *"[^"]+"' | sed 's/handle/fmod/'
} | awk -F '[(,"]' '
  $2 == "handle" || $2 == "game" { print "libminecraftpe.so", $4; next }
  $2 == "libcxx" { print "libc++_shared.so", $4; next }
  $2 == "fmod" { print "libfmod.so", $4; next }
  # The engine looks these up in libraries of its own.
  $2 == "libc" || $2 == "lib" { next }
  { print "?", $0 }' | list lookups
need lookups "functions the engine looks up"
! grep '^?' "$work/lookups" >&2 || die "the lines above look a name up in a library this script does not know"
for lib in libminecraftpe.so libfmod.so; do
  grep -q "^$lib " "$work/lookups" || die "found no function the engine looks up in $lib"
done
matches 'mcpelauncher_hook_t\{"[^"]+"' "$work/engine.cpp" | cut -d'"' -f2 | list hooks
need hooks "functions the engine replaces"

# The engine builds the names of the game's Java functions from a class and a list of methods.
awk '
  FILENAME != last { last = FILENAME; class = "" }
  /^[[:space:]]*(class|struct) [A-Za-z]/ { class = $2; sub(/:.*/, "", class) }
  /DEFINE_CLASS_NAME\("/ { split($0, part, "\""); print class, part[2] }' "$client"/src/jni/*.h >"$work/classes"
sed '/^[[:space:]]*\/\//d' "$client/src/jni/jni_support.cpp" | tr '\n' ' ' |
  awk '{ gsub(/registerNatives\([A-Za-z0-9_]+::getDescriptor/, "\n&"); print }' >"$work/natives.cpp"
awk '
  NR == FNR { path[$1] = $2; next }
  /^registerNatives\(/ {
    class = $0
    sub(/^registerNatives\(/, "", class)
    sub(/::.*/, "", class)
    if (!(class in path)) { print "?", class; next }
    prefix = path[class]
    gsub("/", "_", prefix)
    lib = prefix ~ /^com_xbox_httpclient_/ ? "libHttpClient.Android.so" : "libminecraftpe.so"
    found = 0
    while (match($0, /\{"[A-Za-z0-9_]+", *"\(/)) {
      split(substr($0, RSTART, RLENGTH), part, "\"")
      print lib, "Java_" prefix "_" part[2]
      $0 = substr($0, RSTART + RLENGTH)
      found = 1
    }
    if (!found) print "?", class
  }' "$work/classes" "$work/natives.cpp" | list natives
need natives "Java functions the engine calls"
! grep '^?' "$work/natives" >&2 || die "cannot read the Java functions of the classes above from jni_support.cpp"

# --- What the game loads

# The game gets bmac's copies of the first two and the engine's of the others. Its own copies are never loaded, so what
# they export counts for nothing and what they import is not needed. The engine's come with functions from libc-shim
# and the lists above, which count already.
{
  printf '%s\n' libPlayFabMultiplayer.so libmaesdk.so
  cat "$work/engine-libraries"
} | list replaced-libraries
while read -r lib; do
  [ -f "$work/game.$lib.exports" ] || continue
  for kind in exports imports weak needed undeclared; do
    mv "$work/game.$lib.$kind" "$work/replaced.$lib.$kind"
  done
done <"$work/replaced-libraries"
cat "$work"/game.*.imports | list game-imports
for kind in exports imports needed; do
  cat "$work"/{game,file}.*."$kind" | list "$kind"
done
need needed "libraries the game loads"

# --- The checks

missing=0
unchecked=0
# Prints a check's line from the list of what it found missing.
report() {
  local label="$1" found="$work/$2" good="$3" names
  [ -f "$found" ] || die "$label has no result"
  if [ -s "$found" ]; then
    names="$(tr '\n' ' ' <"$found")"
    # Not echo, which turns \x.. back into the character where xpg_echo is set.
    printf 'MISSING %s: %s\n' "$label" "${names% }"
    missing=1
  else
    echo "OK $label: $good"
  fi
}
not_checked() {
  echo "NOT CHECKED $1: $2"
  unchecked=1
}
count() {
  awk 'END { print NR }' "$work/$1"
}

: >"$work/protected"
uncounted=""
for file in "$work"/{game,file}.*.undeclared; do
  name="${file##*/}"
  name="${name#*.}"
  name="${name%.undeclared}"
  undeclared="$(<"$file")"
  case "$undeclared" in
    0) ;;
    '?') uncounted="$uncounted $name" ;;
    '' | *[!0-9]*) die "no count of undeclared imports for $name" ;;
    *) echo "$name($undeclared)" >>"$work/protected" ;;
  esac
done
if [ -z "$uncounted" ] || [ -s "$work/protected" ]; then
  report "protected libraries" protected "every library declares its imports"
fi
if [ -n "$uncounted" ]; then
  not_checked "protected libraries" "cannot count the undeclared imports of$uncounted"
fi

# What the game takes from a library that bmac replaces, against bmac's copy of it.
check_replaced() {
  local label="$1" lib="$2" total
  : >"$work/$lib.missing"
  if [ ! -f "$work/replaced.$lib.exports" ]; then
    not_checked "$label" "the version has no $lib"
    return
  fi
  comm -12 "$work/game-imports" "$work/replaced.$lib.exports" >"$work/$lib.used"
  if [ ! -s "$work/$lib.used" ]; then
    not_checked "$label" "the game takes nothing from its $lib"
    return
  fi
  comm -23 "$work/$lib.used" "$work/file.$lib.exports" >"$work/$lib.missing"
  total="$(count "$lib.used")"
  report "$label" "$lib.missing" "all $total names the game takes from it"
}
check_replaced "PlayFab" libPlayFabMultiplayer.so
# The names the game takes do not show a PlayFab that is too old: 1.9.0 has them all, lacks ten others and crashes the
# game (ADR-011). This is not asked of libmaesdk: the substitute is from an older version on purpose, lacks thousands of
# the C++ names the game's own exports, and is used by nothing but the game (ADR-013).
if [ -f "$work/replaced.libPlayFabMultiplayer.so.exports" ]; then
  comm -23 "$work"/{replaced,file}.libPlayFabMultiplayer.so.exports >"$work/playfab-exports.missing"
  total="$(count replaced.libPlayFabMultiplayer.so.exports)"
  report "PlayFab exports" playfab-exports.missing "all $total names the game's own copy exports"
else
  not_checked "PlayFab exports" "the version has no libPlayFabMultiplayer.so"
fi
check_replaced "libmaesdk" libmaesdk.so

# A replaced function works on a name the game only imports; one the engine calls has to be in the library.
echo "$not_expected" | list not-expected
comm -23 "$work/hooks" "$work/not-expected" >"$work/hooks.expected"
cat "$work"/game.libminecraftpe.so.{exports,imports,weak} | list game-names
comm -23 "$work/hooks.expected" "$work/game-names" >"$work/names.found"
cp "$work/hooks.expected" "$work/names.checked"
cat "$work"/{lookups,natives,attached} | list calls
cut -d' ' -f1 "$work/calls" | list calls.libraries
while read -r lib; do
  sed -n "s/^$lib //p" "$work/calls" | list calls.names
  comm -23 "$work/calls.names" "$work/not-expected" >"$work/calls.expected"
  providers=("$work"/{game,file}."$lib".exports)
  # The engine takes these from a libHttpClient that the game loaded, and each one that has not from the main library.
  if [ "$lib" = libHttpClient.Android.so ]; then
    providers=("$work/game.libminecraftpe.so.exports")
    ! grep -qxF "$lib" "$work/needed" || providers+=("$work/game.$lib.exports")
  fi
  for file in "${providers[@]}"; do
    [ ! -f "$file" ] || cat "$file"
  done | list calls.provided
  # Several libraries have a function of this name, so it is shown with its library.
  comm -23 "$work/calls.expected" "$work/calls.provided" | sed "s/^JNI_OnLoad\$/&($lib)/" >>"$work/names.found"
  sed "s/^JNI_OnLoad\$/&($lib)/" "$work/calls.expected" >>"$work/names.checked"
done <"$work/calls.libraries"
list names.missing <"$work/names.found"
list names.expected <"$work/names.checked"
need names.expected "names to look for in the game"
total="$(count names.expected)"
report "names the engine replaces or calls" names.missing "the game has all $total"

cat "$work/libPlayFabMultiplayer.so.missing" "$work/libmaesdk.so.missing" | list replaced.missing
comm -23 "$work/imports" "$work/exports" | list system
comm -23 "$work/system" "$work/replaced.missing" | list system.wanted
need system.wanted "system functions the game takes"
comm -23 "$work/system.wanted" "$work/engine-provides" >"$work/system.missing"
total="$(count system.wanted)"
report "system functions" system.missing "the engine has all $total"

for file in "$work"/{game,file}.*.exports; do
  name="${file##*/}"
  name="${name#*.}"
  echo "${name%.exports}"
done | cat - "$work/engine-libraries" | list libraries
comm -23 "$work/needed" "$work/libraries" >"$work/libraries.missing"
total="$(count needed)"
report "libraries the game loads" libraries.missing "the version, bmac or the engine has all $total"

name="$(basename -- "$version")"
name="$(visible "$name")"
if [ "$missing" -ne 0 ]; then
  echo "FAIL check-release: $name needs what the lines above name" >&2 || true
  finished=1
  exit 1
fi
if [ "$unchecked" -ne 0 ]; then
  echo "FAIL check-release: not every check could run on $name" >&2
  exit 2
fi
echo "PASS check-release: nothing in $name is missing, by its files"
finished=1
