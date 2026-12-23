//! Driving Tvio on another device over a byte stream, normally `adb forward`.
//!
//! Requests are one line of text, so `nc` works as a client in a pinch. Replies are
//! `ok <length>` or `err <length>`, a newline, then that many bytes.

use crate::picture::Picture;
use crate::scenario::Driver;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::time::Duration;
use tvio_core::{Key, Phase, View};

/// Name of the socket a debug build listens on, in Android's abstract namespace.
pub const SOCKET: &str = "app.tvio.devlink";

#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    Hello,
    /// One half of a button press; answered straight away.
    Key(Key, Phase),
    /// A whole press; answered once the screen is still.
    Press {
        key: Key,
        hold: bool,
    },
    View,
    /// The last thing Tvio asked the system to do, in words. Forgets it.
    Asked,
    Snap,
    /// Swaps in the made-up apps the scenarios expect, or gives the user's own back.
    Demo(bool),
    Stats,
    ResetStats,
    Config,
    SetConfig(String),
}

pub type Reply = Result<Vec<u8>, String>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hello {
    pub version: String,
    pub device: String,
    pub gpu: String,
    pub width: u32,
    pub height: u32,
    pub hz: f32,
    /// False while the screen is off or another app is in front.
    pub on_screen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameStats {
    pub frames: u32,
    pub missed: u32,
    pub typical_ms: f32,
    pub worst_ms: f32,
}

impl Request {
    pub fn parse(line: &str) -> Result<Request, String> {
        let line = line.trim_end_matches(['\r', '\n']);
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        let key = |name: &str| Key::from_name(name).ok_or_else(|| format!("unknown button {name:?}"));
        Ok(match (word, rest) {
            ("hello", "") => Request::Hello,
            ("view", "") => Request::View,
            ("asked", "") => Request::Asked,
            ("snap", "") => Request::Snap,
            ("demo", "on") => Request::Demo(true),
            ("demo", "off") => Request::Demo(false),
            ("stats", "") => Request::Stats,
            ("stats", "reset") => Request::ResetStats,
            ("config", "") => Request::Config,
            ("config", json) => Request::SetConfig(json.into()),
            ("press", name) => Request::Press { key: key(name)?, hold: false },
            ("hold", name) => Request::Press { key: key(name)?, hold: true },
            ("down", name) => Request::Key(key(name)?, Phase::Down),
            ("repeat", name) => Request::Key(key(name)?, Phase::Repeat),
            ("up", name) => Request::Key(key(name)?, Phase::Up),
            _ => return Err(format!("cannot understand {line:?}")),
        })
    }

    fn line(&self) -> String {
        match self {
            Request::Hello => "hello".into(),
            Request::View => "view".into(),
            Request::Asked => "asked".into(),
            Request::Snap => "snap".into(),
            Request::Demo(on) => format!("demo {}", if *on { "on" } else { "off" }),
            Request::Stats => "stats".into(),
            Request::ResetStats => "stats reset".into(),
            Request::Config => "config".into(),
            // Line breaks inside JSON are only ever decoration.
            Request::SetConfig(json) => format!("config {}", json.replace(['\r', '\n'], " ")),
            Request::Press { key, hold: false } => format!("press {}", key.name()),
            Request::Press { key, hold: true } => format!("hold {}", key.name()),
            Request::Key(key, phase) => {
                let phase = match phase {
                    Phase::Down => "down",
                    Phase::Repeat => "repeat",
                    Phase::Up => "up",
                };
                format!("{phase} {}", key.name())
            }
        }
    }
}

/// Answers requests from `stream` until it closes. `answer` may take its time.
pub fn serve(stream: impl Read + Write, mut answer: impl FnMut(Request) -> Reply) -> std::io::Result<()> {
    let mut stream = BufReader::new(stream);
    let mut line = String::new();
    while stream.read_line(&mut line)? > 0 {
        let reply = Request::parse(&line).and_then(&mut answer);
        let (word, body) = match &reply {
            Ok(b) => ("ok", b.as_slice()),
            Err(e) => ("err", e.as_bytes()),
        };
        let out = stream.get_mut();
        writeln!(out, "{word} {}", body.len())?;
        out.write_all(body)?;
        out.flush()?;
        line.clear();
    }
    Ok(())
}

/// Turns an answer into a reply.
pub fn json(v: &impl Serialize) -> Reply {
    serde_json::to_vec(v).map_err(|e| e.to_string())
}

/// Packs a screenshot small enough to send over wireless in a blink.
pub fn pack_picture(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = [w.to_le_bytes(), h.to_le_bytes()].concat();
    out.extend(lz4_flex::block::compress(rgba));
    out
}

fn unpack_picture(data: &[u8]) -> Result<Picture, String> {
    let (head, body) = data.split_at_checked(8).ok_or("the picture was cut short")?;
    let size = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let (w, h) = (size(&head[..4]), size(&head[4..]));
    let bytes = (w as usize).checked_mul(h as usize).and_then(|n| n.checked_mul(4));
    let bytes = bytes.filter(|n| *n <= 1 << 28).ok_or("the picture's size makes no sense")?;
    let rgba = lz4_flex::block::decompress(body, bytes).map_err(|e| format!("damaged picture: {e}"))?;
    if rgba.len() != bytes {
        return Err("the picture was cut short".into());
    }
    Ok(Picture { w, h, rgba })
}

/// The computer's end of the link. Operates the device like any other [`Driver`].
pub struct Client<S: Read + Write> {
    stream: BufReader<S>,
    size: (u32, u32),
}

impl<S: Read + Write> Client<S> {
    pub fn new(stream: S) -> Result<(Self, Hello), String> {
        let mut c = Self { stream: BufReader::new(stream), size: (0, 0) };
        let hello: Hello = c.json(&Request::Hello)?;
        c.size = (hello.width, hello.height);
        Ok((c, hello))
    }

    pub fn ask(&mut self, r: &Request) -> Reply {
        let run = |s: &mut BufReader<S>| -> std::io::Result<Reply> {
            s.get_mut().write_all(format!("{}\n", r.line()).as_bytes())?;
            s.get_mut().flush()?;
            let mut head = String::new();
            if s.read_line(&mut head)? == 0 {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            let (word, len) = head.trim_end().split_once(' ').unwrap_or(("", ""));
            let len: usize = len.parse().map_err(|_| std::io::ErrorKind::InvalidData)?;
            let mut body = vec![0; len];
            s.read_exact(&mut body)?;
            Ok(if word == "ok" { Ok(body) } else { Err(String::from_utf8_lossy(&body).into_owned()) })
        };
        run(&mut self.stream).unwrap_or_else(|e| Err(format!("lost the connection to Tvio: {e}")))
    }

    pub fn json<T: serde::de::DeserializeOwned>(&mut self, r: &Request) -> Result<T, String> {
        let body = self.ask(r)?;
        serde_json::from_slice(&body).map_err(|e| format!("odd reply to {:?}: {e}", r.line()))
    }
}

impl<S: Read + Write> Driver for Client<S> {
    fn press(&mut self, key: Key, hold: bool) -> Result<(), String> {
        self.ask(&Request::Press { key, hold }).map(drop)
    }

    fn tap(&mut self, key: Key) -> Result<(), String> {
        self.ask(&Request::Key(key, Phase::Down))?;
        self.ask(&Request::Key(key, Phase::Up))?;
        std::thread::sleep(Duration::from_millis(60));
        Ok(())
    }

    fn wait(&mut self, seconds: f64) -> Result<u32, String> {
        self.ask(&Request::ResetStats)?;
        std::thread::sleep(Duration::from_secs_f64(seconds));
        let stats: FrameStats = self.json(&Request::Stats)?;
        Ok(stats.frames)
    }

    fn view(&mut self) -> Result<View, String> {
        self.json(&Request::View)
    }

    fn launched(&mut self) -> Result<Option<String>, String> {
        self.json(&Request::Asked)
    }

    fn picture(&mut self) -> Result<Picture, String> {
        unpack_picture(&self.ask(&Request::Snap)?)
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Headless, Scenario};
    use std::net::{TcpListener, TcpStream};

    /// A far end that has already said everything it is going to say.
    struct Canned(std::io::Cursor<Vec<u8>>, Vec<u8>);

    impl Read for Canned {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.0.read(buf)
        }
    }

    impl Write for Canned {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.1.write(buf)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn canned(says: &str) -> Client<Canned> {
        let far = Canned(std::io::Cursor::new(says.into()), Vec::new());
        Client { stream: BufReader::new(far), size: (0, 0) }
    }

    #[test]
    fn a_far_end_that_breaks_off_or_talks_nonsense_is_reported() {
        assert!(canned("").view().unwrap_err().starts_with("lost the connection"));
        assert!(canned("what?\n").view().unwrap_err().starts_with("lost the connection"));
        assert!(canned("ok 9\n{").view().unwrap_err().starts_with("lost the connection"));
        assert!(canned("ok 2\n{}").view().unwrap_err().starts_with("odd reply to \"view\""));
        assert_eq!(canned("err 4\nbusy").view().unwrap_err(), "busy");
    }

    #[test]
    fn leaving_it_alone_counts_the_frames_it_drew() {
        let stats =
            serde_json::to_string(&FrameStats { frames: 7, missed: 0, typical_ms: 0.0, worst_ms: 0.0 })
                .unwrap();
        let mut c = canned(&format!("ok 0\nok {}\n{stats}", stats.len()));
        assert_eq!(c.wait(0.0), Ok(7));
        assert_eq!(c.stream.get_ref().1, b"stats reset\nstats\n");
    }

    #[test]
    fn a_picture_that_ends_early_is_refused() {
        let mut p = pack_picture(1, 1, &[1, 2, 3, 4]);
        assert!(unpack_picture(&p).is_ok());
        // Says it is larger than what follows.
        p[0] = 2;
        assert_eq!(unpack_picture(&p).err().unwrap(), "the picture was cut short");
        assert_eq!(unpack_picture(&p[..5]).err().unwrap(), "the picture was cut short");
    }

    /// A headless launcher at the far end of a real socket.
    fn far_away() -> TcpStream {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut d = Headless::new(640, 360);
            let _ = serve(stream, |r| match r {
                Request::Hello => json(&Hello {
                    version: "1".into(),
                    device: "Télé 📺".into(),
                    gpu: String::new(),
                    width: 640,
                    height: 360,
                    hz: 60.0,
                    on_screen: true,
                }),
                Request::Press { key, hold } => d.press(key, hold).map(|()| Vec::new()),
                Request::View => json(&d.view()?),
                Request::Asked => json(&d.launched()?),
                Request::Snap => d.picture().map(|p| pack_picture(p.w, p.h, &p.rgba)),
                _ => Err("not here".into()),
            });
        });
        TcpStream::connect(address).unwrap()
    }

    #[test]
    fn a_scenario_plays_the_same_over_the_link() {
        let (mut c, hello) = Client::new(far_away()).unwrap();
        assert_eq!((hello.device.as_str(), c.size()), ("Télé 📺", (640, 360)));
        let s = "press down\npress down\nexpect focus \"Cabin\"\nhold ok\nexpect panel \"Cabin\"\npress back\npress ok\nexpect asked \"launch cabin\"\nsnap end";
        let play = |d: &mut dyn Driver| {
            let mut got = None;
            Scenario::parse("s", s)
                .unwrap()
                .run(d, &mut |_, p| {
                    got = Some(p);
                    Ok(())
                })
                .unwrap();
            got.unwrap()
        };
        assert!(play(&mut c) == play(&mut Headless::new(640, 360)), "pictures differ");
        assert_eq!(c.ask(&Request::Stats).unwrap_err(), "not here");
        // An error is an answer, not the end of the conversation.
        assert_eq!(c.view().unwrap().screen, "home");
    }

    #[test]
    fn requests_survive_the_trip() {
        let all = [
            Request::Hello,
            Request::Key(Key::Digit(4), Phase::Repeat),
            Request::Press { key: Key::PageDown, hold: true },
            Request::View,
            Request::Asked,
            Request::Snap,
            Request::Demo(true),
            Request::Stats,
            Request::ResetStats,
            Request::Config,
            Request::SetConfig("{\"a\": 1}".into()),
        ];
        for r in all {
            assert_eq!(Request::parse(&r.line()).as_ref(), Ok(&r));
        }
        assert!(Request::parse("press sideways").is_err() && Request::parse("").is_err());
    }

    #[test]
    fn damaged_pictures_are_refused() {
        let good = pack_picture(4, 2, &[9; 32]);
        assert_eq!(unpack_picture(&good).unwrap().rgba, [9; 32]);
        assert!(unpack_picture(&good[..good.len() - 1]).is_err());
        assert!(unpack_picture(&good[..5]).is_err());
        assert!(unpack_picture(&[255; 40]).is_err());
    }
}
