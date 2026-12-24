# ADR-018: Which graphics options bmac offers

Status: accepted
Date: 2026-12-23
Spike: S-18 (docs/tasks/S-18-graphics-options.md)

## Context

T-140 to T-142 would let the player choose graphics options for a profile. An option is worth offering only if it
visibly changes 1.26.71.1 and does something the game's own settings screen cannot, or clearly saves a step.

Each option was set alone, before a launch of 1.26.71.1 on bmac-core `8e235c1` through a debug `bmac launch`, in a test
data folder with copies of the game, the launch files and one natural world. Every run started from the same files and
the same place in the world, in a 1280 x 720 window (2560 x 1440 pixels), on a 120 Hz Retina laptop screen set to
1800 x 1169 points (3600 x 2338 pixels).

How it was measured:

- **Frames drawn**: the client's own counter (`enable_fps_hud=1`), read in frames saved from the running game. It
  averages the last 60 or so frames.
- **Frames shown**: macOS's Metal HUD log (`MTL_HUD_ENABLED=1 MTL_HUD_LOG_ENABLED=1`), 8 s in the world. This is how
  often the screen got a new frame.
- **Picture**: frames saved by a test build of the engine that also takes input from a script. The shell has no Screen
  Recording permission, so nothing was captured from the screen itself.
- **Fullscreen**: the display's mode, and the window's frame and level, read from macOS. Starting in fullscreen, leaving
  it with F11 and quitting from it were run again on the unmodified engine.

Other work kept the Mac's load average between 10 and 32, so CPU figures are rough.

## Options

The first four are in the client's `mcpelauncher-client-settings.txt`, the others in the game's `options.txt`. "In the
game's settings" means the Video page, read from top to bottom in the running game.

| File and key | Set to (default) | Measured in the running game | In the game's settings? | |
|---|---|---|---|---|
| client `fullscreen` | `true` (`false`) | Works, but at 1920 x 1200 pixels, stretched over the screen; see "Fullscreen" | No, but the window's green button does it better | **Drop** |
| client `vsync` | `false` (`true`) | Shown: 119.6 and 115.7 per second against 119.4 and 118.4 with it on. Drawn: 171 to 243 against 107 to 122. CPU about 510 % against 270 % (one sample each) | No | **Drop**: the screen shows no more frames, and drawing the extra ones takes more CPU |
| client `scale` | `2`, `4` (`1`) | Only the client's own frame counter grows. The game's settings page is the same pixel for pixel outside the counter's box at 1 and 4; the menu and the world's toolbar look the same at 1 and 2 | UI scale modifier | **Drop**: no effect on the game |
| client `enable_fps_hud` | `1` (`0`) | A small frame counter in a corner; readable at `scale=2` | No | **Drop**: works, but it is a measuring aid, not a graphics option; see question 2 |
| `graphics_mode` | `0` (`1`) | Clouds are solid instead of see-through; the rest of the test view looked the same. 119.7 shown | Mode: Simple, Fancy | **Drop** |
| `gfx_max_framerate` | `60` (`0`, unlimited) | 59.9 shown, 60.0 drawn | Framerate Limit | **Drop** |
| `gfx_viewdistance`, in blocks | `80` (`272`, 17 chunks) | The hill in the test view is gone behind the fog. GPU time per frame 0.6 ms against 2.3 ms. 119.7 shown | Render Distance | **Drop** |
| `gfx_vsync` | `0` (`1`) | 119.7 shown, 120 to 121 drawn: nothing changes | No | **Drop**: no effect; the client ignores the game's request |
| `gfx_fullscreen` | `1` (`0`) | Starts in the same window | No | **Drop**: no effect |

`graphics_mode`, `gfx_max_framerate` and `gfx_viewdistance` do what they say, but the player sets each once in the game,
and the game keeps it in the profile's own `options.txt`. A second place to set them saves no step and could undo what
the player chose in the game. The key names were confirmed the other way round: moving the two sliders in the game wrote
`gfx_max_framerate:35` and `gfx_viewdistance:96` (6 chunks).

Not measured: a 60 Hz or an external screen, where `vsync` and `fullscreen` may behave differently.

Not in the table: keys that a real `options.txt` holds but the Video page does not show. The review of this spike set
two of them, `gfx_msaa:4` and `gfx_texel_aa_2:1`: a still part of the test view stayed the same pixel for pixel.
`gfx_transparentleaves:0` gave no answer, because the test view has no trees nearby. Not tried:
`gfx_particleviewdistance`, `upscaling_percentage`, `upscaling_mode` and `target_resolution`. The client's
`enable_keystroke_hud` is a second overlay like the frame counter, also not tried.

