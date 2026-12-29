//! Which app a process belongs to, and what that app is, in plain words.

use std::collections::HashMap;

use crate::sample::{Details, Key, Process};

/// Whether closing something is a good idea.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Safe {
    /// Closing it does no harm.
    Yes,
    /// It can be closed, at a price.
    Careful,
    /// Windows, or this app itself, needs it.
    Never,
}

/// What is known about an app.
#[derive(Clone, Copy, Debug)]
pub struct App {
    pub id: &'static str,
    pub name: &'static str,
    pub what: &'static str,
    pub safe: Safe,
    pub why: &'static str,
}

const fn app(id: &'static str, name: &'static str, what: &'static str, safe: Safe, why: &'static str) -> App {
    App { id, name, what, safe, why }
}

use Safe::{Careful, Never, Yes};

pub const WINDOWS: App = app("windows", "Windows and the rest", "What Windows needs to run, and memory that programs share.", Never, "Closing these can freeze the PC or sign you out.");
pub const CLAUDE: App = app("claude", "Claude", "The Claude app and the chats you have open. A chat that only waits still holds about 0.2 GB.", Careful, "Chats that are working stop. What was said is saved.");
pub const WORK: App = app("work", "Work for a chat", "Programs a Claude chat started: builds, tests and commands.", Careful, "No saved files are lost, but the chat has to do this work again.");
pub const OFFHAND: App = app("offhand", "Offhand", "Your voice helper. Most of its memory is the model that turns speech into text.", Yes, "It stops listening until you open it again.");

