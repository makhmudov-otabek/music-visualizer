//! Shows the music on a phone in the same network. The terminal shows the code to scan.

mod secret;
mod server;
mod shaders;

use std::{
    net::Ipv4Addr,
    time::{Duration, Instant},
};

use ratatui::{
    DefaultTerminal, Frame,
    layout::{Constraint, Layout},
    style::{Color, Style, Stylize},
    text::{Line, Text},
};

use crate::{
    Key,
    player::{Player, REST, REST_CHECK, turn},
    song::Song,
    visuals::{Scene, Wave},
    wait_for_key,
};
use server::Server;
use shaders::PICTURES;

/// Bars for each of the two channels, and places on the wave. The shaders know both.
const BARS: usize = 64;
const WAVES: usize = 256;
const EVERY: Duration = Duration::from_micros(16_667);
/// Without a phone for this long, something may be in the way.
const HELP_AFTER: Duration = Duration::from_secs(12);

/// Runs until the user quits. Starts with this one of the `PICTURES`.
pub fn show(
    terminal: &mut DefaultTerminal,
    player: &mut Player,
    mut picture: usize,
) -> Result<(), String> {
    let network = Network::find()?;
    let path = secret::default_path();
    let server = Server::start(network.ip, secret::load(path.as_deref())?)?;
    let mut link = server.link();
    let mut code = draw_code(&link)?;
    let mut alone_since = Instant::now();
    let mut drawn: Option<Instant> = None;
    let mut wave = Wave::default();
    let mut told: Option<Option<Song>> = None;
    loop {
        let start = Instant::now();
        let scene = player.listen(BARS);
        if told.as_ref().map(Option::as_ref) != Some(scene.song) {
            told = Some(scene.song.cloned());
            server.tell([song(scene.song), cover(scene.song)]);
        }
        server.send(music(&scene, wave.line(&scene, WAVES), picture));
        let phones = server.phones();
        if phones > 0 {
            alone_since = start;
        }
        // The terminal changes little.
        if drawn.is_none_or(|drawn| drawn.elapsed() > Duration::from_millis(250)) {
            drawn = Some(start);
            let state = match phones {
                0 => "Scan this with your phone. It has to be in the same network.".into(),
                1 => format!("1 phone · {} ms away", server.delay().as_millis()),
                _ => format!("{phones} phones · {} ms away", server.delay().as_millis()),
            };
            let stuck = alone_since.elapsed() > HELP_AFTER;
            let help = stuck.then(|| network.help(server.address.port()));
            terminal
                .draw(|frame| {
                    draw(
                        frame,
                        &code,
                        [&link, &state],
                        help.as_deref(),
                        &scene,
                        picture,
                    )
                })
                .map_err(|error| error.to_string())?;
        }

        let failed = |error: std::io::Error| error.to_string();
        let mut key = wait_for_key(start + EVERY).map_err(failed)?;
        while key.is_none() && start.elapsed() < REST && player.can_rest() {
            let soon = (Instant::now() + REST_CHECK).min(start + REST);
            key = wait_for_key(soon).map_err(failed)?;
        }
        match key {
            Some(Key::Quit) => return Ok(()),
            Some(Key::Calm) => player.calm = !player.calm,
            Some(Key::Visual(step)) => picture = turn(picture, step, PICTURES.len()),
            Some(Key::New) => {
                server.change_secret(secret::renew(path.as_deref())?);
                link = server.link();
                code = draw_code(&link)?;
            }
            Some(Key::Theme(step)) => player.change_theme(step),
            _ => {}
        }
        if key.is_some() {
            drawn = None;
        }
    }
}

fn draw(
    frame: &mut Frame,
    code: &Text,
    [link, state]: [&str; 2],
    help: Option<&str>,
    scene: &Scene,
    picture: usize,
) {
    let area = frame.area();
    let help: Vec<Line> = help.map_or(vec![], |help| help.lines().map(Line::from).collect());
    let [code_area, link_area, state_area, help_area, keys_area] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(help.len() as u16),
        Constraint::Length(1),
    ])
    .areas(area);
    let (width, height) = (code.width() as u16, code.height() as u16);
    if width <= code_area.width && height <= code_area.height {
        let place = code_area.centered(Constraint::Length(width), Constraint::Length(height));
        frame.render_widget(code, place);
    } else {
        let text = "Make the terminal bigger to see the code, or type this address:";
        frame.render_widget(Line::from(text).centered(), code_area);
    }
    frame.render_widget(Line::from(link).bold().centered(), link_area);
    frame.render_widget(Line::from(state).centered(), state_area);
    frame.render_widget(Text::from(help).centered().yellow(), help_area);
    let calm = if scene.calm { "calm on" } else { "calm" };
    let keys = format!(
        "←→ {} · ↑↓ {} · c {calm} · n new address · q quit",
        PICTURES[picture], scene.theme.name
    );
    frame.render_widget(Line::from(keys).centered().dim(), keys_area);
}

