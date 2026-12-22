# The world preview on 1.26.71.1: a texture copy with the wrong stack layout (T-100)

Why the game saved `world_icon.jpeg` as solid magenta, and what the engine does about it. Measured on 2026-12-22 on an
Apple M2 Max, macOS 27.2.1, with the installed `mvk-angle` set (ANGLE `f32fc54c74d9`, ES 3.1, on MoltenVK 1.4.1).
Addresses are offsets in 1.26.71.1's `libminecraftpe.so` (arm64, sha256 `7ae9279191234d09...`). Paths of the client
are in mcpelauncher-client at `fc54b1d`, before the fix.

## Cause

The game takes a screenshot by copying the rendered picture into a second texture on the GPU and reading that one back.
The copy is `glCopyImageSubDataEXT`, which has 15 arguments. On arm64 the first eight travel in registers and the
other seven, all 32-bit, on the stack, where the two systems disagree:

| Argument | Android (AAPCS64) | macOS arm64 |
|---|---|---|
| `dstLevel` | `sp+0` | `sp+0` |
| `dstX`, `dstY`, `dstZ` | `sp+8`, `+16`, `+24` | `sp+4`, `+8`, `+12` |
| `width`, `height`, `depth` | `sp+32`, `+40`, `+48` | `sp+16`, `+20`, `+24` |

The client's `eglGetProcAddress` (`src/fake_egl.cpp:144-149`) gave the game ANGLE's own macOS function. ANGLE read the
size from the wrong slots, so the copy did nothing, in most cases without a GL error, and the texture that is read back
was never written. A Metal texture that was never written read back as opaque magenta on this Mac, so magenta here is
not the engine's stand-in for a missing texture. ANGLE, MoltenVK and the read-back itself work.

## The path in the game

| Step | Where |
|---|---|
| Creates the read-back texture named "Screenshot" when a screenshot is requested | `0x11834ef4`, in the frame function `0x11831db0` |
| Adds a "Blit" pass from the picture to that texture | `0x1175d534`, called at `0x117c6e00` and `0x1193a9a0` |
| bgfx's blit: stores the seven stack arguments 8 bytes apart and calls the function | `0x135f1420`-`0x135f1440` |
| Where that function comes from: `eglGetProcAddress("glCopyImageSubDataEXT")` | `0x135fa7ac` |
| Reads the texture back after the frame: framebuffer and `glReadPixels` | `0x11838ac0`, `0x135f788c` |

Not proved: that the writer of `world_icon.jpeg` is what requests this screenshot. Only a world played on the fixed
engine shows that; see "Check in the game".

## Fix

mcpelauncher-client `8aad4b9`, only on Apple arm64: the game gets a function that declares the seven stack parameters
as 64-bit, which is the layout the game uses, and passes their low halves on to ANGLE. It covers
`glCopyImageSubData`, `glCopyImageSubDataEXT` and `glCopyImageSubDataOES`; a name the host lacks stays missing.

Checked without the game, with the client's compiled `fake_egl.cpp` linked into a small program that calls what
`eglGetProcAddress` returns in the game's layout, 800x450, RGBA8:

| Case | Before (`fc54b1d`) | After (`8aad4b9`) |
|---|---|---|
| EXT and OES, whole texture | Magenta. No GL error, or `0x501` when the unused half of each slot held garbage | The source's colour, no GL error |
| EXT and OES, a 100x50 block at an offset | Nothing copied | Exactly that block |
| All three names, against a function that records its arguments | Wrong | All 15 right |

The plain name is ES 3.2. In the ES 3.1 context ANGLE refuses it with `0x502`, also for a caller with macOS's layout.

Other GL functions with more than one stack argument have the same mismatch (`glBlitFramebuffer`, `glTexSubImage3D`,
`glCompressedTexSubImage3D`). They are T-121. An override in `fake_egl.cpp` for a function with stack arguments has
to take 64-bit parameters too.

## Check in the game

The saved preview is only replaced when the world is played again. On the Mac with the magenta previews, with a
checkout of the launcher whose `core.lock` pins the fix:

1. Quit the game and bmac. Run `just core`, then `just dev`.
2. Press Play on the profile that has the magenta previews, which has to be on 1.26.71.1.
3. Open one of those worlds, play for a minute with something other than sky in view, then use Save & Quit.
4. Look at that world's picture in the game's world list and take a screenshot of the list.
5. Quit the game. Find the newest previews and convert one, with the profile's id from `just bmac profiles list`:

   ```bash
   cd "$HOME/Library/Application Support/bmac/profile-data/<profile id>/games/com.mojang/minecraftWorlds"
   ls -lt */world_icon.jpeg
   sips -s format png "<world folder>/world_icon.jpeg" --out "$HOME/Desktop/world_icon.png"
   ```

The fix works when the file's time is from this session and both pictures show the world. If the file is new and
still magenta, the preview does not come from this copy or its source picture is empty too.

Result on 2026-12-22, engine `0d1f1fa`, a new world on 1.26.71.1 played for about two minutes: the saved file is
800x450, 72087 bytes, and shows the world, as does the game's world list. So the preview does come from this copy.