const APPS: &[(&[&str], App)] = &[
    (&["chrome.exe"], app("chrome", "Chrome", "Your browser. Each tab and extension runs as a program of its own, so one window looks like many.", Careful, "What plays or loads stops. Text you typed into pages can be lost.")),
    (&["msedge.exe"], app("edge", "Edge", "Microsoft's browser. It can stay in the background after its window is closed.", Careful, "Text you typed into pages can be lost.")),
    (&["firefox.exe"], app("firefox", "Firefox", "A browser. Each tab runs as a program of its own.", Careful, "Text you typed into pages can be lost.")),
    (&["chatgpt.exe", "codex.exe", "codex-computer-use-swift.exe", "codex-chrome-native-host.exe"], app("chatgpt", "ChatGPT", "The ChatGPT app with Codex.", Careful, "A task it is working on stops.")),
    (&["codex-windows-sandbox-service.exe"], app("codexservice", "Codex helper service", "Lets Codex run commands in a safe place. Windows starts it.", Never, "Windows runs it as a service and starts it again.")),
    (&["cowork-svc.exe"], app("claudeservice", "Claude helper service", "Lets Claude run work in a safe place. Windows starts it.", Never, "Windows runs it as a service and starts it again.")),
    (&["macbar.exe", "limani.exe"], app("macbar", "Macbar", "Your Dock, menu bar and Spotlight.", Careful, "The Dock and menu bar go away until you open it again.")),
    (&["alt-q.exe"], app("altq", "Alt + Q", "Closes the window in front when you press Alt + Q.", Yes, "Alt + Q stops working until you sign in again.")),
    (&["squiggle.exe"], app("squiggle", "Squiggle", "Your trackpad gestures.", Yes, "Gestures stop until you open it again.")),
    (&["activity.exe"], app("activity", "Activity", "This app.", Never, "Close its window instead.")),
    (&["spotify.exe"], app("spotify", "Spotify", "Music.", Yes, "The music stops.")),
    (&["onedrive.exe", "onedrive.sync.service.exe", "filecoauth.exe"], app("onedrive", "OneDrive", "Keeps your OneDrive folders the same here and online.", Yes, "Files stop syncing until it starts again.")),
    (&["phoneexperiencehost.exe", "crossdeviceservice.exe", "crossdeviceresume.exe", "yourphone.exe", "yourphoneappproxy.exe"], app("phonelink", "Phone Link", "Connects your phone: messages, calls and photos.", Yes, "Phone messages stop showing until it starts again.")),
    (&["winword.exe"], app("word", "Word", "Documents.", Careful, "It asks about changes you haven't saved.")),
    (&["excel.exe"], app("excel", "Excel", "Spreadsheets.", Careful, "It asks about changes you haven't saved.")),
    (&["powerpnt.exe"], app("powerpoint", "PowerPoint", "Presentations.", Careful, "It asks about changes you haven't saved.")),
    (&["outlook.exe", "olk.exe"], app("outlook", "Outlook", "Mail and calendar.", Careful, "A message you are writing can be lost.")),
    (&["officeclicktorun.exe", "officec2rclient.exe", "appvshnotify.exe"], app("officeupdate", "Office updates", "Keeps Word, Excel and PowerPoint up to date.", Never, "Windows runs it as a service and starts it again.")),
    (&["kicad.exe", "eeschema.exe", "pcbnew.exe"], app("kicad", "KiCad", "Circuit diagrams and boards.", Careful, "It asks about changes you haven't saved.")),
    (&["ltspice.exe"], app("ltspice", "LTspice", "Circuit simulation.", Careful, "A simulation that runs stops.")),
    (&["arduino ide.exe", "arduino-cli.exe", "arduino-language-server.exe"], app("arduino", "Arduino IDE", "Writes programs and puts them on your board.", Careful, "It asks about changes you haven't saved.")),
    (&["windowsterminal.exe", "openconsole.exe"], app("terminal", "Terminal", "Windows with a command line in them.", Careful, "What runs in it stops.")),
    (&["snippingtool.exe"], app("snipping", "Snipping Tool", "Screenshots. Copies can stay in the background after you use it.", Careful, "A screenshot you haven't saved is lost.")),
    (&["fpilot.exe", "file pilot.exe", "filepilot.exe"], app("filepilot", "File Pilot", "A fast file manager.", Yes, "Your files aren't changed.")),
    (&["tailscaled.exe", "tailscale-ipn.exe", "tailscale.exe"], app("tailscale", "Tailscale", "Connects your own devices to each other from anywhere.", Careful, "You can't reach this PC from your other devices until it runs again.")),
    (&["sunshine.exe", "sunshinesvc.exe"], app("sunshine", "Sunshine", "Lets you use this PC from another screen.", Careful, "You can't connect to this PC with Moonlight until it runs again.")),
    (&["remoting_host.exe", "remoting_desktop.exe", "remoting_network.exe"], app("remotedesktop", "Chrome Remote Desktop", "Lets you use this PC from another device.", Careful, "You can't connect to this PC until it runs again.")),
    (&["workloadssessionhost.exe", "workloadssessionmanager.exe", "clicktodo.exe", "aixhost.exe"], app("windowsai", "Windows AI features", "Models that Windows keeps ready for Click to Do, search and Settings.", Never, "Windows starts them again. Restarting the PC clears them.")),
    (&["msmpeng.exe", "mpdefendercoreservice.exe", "nissrv.exe", "securityhealthservice.exe", "securityhealthsystray.exe", "smartscreen.exe", "mpcmdrun.exe", "defendersessionhelper.exe"], app("security", "Windows Security", "Checks files and downloads for viruses. It is your only antivirus.", Never, "Your PC would be without protection.")),
    (&["searchindexer.exe", "searchprotocolhost.exe", "searchfilterhost.exe", "searchhost.exe"], app("search", "Windows Search", "Keeps the list that makes searching for files fast.", Never, "Windows starts it again.")),
    (&["widgetboard.exe", "widgetservice.exe", "widgets.exe", "microsoftstartfeedprovider.exe"], app("widgets", "Widgets", "News and weather from the taskbar.", Yes, "It can come back the next time you sign in.")),
    (&["mixedrealitylinksvc.exe"], app("mixedreality", "Mixed Reality Link", "Connects a headset to this PC. Windows starts it.", Never, "Windows runs it as a service and starts it again.")),
    (&["systemsettings.exe"], app("settings", "Settings", "Windows' settings.", Yes, "Nothing is lost.")),
    (&["taskmgr.exe"], app("taskmgr", "Task Manager", "Windows' own list of programs.", Yes, "Nothing is lost.")),
    (&["notepad.exe"], app("notepad", "Notepad", "Plain text.", Careful, "It keeps what you typed for next time, but check.")),
    (&["code.exe"], app("vscode", "Visual Studio Code", "Edits code.", Careful, "It asks about changes you haven't saved.")),
    (&["steam.exe", "steamwebhelper.exe", "steamservice.exe"], app("steam", "Steam", "Games.", Careful, "A download or game stops.")),
    (&["discord.exe"], app("discord", "Discord", "Voice and chat.", Yes, "You leave a call you are in.")),
    (&["moonlight.exe"], app("moonlight", "Moonlight", "Shows another PC's screen here.", Yes, "The connection ends.")),
];

/// Helpers that came with the PC, by the company their files name.
const MAKERS: &[(&str, App)] = &[
    ("hp inc", app("hp", "HP helpers", "HP's own programs: special keys, updates and checks of the PC.", Careful, "Special keys can stop working until you restart.")),
    ("hewlett", app("hp2", "HP helpers", "HP's own programs: special keys, updates and checks of the PC.", Careful, "Special keys can stop working until you restart.")),
    ("advanced micro devices", app("amd", "AMD graphics", "Runs the graphics chip and watches over the processor.", Never, "The screen can go black for a moment.")),
    ("realtek", app("realtek", "Realtek sound and network", "Drives the speakers, the microphone and Bluetooth.", Never, "Sound or Bluetooth can stop working until you restart.")),
    ("synaptics", app("touchpad", "Touchpad", "Turns touches on the touchpad into movement and clicks.", Never, "The touchpad can stop working until you restart.")),
    ("mcafee", app("mcafee", "McAfee, left over", "It was uninstalled. Restarting the PC removes what is left.", Never, "Restart the PC instead.")),
];

/// Parts of Windows that are apps of their own: you open them, and you can close them.
const OPENED: &[&str] = &["mstsc.exe", "regedit.exe", "mmc.exe", "perfmon.exe", "resmon.exe", "charmap.exe", "osk.exe", "magnify.exe", "narrator.exe", "control.exe", "winver.exe", "cleanmgr.exe", "dfrgui.exe", "msinfo32.exe", "mspaint.exe", "calc.exe", "write.exe", "psr.exe", "quickassist.exe", "hh.exe"];

