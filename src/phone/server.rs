//! Sends the music to browsers in the same network. Only somebody who knows the secret
//! part of the address gets an answer.

use std::{
    collections::VecDeque,
    io::{self, Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Condvar, Mutex, PoisonError,
        atomic::{AtomicU32, AtomicUsize, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

use tungstenite::{
    Message, WebSocket,
    handshake::derive_accept_key,
    protocol::{Role, WebSocketConfig},
};

use super::shaders::page;

/// Always the same one if it is free, so that a firewall needs only one rule.
pub const PORT: u16 = 8765;
/// More connections than this at a time are turned away.
const MOST: usize = 16;
/// Somebody who doesn't answer in this time is gone.
const PATIENCE: Duration = Duration::from_secs(5);
/// How many pictures may be on their way to a phone. A slow network then leaves some out
/// instead of showing all of them late.
const ON_THEIR_WAY: usize = 3;
/// What is told about each song: its title and its cover.
const ABOUT: usize = 2;

pub struct Server {
    pub address: SocketAddr,
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    secret: Mutex<Arc<str>>,
    newest: Mutex<Newest>,
    arrived: Condvar,
    connections: AtomicUsize,
    phones: AtomicUsize,
    /// Microseconds to a phone and back.
    way: AtomicU32,
}

#[derive(Clone, Default)]
struct Newest {
    number: u64,
    music: Arc<[u8]>,
    about: [Arc<[u8]>; ABOUT],
}

impl Server {
    /// Listens on this address of the computer and on no other.
    pub fn start(ip: Ipv4Addr, secret: String) -> Result<Self, String> {
        let listener = TcpListener::bind((ip, PORT))
            .or_else(|_| TcpListener::bind((ip, 0)))
            .map_err(|error| format!("Can't wait for a phone at {ip}: {error}"))?;
        let address = listener.local_addr().map_err(|error| error.to_string())?;
        let shared = Arc::<Shared>::default();
        *shared.secret() = secret.into();
        let server = Self {
            address,
            shared: shared.clone(),
        };
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else {
                    // Too many open files, for example. Don't ask again right away.
                    thread::sleep(Duration::from_millis(100));
                    continue;
                };
                let connection = Counted::new(&shared, |shared| &shared.connections);
                if shared.connections.load(Ordering::Relaxed) > MOST {
                    continue;
                }
                thread::spawn(move || {
                    // Whatever goes wrong here, the phone will try again.
                    let _ = answer(stream, &connection.shared);
                });
            }
        });
        Ok(server)
    }

    /// What to open on the phone.
    pub fn link(&self) -> String {
        format!("http://{}/{}", self.address, self.shared.secret())
    }

    /// Phones that only know the old one are sent away.
    pub fn change_secret(&self, secret: String) {
        *self.shared.secret() = secret.into();
    }

    pub fn phones(&self) -> usize {
        self.shared.phones.load(Ordering::Relaxed)
    }

    /// The time from here to the last phone that answered.
    pub fn delay(&self) -> Duration {
        Duration::from_micros(u64::from(self.shared.way.load(Ordering::Relaxed)) / 2)
    }

    /// Sends this along with the next music, and to every phone that comes later.
    pub fn tell(&self, about: [Vec<u8>; ABOUT]) {
        self.shared.lock().about = about.map(Arc::from);
    }

    /// Sends this to all phones, or something newer to those that can't keep up.
    pub fn send(&self, music: Vec<u8>) {
        let mut newest = self.shared.lock();
        newest.number += 1;
        newest.music = music.into();
        drop(newest);
        self.shared.arrived.notify_all();
    }
}

