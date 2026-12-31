# Activity

A task manager for one PC, in Rust. It says in plain words what is using memory and the processor, what started it, and whether it is safe to close. The look follows Apple's Human Interface Guidelines, like Macbar.

## Install (Windows 11)
You need Git, [Rust](https://rustup.rs) and the Visual Studio C++ Build Tools. In PowerShell:
```powershell
winget install Git.Git Rustlang.Rustup
winget install Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```
Open a new PowerShell window, then:
```powershell
git clone https://github.com/rohitargulkar/activity
cd activity
cargo build --release
powershell -ExecutionPolicy Bypass -File install.ps1
```
Open **Activity** from the Start menu.

## What it does
- **Groups programs into apps**, with names that say what they are: "Rust build, for your chat “My website”" instead of eleven lines of `rustc.exe` and `bash.exe`. A chat's work is found by who started it or, when that has ended, by the mark Claude leaves in what it starts.
- **One bar for all memory** (or the processor), split by app.
- **A timeline of up to 30 minutes.** Click or drag on it to see what was using what at that moment. It marks when memory ran out, when big apps opened and closed, and windows that flashed.
- **Says what each app is**, who started it and whether to close it. Quit asks the app nicely, so it can still ask to save. Force Quit asks you first. Windows and its antivirus can't be closed.
- **Keep watching** (off at first; the switch is at the bottom right when no app is picked): goes on after the window is closed, starts with Windows, and warns when memory runs out.

## Keys
Up, Down, Home, End: pick. Right, Left: show or hide the parts, or move through time while looking back. Just type, or Ctrl+F: search. Delete: quit the picked app. Ctrl+1, Ctrl+2: memory, processor. Ctrl+I: the panel at the side. Esc: back. Ctrl+W: close. Ctrl+Q: end it, also when it keeps watching.

## Build, test, install
```
bash build.sh test
bash build.sh build --release
powershell -ExecutionPolicy Bypass -File install.ps1
```
`build.sh` waits for the Macbar builds: one build at a time on this PC. Install from a normal terminal, not from inside the Claude app, which gets a private copy of AppData and the registry.

## How it is made
| File | What is in it |
|---|---|
| `sample.rs` | What Windows says about every process, in one call |
| `look.rs` | One look at the PC, on a thread of its own |
| `kinds.rs` | Which app a process belongs to, and all the plain words. **Add an app here.** |
| `model.rs` | The apps with their numbers, the timeline, what happened |
| `ui.rs` | What the window shows and how it answers. Knows nothing of the window itself |
| `gfx.rs` | Drawing with Direct2D |
| `win.rs` | The window, and how often to draw |
| `close.rs` | Closing: asks first, and never the wrong process |
| `keep.rs` | Watching on in the background |
| `demo.rs`, `shot.rs`, `profile.rs` | A made-up PC, pictures without a window, and where the time goes |

## Testing without touching the screen
`examples/drive.rs` uses the real window on a hidden desktop: clicks, keys, pictures, and how much it uses. `ACTIVITY_HOME` keeps a test's settings apart from the real ones. `activity.exe --demo` opens it with a made-up PC where nothing can be closed.
```
target\release\examples\drive.exe target\release\activity.exe wait 2000 , click 300 376 , save out.png , measure 10 , close
target\release\activity.exe --list --all
```
