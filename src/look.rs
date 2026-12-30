//! One look at the PC: everything that has to be asked from Windows, gathered in one place. It
//! runs on a thread of its own, so that a slow answer never holds up the window.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::kinds;
use crate::sample::{self, Details, Key, Memory, Process};
use crate::windows_open::{self, Window};
use crate::words;

/// What is known about a process from the first time it was seen.
#[derive(Clone, Debug, Default)]
pub struct First {
    pub details: Details,
    /// The chat it is for, if what started it has ended already.
    pub mark: Option<String>,
}

/// A Claude chat that is open.
#[derive(Clone, Debug, Default)]
pub struct Chat {
    pub name: String,
    pub session: String,
    pub busy: bool,
    /// When its process started: with its number, this names one chat for good.
    pub created: i64,
    /// Since when it does nothing, if the Claude app opened it and it says so itself.
    pub waiting: Option<i64>,
}

/// What a chat says about itself now, in the small file that Claude keeps about it.
pub fn chat(pid: u32, created: i64) -> Option<Chat> {
    let home = std::env::var_os("USERPROFILE")?;
    let json = std::fs::read_to_string(Path::new(&home).join(".claude").join("sessions").join(format!("{pid}.json"))).ok()?;
    Some(read_chat(&json, created))
}

fn read_chat(json: &str, created: i64) -> Chat {
    let text = |key: &str| words::json_text(json, key).unwrap_or_default();
    let status = text("status");
    // The file counts milliseconds since 1970, Windows since 1601.
    let since = words::json_number(json, "statusUpdatedAt").map(|ms| ms * 10_000 + 116_444_736_000_000_000);
    let waiting = since.filter(|_| status == "idle" && text("entrypoint") == "claude-desktop");
    Chat { name: text("name"), session: text("sessionId"), busy: status == "busy", created, waiting }
}

#[derive(Default)]
pub struct Look {
    pub all: Vec<Process>,
    pub windows: Vec<Window>,
    pub memory: Memory,
    pub processor: (u64, u64),
    pub at: i64,
    pub new: HashMap<Key, First>,
    /// Only when they were read again.
    pub chats: Option<HashMap<u32, Chat>>,
}

#[derive(Default)]
pub struct Looker {
    buffer: Vec<u64>,
    files: HashMap<String, (String, String)>,
    /// Every process seen, and whether it is a chat.
    seen: HashMap<Key, bool>,
    chats_at: i64,
}

impl Looker {
    pub fn look(&mut self) -> Look {
        let mut look = Look { all: sample::processes(&mut self.buffer), windows: windows_open::list(), memory: sample::memory(), processor: sample::processor(), at: sample::now(), ..Default::default() };
        let there: HashSet<Key> = look.all.iter().map(|p| p.key()).collect();
        self.seen.retain(|key, _| there.contains(key));
        let numbers: HashMap<u32, &Process> = look.all.iter().map(|p| (p.pid, p)).collect();
        let mut chat_is_new = false;
        for p in look.all.iter().filter(|p| !self.seen.contains_key(&p.key())).collect::<Vec<_>>() {
            let details = sample::details(p.pid, &mut self.files);
            let mark = if kinds::is_tool(&p.exe) && !has_chat_above(p, &numbers) || kinds::is_trial(&details.path.to_lowercase()) { sample::chat_of(p.pid) } else { None };
            let is_chat = kinds::is_chat(&p.exe.to_lowercase(), &details.path.to_lowercase(), &details.command.to_lowercase());
            chat_is_new |= is_chat;
            self.seen.insert(p.key(), is_chat);
            look.new.insert(p.key(), First { details, mark });
        }
        if chat_is_new || look.at - self.chats_at > 30_000_000 {
            self.chats_at = look.at;
            look.chats = Some(self.chats(&look.all));
        }
        if self.files.len() > 3000 {
            self.files.clear();
        }
        look
    }

    /// The names of the open chats and which are working, from the small files Claude keeps about them.
    fn chats(&self, all: &[Process]) -> HashMap<u32, Chat> {
        all.iter().filter(|p| self.seen.get(&p.key()) == Some(&true)).filter_map(|p| Some((p.pid, chat(p.pid, p.created)?))).collect()
    }
}

fn has_chat_above(p: &Process, numbers: &HashMap<u32, &Process>) -> bool {
    let mut at = p;
    for _ in 0..24 {
        let Some(parent) = numbers.get(&at.parent).filter(|q| q.created <= at.created && q.pid != at.pid) else { return false };
        if parent.exe.eq_ignore_ascii_case("claude.exe") {
            return true;
        }
        at = parent;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chat_says_whether_it_waits() {
        let file = |status: &str, from: &str| format!(r#"{{"pid":5,"sessionId":"abc","entrypoint":"{from}","name":"Plan","updatedAt":1,"status":"{status}","statusUpdatedAt":1798591190855}}"#);
        let c = read_chat(&file("idle", "claude-desktop"), 7);
        assert_eq!((c.name.as_str(), c.session.as_str(), c.busy, c.created), ("Plan", "abc", false, 7));
        let since = words::local(c.waiting.unwrap());
        assert_eq!((since.wYear, since.wMonth), (2026, 12));
        assert_eq!(read_chat(&file("busy", "claude-desktop"), 7).waiting, None);
        assert_eq!(read_chat(&file("something new", "claude-desktop"), 7).waiting, None, "only what is sure");
        assert_eq!(read_chat(&file("idle", "cli"), 7).waiting, None, "not one in a terminal");
        assert_eq!(read_chat("{}", 7).waiting, None);
    }
}
