# Music Visualizer Roadmap

Listens to whatever your computer is playing and turns it into moving visuals in the terminal.

Each milestone ends with something you can run. Finish one before starting the next.

## Core decisions

- **It listens to the system, not the microphone.** Every output has a loopback (a "monitor" on Linux) that carries exactly what you hear. No music player needs to be set up.
- **The terminal comes first, a GPU window later.** The analysis doesn't know how it is drawn, so a window can be added without rewriting it.
- **Three jobs, kept apart.** One captures sound, one analyzes it, one draws it. The capture callback must never wait: no locks, no memory allocation, no printing.
- **It works without sound too.** A built-in test signal feeds the same path as real audio, so everything can be tested on any computer and on GitHub.
- **Sound stays private.** It is analyzed in memory, never recorded and never sent anywhere.

```text
 sound card ──► capture ──► ring buffer ──► analysis ──► bands, beat ──► drawing
              (audio thread)                        (main thread, 60 times a second)
```

**Crates:** `cpal` (audio capture, with its `pulseaudio` feature on Linux, which works with PipeWire too), `rtrb` (lock-free ring buffer), `realfft` (frequency analysis), `ratatui` (terminal drawing), `clap` or simple parsing for options

## Milestone 0: Hear something

- [x] Run `cargo init` in this folder
- [x] List the audio outputs that can be listened to
- [x] Capture the default output through its loopback
- [x] Print a simple loudness meter
- [x] A clear message when there is no audio device
- [x] `--test-tone` to run without any audio

**Done when:** the meter moves while music plays and drops to zero when it stops.

**You'll learn:** callbacks, closures, sample formats, audio devices

## Milestone 1: First bars

- [x] Pass sound from the audio thread through a ring buffer
- [x] Turn it into frequencies with an FFT and a Hann window
- [x] Group frequencies into bars on a logarithmic scale, the way we hear them
- [x] Draw the bars in a full-screen terminal at 60 frames a second
- [x] Bars rise fast and fall slowly
- [x] Quit with `q` and leave the terminal in a clean state
- [x] Tests: a 440 Hz tone lights up the right bar, silence lights up none

**Done when:** bass moves the left side, cymbals move the right side, and it feels in time with the music.

**You'll learn:** threads, lock-free channels, what an FFT does

## Milestone 2: Make it feel right

- [x] Automatic gain, so quiet and loud songs both fill the screen
- [x] Balance bass and treble, so bass doesn't drown out the rest
- [x] Smooth bar tops using partial blocks (`▁▂▃▄▅▆▇█`)
- [x] Peak markers that hang for a moment, then fall
- [x] Stereo: left and right channel mirrored
- [x] Fade to a calm idle animation during silence
- [x] Measure the delay between sound and picture, and aim for under 50 ms

**Done when:** it looks good with any song, without touching a setting.

**You'll learn:** smoothing, decibels, measuring latency

## Milestone 3: More to look at

- [x] A `Visual` trait that every style implements
- [x] Waveform: the shape of the sound itself
- [x] Circle: bars around a ring, drawn with braille dots
- [x] Particles: sparks that jump with the music
- [x] Waterfall: frequencies over time, scrolling
- [x] Switch styles with the arrow keys
- [x] Color themes, including one from the current Omarchy theme

**Done when:** you have a favorite style and it isn't the bars.

**You'll learn:** traits, trait objects, drawing with braille characters

## Milestone 4: Feel the beat

- [x] Detect beats from sudden rises in bass energy
- [x] Estimate the tempo in beats per minute
- [x] Visuals react to beats: pulses, bursts, color changes
- [x] Limit how strongly and how often the screen can flash
- [x] A reduced-motion option
- [x] Tests with a generated beat at a known tempo

**Done when:** you can tell the beat with the sound turned off.

**You'll learn:** detecting patterns in noisy data, ring histories

## Milestone 5: A GPU window

- [x] Open a window with `winit` and `wgpu`
- [x] Send the bands and the beat to a shader
- [x] Two shader visuals with glow and smooth motion
- [x] Full screen, resizing and high-DPI screens
- [x] Reload shaders while running
- [x] Keep the terminal version working without a GPU

**Done when:** `--window` shows something you would put on a second screen at a party.

**You'll learn:** graphics programming, shaders, feature flags

## Milestone 6: Share it

- [x] Settings file: style, theme, number of bars, sensitivity
- [x] Choose the audio device and handle headphones being plugged in or out
- [x] README with a recording, and the MIT license
- [x] Automatic tests and lint checks on Linux, Windows and macOS
- [x] Release files for all three systems

**Done when:** someone else can install it, play a song and see it move.

**You'll learn:** recovering from errors, packaging a program with system libraries

## Milestone 7: The song (v0.2.0)

- [x] Ask the players for the current song (Linux, MPRIS)
- [x] Show its title and artist
- [x] A theme with the colors of the cover that fades from song to song
- [x] Draw less often when nothing plays, to save power
- [x] `--help` works when only a part of it is read (`--help | head`)
- [x] `w` goes from the terminal to the window and back
- [x] The cover turns inside the halo, with the title of the song below
- [x] A tunnel that speeds up on the beat

**Done when:** every song looks different without touching a key.

**You'll learn:** D-Bus, reading pictures, how eyes see colors

## Milestone 8: A phone as the second screen (v0.3.0)

The computer listens to the music and sends the bars, beats and colors over the home
network. The phone draws them in its browser, so nothing has to be installed on it.

Step 1: the connection

- [x] `--phone` shows a code to scan, with a secret that nobody can guess
- [x] A small server that skips pictures instead of falling behind
- [x] Bars and the song's title on the phone
- [x] Show how far away the phone is, and try it on a real one

Step 2: the pictures

- [ ] Halo, aurora and tunnel on the phone, from the same shaders
- [ ] The cover inside the halo

Step 3: comfort

- [ ] Swipe to change the picture, tap for full screen
- [ ] Keep the phone's screen on
- [ ] Connect again after a break

**Done when:** a phone next to the computer dances to its music.

**You'll learn:** networks, WebSockets, shaders in a browser

## Planned structure

```text
src/
  main.rs      startup, options, event loop
  capture.rs   finding a device and capturing sound
  signal.rs    test tones and beats
  analysis.rs  FFT, strength of each bar
  motion.rs    gain, smoothing, peaks, idle wave
  beat.rs      beats and tempo
  ui.rs        the screen and the help line
  visuals/     one file for each style
  theme.rs     the colors to choose from
  color.rs     colors the way eyes see them
  song.rs      the song that is playing
  mpris.rs     asks the players for it (Linux)
  cover.rs     finds the colors of a cover (Linux)
  config.rs    the settings file
  follow.rs    keeps listening when outputs come and go
  player.rs    takes in the sound for the terminal and the window
  window/      the GPU window and its shaders
  phone/       the server for phones and its page
```

Start with fewer files and split them up as they grow.

## Known risks

- **Capturing system sound differs on each system.** Linux uses PipeWire or PulseAudio, Windows has it built in, and macOS needs version 14.6 or newer. Milestone 0 comes first so that any problem shows up early.
- **Building on Linux needs the ALSA development files.** The program can't be one static file like Terminal Garden.
- **Fast terminals matter.** Drawing 60 times a second is easy for the program but can be slow in some terminals. The frame rate will be adjustable.

## Later ideas

- Show the song on Windows and macOS too
- Visuals written by users as small scripts
- Terminal Garden plants that dance to the music
- Use it as a live desktop wallpaper

## Next step

Milestone 8, step 2: the pictures on the phone.
