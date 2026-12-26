# Music Visualizer

Shows whatever your computer is playing as moving pictures, in the terminal or in a
window of its own.

![Bars, circle, particles, waterfall, halo and aurora moving to a song](assets/visualizer.gif)

- **Nothing to set up.** It listens to the system's own sound, so it works with every
  player and browser.
- **It fits every song.** Quiet and loud music both fill the screen.
- **It knows the song.** On Linux, it shows the title and takes on the colors of the
  cover, which turns like a record in the window.
- **It feels the beat**, finds the tempo and moves with it.
- **It keeps listening** when you plug in headphones.
- **Your sound stays private.** It is never recorded and never leaves your computer.

## Install

Download the file for your system from the
[releases page](https://github.com/makhmudov-otabek/music-visualizer/releases),
unpack it and run `music-visualizer`.

Or build it yourself with [Rust](https://rustup.rs) 1.89 or newer:

```sh
cargo install --locked --git https://github.com/makhmudov-otabek/music-visualizer
```

Add `--no-default-features` for a much smaller program that only uses the terminal.

| System | What it needs |
|---|---|
| Linux | PipeWire or PulseAudio. To build it: the ALSA development files (`libasound2-dev` on Debian and Ubuntu, `alsa-lib` on Arch) |
| Windows | Windows 10 or newer |
| macOS | macOS 14.6 or newer, and your permission to record the system's sound |

It looks best in a fast terminal with 24-bit color.

## Use

```sh
music-visualizer            # in the terminal
music-visualizer --window   # in a window
```

| Key | Action |
|---|---|
| `←` `→` | Change the picture |
| `↑` `↓` | Change the colors |
| `c` | Calm: move less and more slowly, without a beat |
| `w` | Go from the terminal to a window, and back |
| `d` | Show the delay between sound and picture |
| `f` | Full screen (in a window) |
| `q` | Quit |

The terminal has bars, a wave, a circle, particles and a waterfall. The window has a
halo, an aurora and a tunnel, drawn by the graphics card. Press `w` to get there.

On Linux, the title of the song is above the picture, or at the bottom of the window,
where the halo also has the cover in its middle. The title comes from the player or
browser through MPRIS, which nearly all of them support. The colors change with the
cover, if the player keeps it as a file on your computer. Nothing is loaded from the
internet, so players that only give a web address, such as Spotify, show the title
without the cover and its colors. Without a cover, and on other systems, it starts with
the colors of your [Omarchy](https://omarchy.org) desktop, or with Neon.

To try it without any music, run `music-visualizer --test-beat 120`.

## On a phone

```sh
music-visualizer --phone
```

Scan the code in the terminal with a phone or tablet in the same network, and it becomes a
second screen for the music on your computer. Nothing has to be installed on it, and
several can join. `←` and `→` on the computer switch between Halo, Aurora, Tunnel and Bars.

On the phone, swipe to pick another picture for this phone only, and tap for full screen.
An iPhone has that only for pages on the Home Screen: in Safari, choose Share, then Add to
Home Screen, and open it from there. After the first touch, the screen stays on while the music
comes. After a break, the phone connects again by itself, also when the
program is started again. It needs a new code only if the computer's own address changed.

The phone draws the pictures itself, with the same shaders as the window. If it is too slow
for that, it draws them with fewer pixels. A browser without WebGL 2 shows Bars.

If the page doesn't open, a firewall on your computer may block port 8765. The program
shows what to do. Networks for guests often keep devices apart, and then it can't work.

What is sent: the height of the bars, the shape of the wave, the beat, the colors, and the
title and the cover of the song. The sound itself stays on the computer. Nothing is
encrypted, so use it in networks you trust. The address has a secret part, which
stays the same so that phones find the computer again. Press `n` for a new one if somebody
knows it who shouldn't. The program answers nobody who doesn't know it, and only while it runs
with `--phone`.

## Settings

The first run creates a settings file that explains itself. `music-visualizer --help`
shows where it is.

```toml
style = 'Circle'
colors = 'Ocean'
sensitivity = 1.2
```

You can also choose the number of bars, the frame rate, a fixed audio output and
whether to open a window. `song = false` stops asking the players for the song.

## Performance

It is light enough to leave running while you do something else. In the terminal it
needs about 9 MB of memory and a small part of one processor core. The window needs more
memory, and its load depends on its size and on how many pictures a second your screen
shows.

**In the terminal**, at 60 pictures a second:

| Picture | Terminal size | CPU (one core = 100 %) | RAM |
|---|---|---|---|
| Bars | 80 × 24 | 5.5 % | 8 MB |
| Bars | 200 × 50 | 9.6 % | 9 MB |
| Wave | 200 × 50 | 5.3 % | 8 MB |
| Circle | 200 × 50 | 6.1 % | 8 MB |
| Particles | 200 × 50 | 10.4 % | 8 MB |
| Waterfall | 200 × 50 | 15.3 % | 9 MB |
| Bars, no music playing | 200 × 50 | 4.1 % | 8 MB |

The graphics card isn't used here. Your terminal also has to draw the text, and that work
is not included. The version that can also open a window needs 13 to 15 MB in the
terminal.

**In a window:**

| Picture | Window size | Pictures a second | CPU (one core = 100 %) | RAM | GPU | Graphics memory |
|---|---|---|---|---|---|---|
| Halo | 960 × 600 | 60 | 5.7 % | 132 MB | 4 % | 174 MB |
| Aurora | 960 × 600 | 60 | 5.5 % | 132 MB | 4 % | 179 MB |
| Halo | 1920 × 1080 | 60 | 6.5 % | 133 MB | 10 % | 201 MB |
| Aurora | 1920 × 1080 | 60 | 6.5 % | 133 MB | 11 % | 197 MB |
| Halo | 1920 × 1080 | 160 | 11.9 % | 133 MB | 28 % | 197 MB |
| Aurora | 1920 × 1080 | 160 | 12.0 % | 133 MB | 28 % | 204 MB |
| Halo, no music playing | 1920 × 1080 | 160 | 10.7 % | 134 MB | 28 % | 197 MB |

Graphics built into the processor, as in this test, has no memory of its own and takes it
from the RAM.

**When nothing plays:** the tables are from version 0.1.0. Since then, it rests after
five seconds of silence and draws 30 pictures a second until there is sound again. For a
1920 × 1080 window at 160 pictures a second, that brought the GPU from 25 % down to 5 %.
The processor has about two thirds less to do in that window, and 40 % less in the
terminal.

**How it was measured:** version 0.1.0 on Linux, on a laptop with an Intel Core i7-12700H
and its built-in graphics, playing a song. Each number is the average of three runs of 8
seconds, read from the Linux kernel's figures for this one program. The window was on a
virtual screen. The processor and the graphics chip chose their own speed, so expect
other numbers on your computer. Windows and macOS were not measured.

**To use less:** choose Wave or Circle, make the window smaller, or set a lower
`frame_rate` for the terminal in the settings file.

## Sensitive to flashing or motion?

The beat never pulses more than three times a second, and a pulse changes the
brightness of the whole picture only a little. This is no guarantee, so please take
care. Press `c`, or start with `--reduced-motion`, to turn the beat off and slow
everything down.

## Write your own shaders

The pictures in the window are small programs for the graphics card. Copy
[src/window](src/window), start with that folder and edit the `.wgsl` files. Files you
leave out stay as they are. Changes show up as soon as you save, and mistakes are
explained in the terminal.

```sh
music-visualizer --shaders my-shaders
```

## License

[MIT](LICENSE)
