//! Shows the music on a phone in the same network. The terminal shows the code to scan.

mod server;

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
    player::{Player, REST, REST_CHECK},
    visuals::Scene,
    wait_for_key,
};
use server::Server;

/// Bars for each of the two channels. The page takes any number.
const BARS: usize = 64;
const EVERY: Duration = Duration::from_micros(16_667);
/// Without a phone for this long, something may be in the way.
const HELP_AFTER: Duration = Duration::from_secs(12);

/// Runs until the user quits.
pub fn show(terminal: &mut DefaultTerminal, player: &mut Player) -> Result<(), String> {
    let network = Network::find()?;
    let server = Server::start(network.ip)?;
    let link = server.link();
    let code = code(&link)?;
    let mut alone_since = Instant::now();
    let mut drawn: Option<Instant> = None;
    loop {
        let start = Instant::now();
        let scene = player.listen(BARS);
        server.send(music(&scene), song(&scene));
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
                .draw(|frame| draw(frame, &code, &link, &state, help.as_deref(), &scene))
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
    link: &str,
    state: &str,
    help: Option<&str>,
    scene: &Scene,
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
    let keys = format!("↑↓ {} · c {calm} · q quit", scene.theme.name);
    frame.render_widget(Line::from(keys).centered().dim(), keys_area);
}

/// Two rows of the code in each line of text, black on white in every terminal.
fn code(link: &str) -> Result<Text<'static>, String> {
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
/// number of beats, four colors, and the bars, each with two bytes.
fn music(scene: &Scene) -> Vec<u8> {
    let calm = u8::from(scene.calm);
    let pulse = (scene.beat.pulse * 255.0) as u8;
    let mut bytes = vec![1, pulse, calm, scene.beat.count as u8];
    bytes.extend(scene.theme.colors().as_flattened());
    for bar in scene.motion.bars() {
        bytes.extend(((bar.height * 65_535.0) as u16).to_le_bytes());
    }
    bytes
}

/// The number 2, the title and, in the next line, the artist.
fn song(scene: &Scene) -> Vec<u8> {
    let text = scene.song.map_or(String::new(), |song| {
        format!("{}\n{}", song.title, song.artist)
    });
    [&[2], text.as_bytes()].concat()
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
    use super::*;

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
        let code = code("http://192.168.100.200:8765/abcdefghijkmnpqr").unwrap();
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
