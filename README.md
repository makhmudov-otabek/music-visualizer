# Music Visualizer

Shows whatever your computer is playing as moving pictures, in the terminal or in a
window of its own.

![Bars, circle, particles, waterfall, halo and aurora moving to a song](assets/visualizer.gif)

- **Nothing to set up.** It listens to the system's own sound, so it works with every
  player and browser.
- **It fits every song.** Quiet and loud music both fill the screen.
- **It feels the beat**, finds the tempo and moves with it.
- **It keeps listening** when you plug in headphones.
- **Your sound stays private.** It is never recorded and never leaves your computer.

## Install

Download the file for your system from the
[releases page](https://github.com/makhmudov-otabek/music-visualizer/releases),
unpack it and run `music-visualizer`.

Or build it yourself with [Rust](https://rustup.rs) 1.89 or newer:

```sh
cargo install --locked --features window --git https://github.com/makhmudov-otabek/music-visualizer
```

Leave out `--features window` for a much smaller program that only uses the terminal.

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
| `d` | Show the delay between sound and picture |
| `f` | Full screen (in a window) |
| `q` | Quit |

The terminal has bars, a wave, a circle, particles and a waterfall. The window has a
halo and an aurora, drawn by the graphics card. On [Omarchy](https://omarchy.org), it
starts with the colors of your desktop.

To try it without any music, run `music-visualizer --test-beat 120`.

## Settings

The first run creates a settings file that explains itself. `music-visualizer --help`
shows where it is.

```toml
style = 'Circle'
colors = 'Ocean'
sensitivity = 1.2
```

You can also choose the number of bars, the frame rate, a fixed audio output and
whether to open a window.

## Sensitive to flashing or motion?

The beat never pulses more than three times a second, and a pulse changes the
brightness of the whole picture only a little. This is no guarantee, so please take
care. Press `c`, or start with `--reduced-motion`, to turn the beat off and slow
everything down.

## Write your own shaders

The pictures in the window are small programs for the graphics card. Copy
[src/window](src/window), start with that folder and edit the `.wgsl` files. Changes
show up as soon as you save, and mistakes are explained in the terminal.

```sh
music-visualizer --shaders my-shaders
```

## License

[MIT](LICENSE)