/// Programs that belong to Windows itself, wherever they were started from.
const SYSTEM: &[&str] = &[
    "", "system", "registry", "memory compression", "secure system", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe", "lsaiso.exe", "svchost.exe", "fontdrvhost.exe", "dwm.exe", "explorer.exe", "sihost.exe", "taskhostw.exe", "runtimebroker.exe", "startmenuexperiencehost.exe",
    "tabtip.exe", "tabtip32.exe", "shellexperiencehost.exe", "shellhost.exe", "textinputhost.exe", "ctfmon.exe", "applicationframehost.exe", "dllhost.exe", "conhost.exe", "backgroundtaskhost.exe", "spoolsv.exe", "audiodg.exe", "wudfhost.exe", "wmiprvse.exe", "unsecapp.exe", "dashost.exe", "lockapp.exe", "logonui.exe", "userinit.exe", "consent.exe", "vmcompute.exe",
    "vmms.exe", "vmmem", "wslservice.exe", "trustedinstaller.exe", "tiworker.exe", "mousocoreworker.exe", "usoclient.exe", "sppsvc.exe", "sgrmbroker.exe", "ngciso.exe", "rundll32.exe", "werfault.exe", "compattelrunner.exe", "system idle process", "useroobebroker.exe", "aggregatorhost.exe", "wlanext.exe", "searchapp.exe", "appactions.exe",
    "crossdeviceresumehost.exe", "microsoft.cmdpal.exe", "monotificationux.exe", "wermgr.exe", "gamebarpresencewriter.exe", "gameinputredistservice.exe", "gameinputsvc.exe", "msdtc.exe", "alg.exe", "locator.exe", "vssvc.exe", "wmiapsrv.exe", "wbengine.exe", "sdiagnhost.exe", "msiexec.exe", "appidcertstorecheck.exe",
];

/// Small tools that belong to whatever started them.
const TOOLS: &[&str] = &[
    "conhost.exe", "openconsole.exe", "cmd.exe", "powershell.exe", "pwsh.exe", "bash.exe", "sh.exe", "node.exe", "python.exe", "pythonw.exe", "py.exe", "deno.exe", "bun.exe", "npm.exe", "git.exe", "git-remote-https.exe", "gh.exe", "rg.exe", "grep.exe", "sed.exe", "awk.exe", "gawk.exe", "find.exe", "sleep.exe", "timeout.exe", "tail.exe", "head.exe", "cat.exe", "cut.exe", "sort.exe",
    "wc.exe", "tr.exe", "mkdir.exe", "rm.exe", "cp.exe", "mv.exe", "ls.exe", "env.exe", "perl.exe", "cargo.exe", "rustc.exe", "rustup.exe", "link.exe", "cl.exe", "rc.exe", "mspdbsrv.exe", "vctip.exe", "csc.exe", "taskkill.exe", "tasklist.exe", "curl.exe", "ssh.exe", "robocopy.exe", "chcp.com", "wscript.exe", "cscript.exe", "winget.exe", "tar.exe", "7z.exe", "ffmpeg.exe", "xargs.exe", "tee.exe", "touch.exe", "basename.exe", "dirname.exe", "date.exe", "uniq.exe", "ps.exe", "clang-cl.exe", "lld-link.exe", "build-script-build.exe", "claude.exe",
];

/// Where a process belongs.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// An app from the list above.
    Known(&'static str),
    /// Work started by the Claude chat whose process this is, or by one that has ended (0, 0).
    Work(Key),
    /// Another program, by its path in lower case.
    Other(String),
}

pub fn known(id: &str) -> Option<&'static App> {
    [&WINDOWS, &CLAUDE, &WORK, &OFFHAND].into_iter().find(|a| a.id == id).or_else(|| APPS.iter().map(|(_, a)| a).chain(MAKERS.iter().map(|(_, a)| a)).find(|a| a.id == id))
}

/// One process with what is needed to place it.
pub struct Seen<'a> {
    pub process: &'a Process,
    pub details: &'a Details,
}

/// A Claude chat: the command-line program that the app, a terminal or anything else runs for it.
pub fn is_chat(exe: &str, path: &str, command: &str) -> bool {
    exe == "claude.exe" && !path.contains(r"\windowsapps\claude_") && !command.contains("--type=") && !command.contains("--ant-search-server")
}

