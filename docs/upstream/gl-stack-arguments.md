# GL calls with stack arguments on 1.26.71.1 (T-121)

Which GL functions the game can call with more than eight integer or pointer arguments, which of them macOS reads
wrongly, and what the engine does about it. Measured on 2026-12-22 on an Apple M2 Max, macOS 27.2.1, with the
installed `mvk-angle` set (ANGLE `f32fc54c74d9`, ES 3.1, on MoltenVK 1.4.1). Addresses are offsets in 1.26.71.1's
`libminecraftpe.so` (arm64, sha256 `7ae9279191234d09...`).

On arm64 the first eight integer or pointer arguments travel in registers and the rest on the stack (floats have
registers of their own). Android gives each stack argument 8 bytes. macOS packs them by size, each aligned to its own
size. A function reads the same in both layouts only when every stack argument has the same offset in both.

## How the game gets its GL functions

| Way | Count | Bound to |
|---|---|---|
| Direct imports from `libGLESv2.so` | 82 | A table the client builds when it starts: `MinecraftUtils::setupGLES2Symbols(fake_egl::eglGetProcAddress)` |
| By name through `eglGetProcAddress` | 125 names, all in one function, `0x135fa5a8` | The client's `fake_egl::eglGetProcAddress` |

Both ways end in `fake_egl::eglGetProcAddress`, which looks in the client's overrides before it asks ANGLE. The client
fills the overrides before it builds the table (`FakeLooper::initWindow`, then `setupGLES2Symbols`), so one override
covers both.

The two lists are complete for this version: every GL name in the library's strings is in one of them, and no other
library of the game, nor the compatibility mod, imports or names a GL function. The argument counts come from the
Khronos headers. 16 of the looked-up names have no prototype there (`glDrawElementsInstancedOES`, the `NV` queries and
similar); the same functions under their other suffixes have at most five arguments.

## The functions

All arguments count as integer or pointer here; none of these takes a float.

| Function | Reached | Arguments | On the stack: Android offset, macOS offset | Read alike | Wrapped |
|---|---|---|---|---|---|
| `glTexImage2D` | import | 9 | `pixels` 0, 0 | Yes | No |
| `glTexSubImage2D` | import | 9 | `pixels` 0, 0 | Yes | No |
| `glCompressedTexSubImage2D` | import | 9 | `data` 0, 0 | Yes | No |
| `glCompressedTexImage3D`, `...OES` | by name | 9 | `data` 0, 0 | Yes | No |
| `glTexImage3D`, `...OES` | by name | 10 | `type` 0, 0; `pixels` 8, 8 | Yes: the pointer is aligned to 8 | No |
| `glBlitFramebufferANGLE` | by name | 10 | `mask` 0, 0; `filter` 8, **4** | No | T-121 |
| `glTexSubImage3D`, `...OES` | by name | 11 | `format` 0, 0; `type` 8, **4**; `pixels` 16, **8** | No | T-121 |
| `glCompressedTexSubImage3D`, `...OES` | by name | 11 | `format` 0, 0; `imageSize` 8, **4**; `data` 16, **8** | No | T-121 |
| `glCopyImageSubDataEXT` | by name | 15 | `dstLevel` 0, 0; the other six differ | No | T-100 ([world-preview.md](world-preview.md)) |

The game never imports one of the four that differ; it looks all of them up. Every other GL function it reaches has
eight arguments or fewer. The calls themselves store the arguments 8 bytes apart, and store only the low half of a
32-bit one, so the upper half holds whatever was there:

| Function | Called at |
|---|---|
| `glBlitFramebufferANGLE` | `0x135f2730`, `0x135f589c` |
| `glTexSubImage3D` | uses of the pointer at `0x135ee350`, `0x135f77e0` |
| `glCompressedTexSubImage3D` | uses of the pointer at `0x135e9dd8`, `0x135ee298`, `0x135f76d8` |

## Fix

mcpelauncher-client `3d102f0`, only on Apple arm64. One template makes a function with the game's layout for each
name: every 32-bit stack parameter is declared 64-bit and its low half is passed on. It covers the names above that
differ, plus `glBlitFramebuffer`, `glBlitFramebufferNV`, `glCopyImageSubData` and `glCopyImageSubDataOES`, which this
version does not ask for. A name the host lacks stays missing.

Overrides are for callers with Android's layout. The client's own drawing code gets its functions from the same
resolver (`gladLoadGLES2Loader`) and must not call one of these; it calls none of them today.

## Checked without the game

A small program links the client's compiled `fake_egl.cpp`, calls what `eglGetProcAddress` returns in the game's
layout and compares every pixel, inside and outside the changed area. Each case ran with zeros and with garbage in the
upper halves of the 32-bit slots; the results were the same.

| Case | Before (`8aad4b9`) | After (`3d102f0`) |
|---|---|---|
| Blit of a 20x8 block to an offset, three names | GL error `0x500`, nothing drawn | Exactly that block |
| `glTexSubImage3D`, both names: a 20x8x2 block at an offset, in an array and in a 3D texture | `0x500`, nothing written | Exactly that block |
| `glCompressedTexSubImage3D`, both names: the same block, ETC2, array texture | `0x501`, nothing written | Exactly that block |
| The "read alike" functions, every name | Right | Right |
| All ten wrapped names, against functions that record their arguments | T-100's three right, seven wrong | All right |

`glCopyImageSubDataEXT` and `...OES` still pass T-100's own probe.

## Not known

No visible fault was linked to these calls before the fix. Which textures the game updates through the 3D functions,
and when it blits, was not traced.

## For another game version

The list has to be made again when a version adds GL names. The check is: every name in the library's strings that
starts with `gl` and a capital letter, its prototype in the Khronos headers, and the offsets of its arguments after
the eighth integer or pointer one.
