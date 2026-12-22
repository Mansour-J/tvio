//! Gets a launcher past its first start the same way for every launcher. Welcome pages are
//! paged through, and every question or request gets the answer that shares least: "No",
//! "Don't allow", "Cancel". The remote's buttons do the work, as a person's would.

use crate::device::Device;
use crate::tools::Res;
use std::time::Duration;

fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// Answers that turn something down, in any capitalisation.
const REFUSALS: [&str; 15] = [
    "deny and don't ask again",
    "deny and don\u{2019}t ask again",
    "don't ask again",
    "cancel",
    "don't allow",
    "don\u{2019}t allow",
    "deny",
    "decline",
    "no",
    "no thanks",
    "not now",
    "skip",
    "later",
    "maybe later",
    "dismiss",
];

/// Android's key codes.
const UP: u32 = 19;
const DOWN: u32 = 20;
const LEFT: u32 = 21;
const RIGHT: u32 = 22;
const OK: u32 = 23;
const BACK: u32 = 4;

/// One thing on the screen, as Android's accessibility tree describes it.
#[derive(Debug, PartialEq)]
pub struct Node {
    pub text: String,
    pub class: String,
    pub focused: bool,
    pub checked: bool,
    /// Left, top, right, bottom.
    pub area: [i32; 4],
}

impl Node {
    fn centre(&self) -> (i32, i32) {
        ((self.area[0] + self.area[2]) / 2, (self.area[1] + self.area[3]) / 2)
    }

    fn covers(&self, (x, y): (i32, i32)) -> bool {
        (self.area[0]..=self.area[2]).contains(&x) && (self.area[1]..=self.area[3]).contains(&y)
    }

    /// How firmly it says no, if it does: "don't ask again" beats a plain "no".
    fn refusal(&self) -> Option<usize> {
        let text = self.text.trim().to_lowercase();
        REFUSALS.iter().position(|r| *r == text).map(|at| REFUSALS.len() - at)
    }

    fn refuses(&self) -> bool {
        self.refusal().is_some()
    }
}

/// What is on the screen now.
pub fn screen(d: &Device) -> Res<Vec<Node>> {
    let file = "/sdcard/tvio-screen.xml";
    let xml = d.shell(&format!("uiautomator dump {file} > /dev/null && cat {file}; rm -f {file}"))?;
    Ok(parse(&xml))
}

fn parse(xml: &str) -> Vec<Node> {
    let unescape = |s: &str| {
        s.replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&")
    };
    xml.split("<node ")
        .skip(1)
        .filter_map(|node| {
            let head = format!(" {}", node.split('>').next()?);
            let get = |key: &str| -> Option<String> {
                let start = head.find(&format!(" {key}=\""))? + key.len() + 3;
                Some(unescape(&head[start..start + head[start..].find('"')?]))
            };
            let numbers: Vec<i32> =
                get("bounds")?.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect();
            let text =
                get("text").filter(|t| !t.is_empty()).or_else(|| get("content-desc")).unwrap_or_default();
            Some(Node {
                text,
                class: get("class").unwrap_or_default(),
                focused: get("focused").as_deref() == Some("true"),
                checked: get("checked").as_deref() == Some("true"),
                area: numbers.try_into().ok()?,
            })
        })
        .collect()
}

fn key(d: &Device, code: u32) -> Res {
    d.shell(&format!("input keyevent {code}")).map(drop)
}

/// The activity in front, as Android names it: package/.Class.
pub fn front(d: &Device) -> Res<String> {
    let line = d.shell("dumpsys activity activities | grep -m1 topResumedActivity || true")?;
    Ok(line.split_whitespace().find(|w| w.contains('/')).unwrap_or("").to_string())
}

/// Moves the focus with the arrow buttons until it is on a spot, then presses OK.
fn press_on(d: &Device, spot: (i32, i32)) -> Res {
    for _ in 0..16 {
        let nodes = screen(d)?;
        let Some(focus) = nodes.iter().rfind(|n| n.focused) else {
            key(d, DOWN)?;
            continue;
        };
        if focus.covers(spot) {
            return key(d, OK);
        }
        let (x, y) = focus.centre();
        let (dx, dy) = (spot.0 - x, spot.1 - y);
        let way = match dx.abs() > dy.abs() {
            true if dx > 0 => RIGHT,
            true => LEFT,
            false if dy > 0 => DOWN,
            false => UP,
        };
        key(d, way)?;
        pause(400);
    }
    Err("cannot move the focus to the button it needs".into())
}

/// Whether a launcher's home screen is what is in front.
pub fn showing_home(d: &Device, package: &str, home: &str) -> Res<bool> {
    let class = home.split('/').nth(1).unwrap_or(home);
    let showing = front(d)?;
    Ok(showing.starts_with(&format!("{package}/")) && showing.ends_with(class))
}