impl Shared {
    fn secret(&self) -> std::sync::MutexGuard<'_, Arc<str>> {
        self.secret.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Newest> {
        self.newest.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for something newer than this number.
    fn after(&self, number: u64) -> io::Result<Newest> {
        let (newest, waited) = self
            .arrived
            .wait_timeout_while(self.lock(), PATIENCE, |newest| newest.number <= number)
            .unwrap_or_else(PoisonError::into_inner);
        if waited.timed_out() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(newest.clone())
    }
}

/// Counts one more until it is dropped.
struct Counted {
    shared: Arc<Shared>,
    counter: fn(&Shared) -> &AtomicUsize,
}

impl Counted {
    fn new(shared: &Arc<Shared>, counter: fn(&Shared) -> &AtomicUsize) -> Self {
        counter(shared).fetch_add(1, Ordering::Relaxed);
        Self {
            shared: shared.clone(),
            counter,
        }
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        (self.counter)(&self.shared).fetch_sub(1, Ordering::Relaxed);
    }
}

/// Takes the same time however much of it is right, so that nobody can guess it letter by
/// letter.
fn same(a: &str, b: &str) -> bool {
    let different = a
        .bytes()
        .zip(b.bytes())
        .fold(0, |sum, (a, b)| sum | (a ^ b));
    a.len() == b.len() && different == 0
}

fn answer(mut stream: TcpStream, shared: &Arc<Shared>) -> io::Result<()> {
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    // Small messages must not wait for more to come.
    stream.set_nodelay(true)?;
    let head = read_head(&mut stream)?;
    let mut lines = head.lines();
    let mut request = lines.next().unwrap_or_default().split(' ');
    let (method, path) = (request.next(), request.next().unwrap_or_default());
    let asked = path.trim_start_matches('/');
    let (asked, music) = match asked.strip_suffix("/music") {
        Some(asked) => (asked, true),
        None => (asked, false),
    };
    let secret = shared.secret().clone();
    if method != Some("GET") || !same(asked, &secret) {
        return respond(&mut stream, "404 Not Found", "Nothing here.");
    }
    if !music {
        return respond(&mut stream, "200 OK", &page());
    }
    let key = lines.find_map(|line| {
        let (name, value) = line.split_once(':')?;
        (name.eq_ignore_ascii_case("sec-websocket-key")).then(|| value.trim())
    });
    let Some(key) = key else {
        return respond(&mut stream, "400 Bad Request", "Open the page instead.");
    };
    write!(
        stream,
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
        Sec-WebSocket-Accept: {}\r\n\r\n",
        derive_accept_key(key.as_bytes())
    )?;
    play(stream, shared, &secret).map_err(io::Error::other)
}

/// Everything up to the first empty line.
fn read_head(stream: &mut TcpStream) -> io::Result<String> {
    const MOST_BYTES: usize = 8192;
    let start = Instant::now();
    let mut head = Vec::new();
    let mut part = [0; 1024];
    while !head.ends_with(b"\r\n\r\n") {
        let count = stream.read(&mut part)?;
        head.extend_from_slice(&part[..count]);
        if count == 0 || head.len() > MOST_BYTES || start.elapsed() > PATIENCE {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    String::from_utf8(head).map_err(io::Error::other)
}

/// The page may only run its own script and talk to this program.
fn respond(stream: &mut TcpStream, status: &str, body: &str) -> io::Result<()> {
    let kind = if body.starts_with('<') {
        "html"
    } else {
        "plain"
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/{kind}; charset=utf-8\r\n\
        Content-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\
        Referrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\n\
        Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; \
        style-src 'unsafe-inline'; connect-src 'self' ws:; media-src data:; frame-ancestors 'none'\r\n\r\n{body}",
        body.len()
    )
}

/// Sends music until the phone is gone.
fn play(
    stream: TcpStream,
    shared: &Arc<Shared>,
    secret: &Arc<str>,
) -> Result<(), tungstenite::Error> {
    let _phone = Counted::new(shared, |shared| &shared.phones);
    let (heard, answers) = mpsc::channel();
    let ears = stream.try_clone()?;
    // Listens on its own, so that it knows exactly when an answer comes.
    thread::spawn(move || {
        let config = WebSocketConfig::default()
            .max_message_size(Some(1024))
            .max_frame_size(Some(1024));
        let mut phone = WebSocket::from_raw_socket(ears, Role::Server, Some(config));
        while let Ok(message) = phone.read() {
            // The phone answers to each picture with an empty message.
            if message.is_binary() && heard.send(Instant::now()).is_err() {
                return;
            }
        }
    });
    let end = stream.try_clone()?;
    let result = send_all(stream, shared, secret, &answers);
    // The other thread waits for answers no longer.
    let _ = end.shutdown(Shutdown::Both);
    result
}

fn send_all(
    stream: TcpStream,
    shared: &Shared,
    secret: &Arc<str>,
    answers: &Receiver<Instant>,
) -> Result<(), tungstenite::Error> {
    let gone = || io::Error::from(io::ErrorKind::TimedOut);
    let mut phone = WebSocket::from_raw_socket(stream, Role::Server, None);
    let mut told = [const { None }; ABOUT];
    let mut number = 0;
    let mut sent = VecDeque::new();
    loop {
        // First wait until there is place, then take what is the newest by then.
        while !sent.is_empty() {
            let answer = if sent.len() < ON_THEIR_WAY {
                match answers.try_recv() {
                    Err(TryRecvError::Empty) => break,
                    answer => answer.map_err(|_| gone())?,
                }
            } else {
                answers.recv_timeout(PATIENCE).map_err(|_| gone())?
            };
            if let Some(start) = sent.pop_front() {
                let way = answer.duration_since(start).as_micros();
                let way = way.min(u128::from(u32::MAX)) as u32;
                shared.way.store(way, Ordering::Relaxed);
            }
        }
        let newest = shared.after(number)?;
        if !Arc::ptr_eq(secret, &shared.secret()) {
            return Ok(());
        }
        number = newest.number;
        for (told, about) in told.iter_mut().zip(newest.about) {
            let known = told.as_ref().is_some_and(|told| Arc::ptr_eq(told, &about));
            if !known && !about.is_empty() {
                phone.write(Message::binary(about.to_vec()))?;
                *told = Some(about);
            }
        }
        sent.push_back(Instant::now());
        phone.send(Message::binary(newest.music.to_vec()))?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "abcdefghijkmnpqr";

    fn ask(server: &Server, path: &str) -> String {
        let mut stream = TcpStream::connect(server.address).unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    #[test]
    fn only_the_right_address_gets_an_answer() {
        let server = Server::start(Ipv4Addr::LOCALHOST, SECRET.into()).unwrap();
        let secret = SECRET;
        assert!(ask(&server, &format!("/{secret}")).ends_with(&page()));
        let short = &secret[..15];
        for wrong in [
            "/",
            "/music",
            &format!("/{short}"),
            &format!("/{short}/music"),
        ] {
            let answer = ask(&server, wrong);
            assert!(answer.starts_with("HTTP/1.1 404") && !answer.contains("<html"));
        }
        assert!(ask(&server, &format!("/{secret}/music")).starts_with("HTTP/1.1 400"));
        server.change_secret("rqpnmkjihgfedcba".into());
        assert!(ask(&server, &format!("/{secret}")).starts_with("HTTP/1.1 404"));
        assert!(ask(&server, "/rqpnmkjihgfedcba").ends_with(&page()));
    }

    #[test]
    fn a_phone_gets_the_song_and_the_newest_music() {
        let server = Server::start(Ipv4Addr::LOCALHOST, SECRET.into()).unwrap();
        server.tell([vec![2, 7], vec![3, 8]]);
        server.send(vec![1, 1]);
        let stream = TcpStream::connect(server.address).unwrap();
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        let link = server.link().replace("http", "ws") + "/music";
        let (mut phone, _) = tungstenite::client(link, stream).unwrap();
        let mut read = || phone.read().unwrap().into_data().to_vec();
        assert_eq!(read(), [2, 7]);
        assert_eq!(read(), [3, 8]);
        assert_eq!(read(), [1, 1]);
        assert_eq!(server.phones(), 1);
        // It doesn't answer, so only some are sent, and then the newest one.
        for number in 2..50 {
            server.send(vec![1, number]);
            thread::sleep(Duration::from_millis(2));
        }
        let seen = [read(), read()];
        assert!(seen.iter().all(|music| music[1] < 49), "{seen:?}");
        phone.send(Message::binary(vec![])).unwrap();
        assert_eq!(phone.read().unwrap().into_data().to_vec(), [1, 49]);
        assert!(server.delay() > Duration::ZERO);

        // A new secret ends the connection.
        server.change_secret("rqpnmkjihgfedcba".into());
        server.send(vec![1, 50]);
        phone.send(Message::binary(vec![])).unwrap();
        phone.send(Message::binary(vec![])).unwrap();
        while phone.read().is_ok() {}
        for number in 0..200 {
            server.send(vec![1, number]);
            thread::sleep(Duration::from_millis(5));
            if server.phones() == 0 {
                return;
            }
        }
        panic!("the phone is still counted");
    }
}