/// Offhand as it is installed, not a copy that a chat is testing.
fn is_offhand(exe: &str, path: &str, command: &str) -> bool {
    let trial = path.contains(r"\temp\") || command.contains(r"\temp\claude\") || command.contains(r"\test\");
    !trial && (exe.starts_with("offhand-") || (exe == "node.exe" && command.contains(r"\offhand\") && ["offhand.js", "ears.js", "server.js", "voice.js"].iter().any(|f| command.contains(f))))
}

/// A program built just now, lying in a chat's temporary folder, or a browser made for tests:
/// not an installed app, whatever its name.
pub fn is_trial(path: &str) -> bool {
    [r"\target\", r"\temp\claude\", r"\temp\offhand-", r"\.cache\puppeteer\", r"\ms-playwright\"].iter().any(|p| path.contains(p))
}

fn low(s: &Seen) -> (String, String, String) {
    (s.process.exe.to_lowercase(), s.details.path.to_lowercase(), s.details.command.to_lowercase())
}

/// What started a process, if that still runs. The number of an ended one may belong to a newer
/// process now.
fn parent<'m, 's>(p: &Process, all: &'m HashMap<u32, Seen<'s>>) -> Option<&'m Seen<'s>> {
    all.get(&p.parent).filter(|q| q.process.pid != p.pid && q.process.pid != 0 && q.process.created <= p.created)
}

/// The chat that a process works for, however far up. The key that opens Offhand is an end:
/// what it opens is really in use, even if a chat put the key in place.
fn chat_above(p: &Process, all: &HashMap<u32, Seen>) -> Option<Key> {
    let mut at = parent(p, all)?;
    for _ in 0..24 {
        let (exe, path, command) = low(at);
        if exe == "offhand-key.exe" {
            return None;
        }
        if is_chat(&exe, &path, &command) {
            return match place(at.process.pid, all) {
                Place::Known("offhand") => None,
                Place::Work(chat) => Some(chat),
                _ => Some(at.process.key()),
            };
        }
        at = parent(at.process, all)?;
    }
    None
}

/// Offhand, or a chat that tries it out.
fn offhand(p: &Process, all: &HashMap<u32, Seen>) -> Place {
    if p.exe.eq_ignore_ascii_case("offhand-key.exe") {
        return Place::Known("offhand");
    }
    chat_above(p, all).map_or(Place::Known("offhand"), Place::Work)
}

/// Finds the place of every process. `all` is every process by its number.
///
/// Quitting an app ends everything in its place. So a process only joins an app when it is a
/// helper of it, and what nobody can name stays apart.
pub fn place(pid: u32, all: &HashMap<u32, Seen>) -> Place {
    if pid == std::process::id() {
        return Place::Known("activity");
    }
    let Some(me) = all.get(&pid) else { return Place::Known("windows") };
    let (exe, path, command) = low(me);
    if exe != "conhost.exe" && exe != "rundll32.exe" && SYSTEM.contains(&exe.as_str()) {
        return Place::Known("windows");
    }
    let trial = is_trial(&path);
    if is_offhand(&exe, &path, &command) {
        return offhand(me.process, all);
    }
    if !trial && let Some(id) = own(&exe, &path, &command) {
        return Place::Known(id);
    }
    // Look at who started it, and who started that, for something that names it.
    let tool = TOOLS.contains(&exe.as_str());
    let mut top = me;
    for _ in 0..24 {
        let Some(up) = parent(top.process, all) else { break };
        let (exe_up, path_up, command_up) = low(up);
        if is_offhand(&exe_up, &path_up, &command_up) {
            return if tool || trial { offhand(up.process, all) } else { other(&exe, &path, &command) };
        }
        if is_chat(&exe_up, &path_up, &command_up) {
            let chat = place(up.process.pid, all);
            return match chat {
                // A chat that Offhand, or a test of it, runs for itself is part of that.
                Place::Known("offhand") | Place::Work(_) if tool || trial => chat,
                // The chat's own search helper is part of the chat.
                _ if exe == "claude.exe" => Place::Known("claude"),
                _ if tool || trial => Place::Work(up.process.key()),
                _ => other(&exe, &path, &command),
            };
        }
        // What a file manager opens is not a part of it.
        if tool && !is_trial(&path_up) && let Some(id) = own(&exe_up, &path_up, &command_up) && id != "filepilot" {
            return Place::Known(id);
        }
        if exe_up != "conhost.exe" && SYSTEM.contains(&exe_up.as_str()) {
            break;
        }
        top = up;
    }
    if exe == "claude.exe" {
        return Place::Known("claude");
    }
    // Only what lies in a chat's own temporary folder is left over from one. Something in any
    // other build folder can be yours.
    if path.contains(r"\temp\claude\") || path.contains(r"\temp\offhand-") || command.contains(r"\temp\claude\") {
        return Place::Work((0, 0));
    }
    if exe == "conhost.exe" || exe == "rundll32.exe" {
        return Place::Known("windows");
    }
    // Two command lines are two things, though the program is the same.
    if tool {
        return Place::Other(format!("tool:{}:{}:{}", top.process.exe.to_lowercase(), top.process.pid, top.process.created));
    }
    let company = me.details.company.to_lowercase();
    if let Some((_, a)) = MAKERS.iter().find(|(maker, _)| company.contains(maker)) {
        return Place::Known(if a.id == "hp2" { "hp" } else { a.id });
    }
    // Services that Windows doesn't tell more about than their name.
    if company.is_empty() && path.is_empty() {
        let starts = |s: &[&str]| s.iter().any(|s| exe.starts_with(s));
        let id = if starts(&["hp", "sysinfocap", "apphelpercap", "networkcap", "diagscap", "touchpointanalytics"]) { "hp" } else if starts(&["rtk", "realtek"]) { "realtek" } else if starts(&["amd", "atie"]) { "amd" } else if starts(&["syntp"]) { "touchpad" } else { "" };
        if let Some((_, a)) = MAKERS.iter().find(|(_, a)| a.id == id) {
            return Place::Known(a.id);
        }
    }
    if path.starts_with(r"c:\windows\") && company.contains("microsoft") && !OPENED.contains(&exe.as_str()) {
        return Place::Known("windows");
    }
    other(&exe, &path, &command)
}

/// A command line or a script, whoever made it.
pub fn is_tool(exe: &str) -> bool {
    TOOLS.contains(&exe.to_lowercase().as_str())
}

/// Whether a place found this way may still be wrong: a tool or a test whose starter has ended.
pub fn unsure(process: &Process, details: &Details, place: &Place) -> bool {
    match place {
        Place::Work((0, 0)) => true,
        Place::Other(_) => is_tool(&process.exe) || is_trial(&details.path.to_lowercase()),
        _ => false,
    }
}

fn other(exe: &str, path: &str, command: &str) -> Place {
    let name = if path.is_empty() { exe } else { path };
    // Web pages inside another app belong to that one, not to all such pages.
    Place::Other(match web_host(exe, command) {
        Some(host) => format!("{name}|{host}"),
        None => name.to_string(),
    })
}

/// The app that shows web pages with Windows' built-in browser, by its program's name.
pub fn web_host(exe: &str, command: &str) -> Option<String> {
    if !exe.eq_ignore_ascii_case("msedgewebview2.exe") {
        return None;
    }
    let command = command.to_lowercase();
    Some(command.split("--webview-exe-name=").nth(1).and_then(|r| r.split([' ', '"']).next()).unwrap_or_default().to_string())
}

/// The app a program is by its own name, path and command line.
fn own(exe: &str, path: &str, command: &str) -> Option<&'static str> {
    let listed = |name: &str| APPS.iter().find(|(names, _)| names.contains(&name)).map(|(_, a)| a.id);
    if exe == "claude.exe" {
        // Claude in a terminal or run by another program is placed by what started it.
        return path.contains(r"\windowsapps\claude_").then_some("claude");
    }
    if let Some(host) = web_host(exe, command) {
        return match host.as_str() {
            "searchhost.exe" => Some("search"),
            "widgetboard.exe" | "widgets.exe" => Some("widgets"),
            _ => listed(&host),
        };
    }
    if exe == "node.exe" && path.contains("openai.codex") {
        return Some("chatgpt");
    }
    // Other browsers are made from the same program and keep its name.
    if exe == "chrome.exe" && !path.is_empty() && !path.contains(r"\google\chrome") {
        return None;
    }
    listed(exe)
}

/// What one program inside an app is, in a few words.
pub fn part(exe: &str, details: &Details) -> String {
    let name = exe.to_lowercase();
    let command = details.command.to_lowercase();
    let has = |s: &str| command.contains(s);
    let plain = match name.as_str() {
        "rustc.exe" => return match command.split("--crate-name ").nth(1).and_then(|r| r.split(' ').next()) {
            Some(what) => format!("Compiler, on \u{201C}{what}\u{201D}"),
            None => "Compiler".into(),
        },
        "cargo.exe" => if has(" test") { "Rust tests" } else { "Rust build" },
        "link.exe" | "lld-link.exe" => "Puts a program together",
        "conhost.exe" | "openconsole.exe" => "Command window",
        "bash.exe" | "sh.exe" | "cmd.exe" | "powershell.exe" | "pwsh.exe" => "Commands",
        "timeout.exe" => "Time limit for a command",
        "sleep.exe" => "Waits",
        "svchost.exe" => "Windows service",
        "memory compression" => "Squeezed memory",
        "" => "Idle",
        "explorer.exe" => "Desktop and folders",
        "dwm.exe" => "Draws the windows",
        "taskmgr.exe" => "Task Manager",
        "claude.exe" if has("--ant-search-server") => "File search for a chat",
        "claude.exe" if is_chat(&name, &details.path.to_lowercase(), &command) => "Chat",
        "node.exe" if has("ears.js") => "Speech to text",
        "node.exe" if has("offhand.js") => "Offhand",
        "node.exe" if has("desktop-commander") => "Desktop Commander",
        _ if has("--type=renderer") && has("--extension-process") => "Extension",
        _ if has("--type=renderer") => "Page",
        _ if has("--type=gpu-process") => "Graphics",
        _ if has("networkservice") => "Network",
        _ if has("audioservice") => "Sound",
        _ if has("--type=utility") => "Helper",
        _ if has("--type=crashpad-handler") => "Error reports",
        _ if !details.description.is_empty() => details.description.as_str(),
        _ => exe.strip_suffix(".exe").unwrap_or(exe),
    };
    plain.to_string()
}

/// A name for a program that isn't in the list, from its own file.
pub fn name_of(exe: &str, details: &Details) -> String {
    let given = details.description.trim();
    let bare = exe.strip_suffix(".exe").or_else(|| exe.strip_suffix(".EXE")).unwrap_or(exe);
    if given.is_empty() || given.len() > 48 || given.to_lowercase().ends_with(".exe") {
        let mut letters = bare.chars();
        return letters.next().map(|c| c.to_uppercase().collect::<String>() + letters.as_str()).unwrap_or_else(|| "Unknown".into());
    }
    given.to_string()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A made-up PC with a chat that builds something, a voice helper and a browser.
    pub fn night() -> Vec<(Process, Details)> {
        let p = |pid: u32, parent: u32, exe: &str, created: i64, path: &str, command: &str| {
            (Process { pid, parent, exe: exe.into(), created, private: 1 << 20, working: 2 << 20, cpu: 0 }, Details { path: path.into(), command: command.into(), ..Default::default() })
        };
        let claude = r"C:\Program Files\WindowsApps\Claude_20.3155.2.0_x64__pzs8sxrjxfjjc\app\Claude.exe";
        let cli = r"C:\Users\me\AppData\Local\Claude-Data\x\claude-code\2.1.358\30b9\claude.exe";
        vec![
            p(4, 0, "System", 1, "", ""),
            p(1892, 4, "services.exe", 2, "", ""),
            p(1212, 1892, "svchost.exe", 3, r"C:\Windows\System32\svchost.exe", ""),
            p(21464, 9, "explorer.exe", 10, r"C:\Windows\explorer.exe", ""),
            p(26412, 21464, "Claude.exe", 20, claude, claude),
            p(26804, 26412, "Claude.exe", 21, claude, "Claude.exe --type=renderer"),
            p(29664, 26412, "claude.exe", 30, cli, "claude.exe --output-format stream-json --verbose"),
            p(33516, 29664, "claude.exe", 31, cli, "rg --ant-search-server"),
            p(100, 29664, "bash.exe", 40, r"C:\Program Files\Git\bin\bash.exe", "bash -c x"),
            p(101, 100, "cargo.exe", 41, r"C:\Users\me\.cargo\bin\cargo.exe", "cargo.exe test -j 4 --release"),
            p(102, 101, "rustc.exe", 42, r"C:\Users\me\.rustup\x\bin\rustc.exe", "rustc.exe --crate-name windows --edition=2024"),
            p(103, 101, "macbar-1a2b.exe", 43, r"C:\Users\me\AppData\Local\Temp\claude\s\2\scratchpad\a1\target\test\deps\macbar-1a2b.exe", "macbar-1a2b.exe"),
            p(9792, 5000, "offhand-key.exe", 25, r"C:\Users\me\.offhand\programs\offhand-key.exe", ""),
            p(20740, 9792, "cmd.exe", 50, r"C:\Windows\System32\cmd.exe", "cmd /k offhand.cmd"),
            p(20476, 20740, "node.exe", 51, r"C:\Program Files\nodejs\node.exe", r"node.exe C:\Users\me\Projects\offhand\windows\windows\offhand.js"),
            p(12640, 20476, "node.exe", 52, r"C:\Program Files\nodejs\node.exe", r"node.exe C:\Users\me\Projects\offhand\windows\windows\ears.js"),
            p(7284, 20476, "claude.exe", 53, r"C:\Users\me\AppData\Local\Microsoft\WinGet\Packages\Anthropic\claude.exe", "claude.exe --print --output-format stream-json"),
            p(32408, 7284, "node.exe", 54, r"C:\Program Files\nodejs\node.exe", r"node.exe C:\Users\me\Projects\offhand\windows\windows\server.js --serve"),
            p(17876, 26412, "claude.exe", 30, cli, "claude.exe --output-format stream-json"),
            p(200, 17876, "node.exe", 60, r"C:\Program Files\nodejs\node.exe", r"node.exe C:\Users\me\AppData\Local\Temp\claude\s\1\wt\windows\test\launcher-test.js"),
            p(201, 200, "node.exe", 61, r"C:\Program Files\nodejs\node.exe", r"node.exe C:\Users\me\AppData\Local\Temp\claude\s\1\wt\windows\offhand.js"),
            p(300, 17876, "bash.exe", 62, r"C:\Program Files\Git\bin\bash.exe", ""),
            p(301, 300, "squiggle.exe", 63, r"C:\Users\me\Projects\squiggle\windows\target\debug\squiggle.exe", ""),
            p(302, 301, "Spotify.exe", 64, r"C:\Users\me\AppData\Local\Temp\claude\s\5\scratchpad\stage\Spotify.exe", ""),
            p(29428, 21464, "chrome.exe", 15, r"C:\Program Files\Google\Chrome\Application\chrome.exe", "chrome.exe"),
            p(30584, 29428, "chrome.exe", 16, r"C:\Program Files\Google\Chrome\Application\chrome.exe", "chrome.exe --type=renderer"),
            p(5548, 1892, "MsMpEng.exe", 5, "", ""),
            p(17200, 1212, "WorkloadsSessionHost.exe", 70, "", ""),
            p(25944, 2628, "msedgewebview2.exe", 12, r"C:\Program Files (x86)\Microsoft\EdgeWebView\x\msedgewebview2.exe", "msedgewebview2.exe --embedded-browser-webview=1 --webview-exe-name=SearchHost.exe"),
            p(400, 21464, "powershell.exe", 80, r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", "powershell"),
            p(500, 102, "Paint.exe", 11, r"C:\Program Files\WindowsApps\Paint\Paint.exe", ""),
            p(600, 77777, "rustc.exe", 90, r"C:\Users\me\.rustup\x\bin\rustc.exe", r"rustc.exe --out-dir C:\Users\me\AppData\Local\Temp\claude\s\2\target"),
        ]
    }

    fn placed(pid: u32) -> Place {
        let all = night();
        let seen = all.iter().map(|(process, details)| (process.pid, Seen { process, details })).collect();
        place(pid, &seen)
    }

    #[test]
    fn builds_belong_to_the_chat_that_started_them() {
        for pid in [100, 101, 102, 103] {
            assert_eq!(placed(pid), Place::Work((29664, 30)), "process {pid}");
        }
        assert_eq!(placed(600), Place::Work((0, 0)), "its chat has ended");
    }

    #[test]
    fn claude_is_its_app_chats_and_search_helpers() {
        for pid in [26412, 26804, 29664, 33516, 17876] {
            assert_eq!(placed(pid), Place::Known("claude"), "process {pid}");
        }
    }

    #[test]
    fn offhand_is_all_that_it_runs_but_not_its_tests() {
        for pid in [9792, 20740, 20476, 12640, 7284, 32408] {
            assert_eq!(placed(pid), Place::Known("offhand"), "process {pid}");
        }
        for pid in [200, 201] {
            assert_eq!(placed(pid), Place::Work((17876, 30)), "process {pid}");
        }
    }

    #[test]
    fn stand_ins_are_not_the_real_apps() {
        assert_eq!(placed(301), Place::Work((17876, 30)));
        assert_eq!(placed(302), Place::Work((17876, 30)), "a pretend Spotify");
    }

    #[test]
    fn windows_parts_and_their_names() {
        assert_eq!(placed(1212), Place::Known("windows"));
        assert_eq!(placed(5548), Place::Known("security"));
        assert_eq!(placed(17200), Place::Known("windowsai"));
        assert_eq!(placed(25944), Place::Known("search"), "the search box");
        assert_eq!(placed(424242), Place::Known("windows"), "unknown number");
    }

    #[test]
    fn a_reused_number_is_not_a_parent() {
        // Paint started before the process that has its parent's number now.
        assert!(matches!(placed(500), Place::Other(p) if p.contains("paint")));
    }

    #[test]
    fn a_shell_you_opened_is_its_own() {
        assert!(matches!(placed(400), Place::Other(p) if p.contains("powershell")));
        assert_eq!(placed(30584), Place::Known("chrome"));
    }

    /// Places what is added to the made-up PC.
    fn with(more: &[(u32, u32, &str, i64, &str, &str)]) -> impl Fn(u32) -> Place + use<> {
        let mut all = night();
        for (pid, parent, exe, created, path, command) in more {
            all.push((Process { pid: *pid, parent: *parent, exe: (*exe).into(), created: *created, ..Default::default() }, Details { path: (*path).into(), command: (*command).into(), ..Default::default() }));
        }
        move |pid| place(pid, &all.iter().map(|(process, details)| (process.pid, Seen { process, details })).collect())
    }

    #[test]
    fn what_you_build_yourself_is_not_a_leftover() {
        let place = with(&[(700, 21464, "mygame.exe", 100, r"C:\code\mygame\target\release\mygame.exe", ""), (701, 99999, "mygame.exe", 100, r"C:\code\mygame\target\release\mygame.exe", ""), (702, 99999, "x.exe", 100, r"C:\Users\me\AppData\Local\Temp\claude\s\2\target\x.exe", "")]);
        assert!(matches!(place(700), Place::Other(_)) && matches!(place(701), Place::Other(_)));
        assert_eq!(place(702), Place::Work((0, 0)));
    }

    #[test]
    fn a_chat_in_a_terminal_is_a_chat() {
        let place = with(&[(710, 21464, "powershell.exe", 100, r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", ""), (711, 710, "claude.exe", 101, r"C:\Users\me\.local\bin\claude.exe", "claude"), (712, 711, "app.exe", 102, r"C:\code\app\target\debug\app.exe", ""), (713, 711, "bash.exe", 103, "", "")]);
        assert_eq!(place(711), Place::Known("claude"));
        assert_eq!((place(712), place(713)), (Place::Work((711, 101)), Place::Work((711, 101))), "its work is in use, not left over");
        assert_eq!(part("claude.exe", &Details { path: r"C:\Users\me\.local\bin\claude.exe".into(), command: "claude".into(), ..Default::default() }), "Chat");
    }

    #[test]
    fn two_command_lines_are_two_things() {
        let bash = r"C:\Program Files\Git\usr\bin\bash.exe";
        let place = with(&[(720, 21464, "bash.exe", 100, bash, ""), (721, 720, "sleep.exe", 101, "", ""), (722, 88888, "bash.exe", 102, bash, "")]);
        assert_eq!(place(720), place(721), "what runs in it goes with it");
        assert_ne!(place(720), place(722), "quitting one would end the other");
    }

    #[test]
    fn test_browsers_are_not_your_chrome() {
        let test = r"C:\Users\me\.cache\puppeteer\chrome\win64-130\chrome.exe";
        let place = with(&[(730, 100, "chrome.exe", 100, test, ""), (731, 88888, "chrome.exe", 100, test, ""), (732, 21464, "chrome.exe", 100, r"C:\Tools\Other\chrome.exe", "")]);
        assert_eq!(place(730), Place::Work((29664, 30)));
        assert!(matches!(place(731), Place::Other(_)) && matches!(place(732), Place::Other(_)));
        assert_eq!(place(29428), Place::Known("chrome"));
    }

    #[test]
    fn offhand_keeps_to_its_own_helpers() {
        let node = r"C:\Program Files\nodejs\node.exe";
        let run = r"node.exe C:\Users\me\Projects\offhand\windows\windows\offhand.js";
        let place = with(&[(740, 20740, "paint.exe", 100, r"C:\Tools\paint.exe", ""), (741, 100, "node.exe", 100, node, run), (742, 741, "claude.exe", 101, "", "claude.exe --print"), (743, 742, "node.exe", 102, node, "node.exe x.js"), (744, 100, "offhand-key.exe", 100, r"C:\Users\me\.offhand\programs\offhand-key.exe", ""), (745, 744, "node.exe", 101, node, run)]);
        assert!(matches!(place(740), Place::Other(_)), "started from its command line, but another app");
        for pid in [741, 742, 743] {
            assert_eq!(place(pid), Place::Work((29664, 30)), "a chat tries it out: {pid}");
        }
        assert_eq!((place(744), place(745)), (Place::Known("offhand"), Place::Known("offhand")), "a chat only put the key in place");
    }

    #[test]
    fn web_pages_belong_to_their_app() {
        let place = with(&[(750, 1, "msedgewebview2.exe", 100, r"C:\W\msedgewebview2.exe", "x --webview-exe-name=One.exe --y"), (751, 1, "msedgewebview2.exe", 100, r"C:\W\msedgewebview2.exe", "x --webview-exe-name=Two.exe --y")]);
        assert_ne!(place(750), place(751));
        assert!(matches!(with(&[(760, 1, "hpsim.exe", 100, r"C:\Tools\hpsim.exe", "")])(760), Place::Other(_)), "a name alone says little when more is known");
    }

    #[test]
    fn helpers_go_to_their_maker_and_parts_to_windows() {
        let mut all = night();
        let mut add = |pid: u32, exe: &str, path: &str, company: &str| all.push((Process { pid, parent: 1212, exe: exe.into(), created: 100, ..Default::default() }, Details { path: path.into(), company: company.into(), ..Default::default() }));
        add(1, "SysInfoCap.exe", r"C:\Windows\System32\DriverStore\x\SysInfoCap.exe", "HP Inc.");
        add(2, "atieclxx.exe", r"C:\Windows\System32\DriverStore\y\atieclxx.exe", "Advanced Micro Devices, Inc.");
        add(3, "TabTip.exe", r"C:\Windows\System32\TabTip.exe", "Microsoft Corporation");
        add(7, "AppHelperCap.exe", "", "");
        add(8, "RtkAudUService64.exe", "", "");
        add(5, "mstsc.exe", r"C:\Windows\System32\mstsc.exe", "Microsoft Corporation");
        add(6, "evil.exe", r"C:\Windows\Temp\evil.exe", "");
        let seen: HashMap<u32, Seen> = all.iter().map(|(process, details)| (process.pid, Seen { process, details })).collect();
        assert_eq!(place(1, &seen), Place::Known("hp"));
        assert_eq!(place(2, &seen), Place::Known("amd"));
        assert_eq!((place(7, &seen), place(8, &seen)), (Place::Known("hp"), Place::Known("realtek")), "only their names are known");
        assert_eq!(place(3, &seen), Place::Known("windows"));
        assert!(matches!(place(5, &seen), Place::Other(_)), "you opened it yourself");
        assert!(matches!(place(6, &seen), Place::Other(_)), "something in the Windows folder that isn't Microsoft's must stay in sight");
    }

    #[test]
    fn every_app_is_explained_once() {
        let mut ids = Vec::new();
        for a in APPS.iter().map(|(_, a)| a).chain(MAKERS.iter().map(|(_, a)| a)).chain([&WINDOWS, &CLAUDE, &WORK, &OFFHAND]) {
            assert!(!ids.contains(&a.id), "{} is there twice", a.id);
            ids.push(a.id);
            assert!(a.what.ends_with('.') && a.why.ends_with('.'), "{}", a.name);
            assert_eq!(known(a.id).unwrap().name, a.name);
        }
        for (names, a) in APPS {
            assert!(names.iter().all(|n| *n == n.to_lowercase()), "{}", a.name);
        }
    }

    #[test]
    fn parts_are_in_plain_words() {
        let d = |command: &str, description: &str| Details { command: command.into(), description: description.into(), ..Default::default() };
        assert_eq!(part("rustc.exe", &d("rustc.exe --crate-name windows --edition", "")), "Compiler, on \u{201C}windows\u{201D}");
        assert_eq!(part("chrome.exe", &d("chrome.exe --type=renderer --x", "Google Chrome")), "Page");
        assert_eq!(part("thing.exe", &d("", "")), "thing");
        assert_eq!(name_of("fancyApp.exe", &d("", "")), "FancyApp");
        assert_eq!(name_of("x.exe", &d("", "Fancy App")), "Fancy App");
    }
}