/// Two rows of the code in each line of text, black on white in every terminal.
fn draw_code(link: &str) -> Result<Text<'static>, String> {
    /// The white edge that cameras need.
    const EDGE: usize = 3;
    let code = qrcode::QrCode::with_error_correction_level(link, qrcode::EcLevel::L)
        .map_err(|error| error.to_string())?;
    let (width, dots) = (code.width(), code.to_colors());
    let side = width + 2 * EDGE;
    let dark = |x: usize, y: usize| {
        let inside = |at: usize| (EDGE..EDGE + width).contains(&at);
        inside(x) && inside(y) && dots[(y - EDGE) * width + x - EDGE] == qrcode::Color::Dark
    };
    let lines = (0..side).step_by(2).map(|y| {
        let line = (0..side).map(|x| match (dark(x, y), dark(x, y + 1)) {
            (true, true) => '█',
            (true, false) => '▀',
            (false, true) => '▄',
            (false, false) => ' ',
        });
        Line::from(line.collect::<String>())
    });
    let look = Style::new()
        .fg(Color::Rgb(0, 0, 0))
        .bg(Color::Rgb(255, 255, 255));
    Ok(Text::from(lines.collect::<Vec<_>>()).style(look))
}

/// The music of one picture: the number 1, how strong the beat is, whether to be calm, the
/// number of beats, which picture to draw, four colors, the bars and the wave. The last two
/// have two bytes for each number.
fn music(scene: &Scene, wave: &[f32], picture: usize) -> Vec<u8> {
    let calm = u8::from(scene.calm);
    let pulse = (scene.beat.pulse * 255.0) as u8;
    let mut bytes = vec![1, pulse, calm, scene.beat.count as u8, picture as u8];
    bytes.extend(scene.theme.colors().as_flattened());
    for bar in scene.motion.bars() {
        bytes.extend(((bar.height * 65_535.0) as u16).to_le_bytes());
    }
    for height in wave {
        bytes.extend(((height * 32_767.0) as i16).to_le_bytes());
    }
    bytes
}

/// The number 2, the title and, in the next line, the artist.
fn song(song: Option<&Song>) -> Vec<u8> {
    let text = song.map_or(String::new(), |song| {
        format!("{}\n{}", song.title, song.artist)
    });
    [&[2], text.as_bytes()].concat()
}

/// The number 3 and the cover as a file, which is empty if there is none.
fn cover(song: Option<&Song>) -> Vec<u8> {
    let cover = song.and_then(|song| song.cover.as_ref());
    let file: &[u8] = cover.map_or(&[], |cover| &cover.file);
    [&[3], file].concat()
}

/// The network that a phone can be in too.
struct Network {
    ip: Ipv4Addr,
    /// How many bits all of its addresses have in common.
    common: u8,
}

impl Network {
    fn find() -> Result<Self, String> {
        let all = if_addrs::get_if_addrs().map_err(|error| error.to_string())?;
        let all = all.into_iter().filter(|one| one.is_oper_up());
        let all = all.filter_map(|one| match one.addr {
            if_addrs::IfAddr::V4(addr) => Some((one.name, addr.ip, addr.prefixlen)),
            if_addrs::IfAddr::V6(_) => None,
        });
        Self::choose(all).ok_or_else(|| {
            "This computer is in no network that a phone could be in. Connect it to your Wi-Fi."
                .into()
        })
    }

    fn choose(all: impl Iterator<Item = (String, Ipv4Addr, u8)>) -> Option<Self> {
        // Those are for containers, virtual computers and VPNs.
        const OTHERS: [&str; 14] = [
            "docker",
            "br-",
            "veth",
            "virbr",
            "vmnet",
            "vbox",
            "vethernet",
            "tun",
            "tap",
            "wg",
            "utun",
            "tailscale",
            "zt",
            "podman",
        ];
        all.filter(|(name, ip, _)| {
            let name = name.to_lowercase();
            // Public addresses could be reached from everywhere.
            ip.is_private() && !OTHERS.iter().any(|other| name.starts_with(other))
        })
        // Wi-Fi first, because that is where phones are.
        .min_by_key(|(name, _, _)| !name.to_lowercase().starts_with("w"))
        .map(|(_, ip, common)| Self { ip, common })
    }