/// Pages through whatever a launcher shows before its home screen, `home` being that
/// screen's activity as `package/.Class`. Returns how many questions it answered.
pub fn settle(d: &Device, package: &str, home: &str) -> Res<usize> {
    let mut answered = 0;
    d.shell(&format!("am start -W -n {home}"))?;
    let class = home.split('/').nth(1).unwrap_or(home);
    for _ in 0..30 {
        // Long enough for a page to finish arriving before anything is read from it.
        pause(2500);
        let nodes = screen(d)?;
        let showing = front(d)?;
        if let Some(no) = nodes.iter().filter(|n| n.refuses()).max_by_key(|n| n.refusal()) {
            println!("    answered {:?}", no.text);
            press_on(d, no.centre())?;
            answered += 1;
        } else if showing.starts_with(&format!("{package}/")) && showing.ends_with(class) {
            return Ok(answered);
        } else if !showing.starts_with(&format!("{package}/")) && !showing.contains("permissioncontroller") {
            // Something else came to the front: go back rather than press anything in it.
            key(d, BACK)?;
        } else {
            key(d, OK)?;
        }
    }
    Err(format!("{package} did not get to its home screen; `cargo xtask tv shot` shows where it is"))
}

/// For a launcher that starts with no apps on its screen: opens its list with `button`
/// and ticks every app in it, or as many as it takes. Returns how many it took.
pub fn add_apps(d: &Device, button: &str) -> Res<usize> {
    let unticked =
        |nodes: &[Node]| nodes.iter().filter(|n| n.class.ends_with("CheckBox") && !n.checked).count();
    let nodes = screen(d)?;
    let open = nodes.iter().find(|n| n.text.eq_ignore_ascii_case(button));
    press_on(d, open.ok_or_else(|| format!("no {button:?} on the launcher's screen"))?.centre())?;
    pause(2000);
    if d.shell("dumpsys input_method | grep -m1 mInputShown || true")?.contains("=true") {
        key(d, BACK)?;
        pause(800);
    }
    let mut ticked = 0;
    let mut last = Vec::new();
    for _ in 0..60 {
        let nodes = screen(d)?;
        let boxes: Vec<&Node> =
            nodes.iter().filter(|n| n.class.ends_with("CheckBox") && !n.checked).collect();
        // Lists like this one take touches, which are much quicker than walking the focus.
        for b in &boxes {
            let (x, y) = b.centre();
            d.shell(&format!("input tap {x} {y}"))?;
            pause(150);
        }
        if !boxes.is_empty() {
            let left = unticked(&screen(d)?);
            ticked += boxes.len() - left.min(boxes.len());
            if left == boxes.len() {
                // It takes no more: some launchers have room for only so many.
                break;
            }
        } else {
            let names: Vec<String> = nodes.into_iter().map(|n| n.text).collect();
            if names == last {
                break;
            }
            last = names;
            d.shell("input swipe 960 800 960 300 300")?;
            pause(700);
        }
    }
    // Long enough for any message about it to go away from in front of the buttons.
    pause(3500);
    let nodes = screen(d)?;
    match nodes.iter().find(|n| ["done", "save", "ok"].contains(&n.text.trim().to_lowercase().as_str())) {
        Some(done) => {
            let (x, y) = done.centre();
            d.shell(&format!("input tap {x} {y}"))?;
        }
        None => key(d, BACK)?,
    }
    pause(2000);
    Ok(ticked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_screen() {
        let xml = r#"<?xml version='1.0'?><hierarchy rotation="0"><node index="0" text="" class="android.widget.FrameLayout" content-desc="" checked="false" focused="false" bounds="[0,0][1920,1080]"><node index="1" text="Don&#39;t allow" class="android.widget.Button" content-desc="" checked="false" focused="true" bounds="[1200,860][1750,960]" /><node index="2" text="" class="android.widget.ImageView" content-desc="Next" checked="true" focused="false" bounds="[10,20][30,40]" /></node></hierarchy>"#;
        let nodes = parse(xml);
        assert_eq!(nodes.len(), 3);
        assert_eq!(nodes[1].text, "Don't allow");
        assert!(nodes[1].refuses() && nodes[1].focused && !nodes[1].checked);
        assert_eq!(nodes[1].centre(), (1475, 910));
        assert!(nodes[0].covers((1475, 910)));
        assert_eq!((nodes[2].text.as_str(), nodes[2].checked), ("Next", true));
        assert!(!nodes[0].refuses() && !nodes[2].refuses());
    }

    #[test]
    fn says_no_as_firmly_as_it_can() {
        let button = |text: &str| Node {
            text: text.into(),
            class: "android.widget.Button".into(),
            focused: false,
            checked: false,
            area: [0, 0, 1, 1],
        };
        let choices = [button("Allow"), button("Don\u{2019}t allow"), button("Deny and don't ask again")];
        let chosen = choices.iter().filter(|n| n.refuses()).max_by_key(|n| n.refusal());
        assert_eq!(chosen.map(|n| n.text.as_str()), Some("Deny and don't ask again"));
        assert!(!button("Allow").refuses() && button("NO").refuses());
    }
}