### Fullscreen

| Step | Result |
|---|---|
| Start with `fullscreen=true` | Works, 8 of 8 starts. In one, the window was minimized some seconds later, as after "switching to another app" below |
| Enter with F11 while playing | Works |
| Leave with F11 | Works. The window comes back at its old size and place, the screen in its old mode |
| Quit from fullscreen (`bmac stop`, Cmd+Q) | Works. The game exits normally and the screen is back in its old mode |
| Crash from fullscreen (`kill -SEGV`, `kill -KILL`) | The screen is back in its old mode |
| Switch to another app | The window minimizes and the screen goes back to its old mode. Bringing the game to the front again leaves it minimized; un-minimizing it returns to fullscreen |
| Frame rate in the world | 118.8 and 120.0 shown |

What the settings file holds afterwards:

- After F11, all the client's keys, with `fullscreen=true` or `false`, saved at the key press.
- After quitting or crashing from fullscreen, still `fullscreen=true`, so the next launch starts in fullscreen.
- A start and a quit without F11 leave the file as it was, down to a file with only that one line.

The drawback is the picture. The client's fullscreen switches the screen to another mode, and the window library
(GLFW) only knows the modes macOS lists by default, which leaves out the Retina ones. It takes the nearest,
1920 x 1200 without Retina: 2.3 million pixels, where the green button's full screen has 8.1 million. That is visibly
softer. Adding `videoMode=3024x1964 @ 120`, the panel's own size, did give a sharp fullscreen, but the right value
differs per screen, and the mode change and the minimizing stay.

The window's green button (or Ctrl+Cmd+F) already gives macOS's own full screen: 3600 x 2260 pixels, no mode change,
118.1 frames per second shown; entering, leaving and quitting from it work. It is not remembered: the next launch opens
a window. The client's settings file does not change.

The engine cannot start in macOS's own full screen today; that needs an engine change.

## Decision

Offer nothing. T-140 builds no option, so T-140, T-141 and T-142 can be dropped.

- `vsync` off, `scale`, `gfx_vsync` and `gfx_fullscreen` give the player nothing they can see.
- `graphics_mode`, `gfx_max_framerate` and `gfx_viewdistance` are in the game's settings, which remembers them.
- `enable_fps_hud` shows a number and changes no graphics.
- `fullscreen` is the only one that saves a step (one click per launch), and what it opens is worse than what that click
  gives.

### Who writes the two files

No option is offered, so bmac writes neither. If that changes:

| File | Read | Written |
|---|---|---|
| `mcpelauncher-client-settings.txt` | By the client, once at start. Keys it does not find get their default | By the client, whole, when F11 is pressed. Its other savers are in the menu bar bmac hides (`--menubar`). Keys it does not know are kept (`property_list::save`) |
| `options.txt` | By the client at start (`graphics_mode`, key bindings); by the game at start | By the game about 5 s after each start and on leaving its settings screen, with the order and other values kept. By the client at start, only if `graphics_mode` is not 0 or 1 |

For `fullscreen` that means: the settings file itself is the place for the value, not `profiles.json`, or F11 and bmac
would disagree. bmac would change only the `fullscreen` line, keep every other line, create the file if it is missing,
and refuse while that profile's game runs.

## Questions for Nasir

1. Should a profile be able to open its game in full screen?

   - **A. No (recommended).** Drop T-140 to T-142. The green button and Ctrl+Cmd+F stay, but neither is remembered. F11
     is, if macOS lets a real press reach the game, which was not tested.
   - **B. Yes, sharp.** First an engine task: make the client's `fullscreen` use macOS's own full screen. Then T-140
     offers that one switch, kept in the settings file as above.
   - **C. Yes, as the engine is now.** T-140 offers it with the softer picture and the minimizing.
   - **D. Yes, sharp, as the engine is now.** As C, but bmac also writes `videoMode` with the screen's own size. That
     was sharp on the built-in screen. bmac has to find the right value for each screen, and the minimizing stays.

   Answer (Nasir, 2026-12-24): A. T-140 to T-142 are dropped.
2. Do you want a frame counter you can turn on per profile? It works today, and the game's Video page has none.
   Recommended: no. Not answered; bmac offers none unless he asks for it.

## Consequences

- The profile's options menu keeps window size as its only display setting.
- If a later game version or engine changes one of the "no effect" rows, repeat that row only.
- Not tested: whether macOS lets a real F11 press reach the game. macOS uses F11 for Show Desktop unless that is turned
  off; here the key press was sent straight to the game's process.
