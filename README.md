# Activity

A task manager for one PC, in Rust. It says in plain words what is using memory and the processor, what started it, and whether it is safe to close. The look follows Apple's Human Interface Guidelines, like Macbar.

## What it does
- **Groups programs into apps**, with names that say what they are: "Rust build, for your chat “My website”" instead of eleven lines of `rustc.exe` and `bash.exe`. A chat's work is found by who started it or, when that has ended, by the mark Claude leaves in what it starts.
- **One bar for all memory** (or the processor), split by app. Click a part of it, or its name below, to pick that app. The others step back in the bar and the graph while one is picked.
- **A timeline of up to 30 minutes.** Click or drag on it to see what was using what at that moment. It marks when memory ran out, when big apps opened and closed, and windows that flashed.
- **Says what each app is**, who started it and whether to close it. A badge on its icon shows that at a glance: green is safe, yellow costs something, red is needed. Quit asks the app nicely, so it can still ask to save. Force Quit asks you first. Windows and its antivirus can't be closed.
- **Storage** (the third tab): what fills the disk, with the same badges. Green is what programs make again by themselves: build files, web caches, old temporary files. It can be cleaned at once or one by one, always after a question. What is yours is only shown.
- **Keep watching** (off at first; the switch is at the bottom right when no app is picked): goes on after the window is closed, starts with Windows, warns when memory runs out, and asks about waste.
- **Asks about waste** in a small message in the lower corner, with Ignore, Always Quit and Quit:

| What it notices | When | Always Quit |
|---|---|---|
| An app in the background keeps the processor busy | most of one core for 5 minutes; 25 for work of a chat that waits | only if nothing can be lost |
| An app's memory only grows | by 400 MB and half its size in 28 minutes, while you don't use it | only if nothing can be lost |
| Several Rust builds at once | 3 with less than 40% of memory free, or 2 with less than 20% | never: it only shows them |
| Programs left by a chat that has ended | 5 minutes, 100 MB | yes |
| Something you quit that Windows started again, and Widgets | 2 minutes, 40 MB | yes |
| Chats that have been idle for 2 hours | 400 MB with less than half of memory free, or 1.5 GB | yes |

  Memory here is what a program holds for itself alone, as in the list. Task Manager and others often count shared parts too: Widgets can show 125 MB there while it holds 11 MB of its own. Then nothing is asked.

  At most one question in 10 minutes, the same one after 4 hours at the earliest, and none while a film or game fills the screen or nobody is there. It never touches Windows, its antivirus, drivers, a chat that is working or what it runs. Your choices are listed above the switch, each with a cross that takes it back.

## Keys
Up, Down, Home, End: pick. Right, Left: show or hide the parts, or move through time while looking back. Just type, or Ctrl+F: search. Delete: quit the picked app. Ctrl+1, Ctrl+2, Ctrl+3: memory, processor, storage. Ctrl+I: the panel at the side. Esc: back. Ctrl+W: close. Ctrl+Q: end it, also when it keeps watching.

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
| `ui.rs` | What the window shows and how it answers. Knows nothing of the window itself. The colours are at its top |
| `ui/paint.rs` | How that looks and how it moves. Everything that moves is on a spring (`go`) |
| `gfx.rs` | Drawing with Direct2D |
| `win.rs` | The window, and how often to draw |
| `close.rs` | Closing: asks first, and never the wrong process |
| `keep.rs` | Watching on in the background, and what you chose |
| `waste.rs` | What counts as waste, and how often to ask. **All the limits are here.** |
| `message.rs` | The small message that asks |
| `storage.rs` | What fills the disk, and cleaning it. **What may be deleted is decided here.** |
| `ui/paint/store.rs` | How the tab about the disk looks |
| `demo.rs`, `shot.rs`, `profile.rs` | A made-up PC, pictures without a window, and where the time goes |

## Testing without touching the screen
`examples/drive.rs` uses the real window on a hidden desktop: clicks, keys, pictures, and how much it uses. `ACTIVITY_HOME` keeps a test's settings apart from the real ones. `activity.exe --demo` opens it with a made-up PC where nothing can be closed.
```
target\release\examples\drive.exe target\release\activity.exe wait 2000 , click 300 376 , save out.png , measure 10 , close
target\release\activity.exe --list --all
```
For the questions about waste, with `ACTIVITY_HOME` set: `ACTIVITY_HASTE=60` makes a minute pass in a second, `ACTIVITY_ONLY` names the one app that may be asked about (without it, none), and `ACTIVITY_TELL` names a file that gets what would have been asked. `drive.exe` has a step for the message: `message 25 Thing 2 out.png` waits 25 seconds for one about Thing, saves it and clicks its right button.