    /// What to try if no phone comes.
    fn help(&self, port: u16) -> String {
        let firewall = std::fs::read_to_string("/etc/ufw/ufw.conf")
            .is_ok_and(|text| text.lines().any(|line| line.trim() == "ENABLED=yes"));
        if !firewall {
            return format!("Does nothing open? A firewall may block port {port}.");
        }
        let mask = u32::MAX
            .checked_shl(32 - u32::from(self.common))
            .unwrap_or(0);
        let start = Ipv4Addr::from(u32::from(self.ip) & mask);
        format!(
            "Does nothing open? This computer has a firewall. To let phones in this network in:\n\
            sudo ufw allow from {start}/{} to any port {port} proto tcp",
            self.common
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ratatui::{buffer::Buffer, layout::Rect};

    use super::*;
    use crate::{
        song::Cover,
        visuals::{Visual, testing::Stage},
    };

    /// Keeps what a phone would get.
    #[derive(Default)]
    struct Sent(Vec<u8>);

    impl Visual for Sent {
        fn name(&self) -> &'static str {
            "Sent"
        }

        fn bars_per_side(&self, _: Rect) -> usize {
            BARS
        }

        fn draw(&mut self, scene: &Scene, _: Rect, _: &mut Buffer) {
            let wave = Wave::default().line(scene, WAVES).to_vec();
            self.0 = music(scene, &wave, 2);
        }
    }

    #[test]
    fn the_music_is_in_the_order_that_the_page_expects() {
        let mut stage = Stage::new(10, 10);
        stage.sound = (0..4096).map(|i| (i as f32 * 0.05).sin()).collect();
        let mut sent = Sent::default();
        for _ in 0..100 {
            stage.frame(&mut sent, |_| -10.0);
        }
        let Sent(bytes) = sent;
        assert_eq!((bytes[0], bytes[4]), (1, 2));
        assert_eq!(bytes.len(), 17 + 2 * (2 * BARS + WAVES));
        let (bars, waves) = bytes[17..].split_at(4 * BARS);
        let highest = bars.chunks(2).map(|b| u16::from_le_bytes([b[0], b[1]]));
        assert!(highest.max() > Some(30_000));
        let waves = waves.chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]]));
        assert!(waves.clone().max() > Some(15_000) && waves.min() < Some(-15_000));
    }

    #[test]
    fn tells_the_song_and_its_cover() {
        let mut one = Song {
            title: "Quyosh".into(),
            artist: "Guruh".into(),
            cover: None,
        };
        assert_eq!(song(Some(&one)), b"\x02Quyosh\nGuruh");
        assert_eq!((song(None), cover(None)), (vec![2], vec![3]));
        assert_eq!(cover(Some(&one)), [3]);
        one.cover = Some(Arc::new(Cover {
            colors: [[0; 3]; 3],
            #[cfg(feature = "window")]
            picture: vec![],
            file: Arc::new([7, 8]),
        }));
        assert_eq!(cover(Some(&one)), [3, 7, 8]);
    }

    #[test]
    fn finds_the_network_of_the_phone() {
        let choose = |all: &[(&str, [u8; 4])]| {
            let all = all
                .iter()
                .map(|(name, ip)| (name.to_string(), (*ip).into(), 24));
            Network::choose(all).map(|network| network.ip.octets())
        };
        let home = [192, 168, 1, 5];
        let all = [
            ("lo", [127, 0, 0, 1]),
            ("docker0", [172, 17, 0, 1]),
            ("tun0", [10, 8, 0, 2]),
            ("enp3s0", [192, 168, 1, 4]),
            ("wlan0", home),
        ];
        assert_eq!(choose(&all), Some(home));
        assert_eq!(choose(&all[..4]), Some([192, 168, 1, 4]));
        assert_eq!(choose(&all[..3]), None);
        assert_eq!(choose(&[("eth0", [8, 8, 8, 8])]), None);
    }

    #[test]
    fn the_code_is_a_white_square_with_dots() {
        let code = draw_code("http://192.168.100.200:8765/abcdefghijkmnpqr").unwrap();
        // It has to fit into a small terminal, together with four lines.
        assert!(
            code.width() <= 80 && code.height() <= 19,
            "{}",
            code.height()
        );
        assert_eq!(code.width().div_ceil(2), code.height());
        assert!(code.lines[0].to_string().trim().is_empty());
        assert!(code.lines[2].to_string().contains('█'));
    }
}
