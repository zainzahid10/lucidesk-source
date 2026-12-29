# Lucidesk

![Lucidesk](docs/thumbnail.jpg)

A different desktop for Windows 10 and 11, written in Rust: its own wallpaper, glass icons, its own bar, search, panels and file manager, and an assistant that runs on your own computer. One program under 2 MB, no browser engine, no account, no ads.

It runs on top of Windows and uses only its documented interfaces; none of its code is copied. One press gives your Windows back as it was.

**See it in 53 seconds** (with sound):

https://github.com/user-attachments/assets/07f66515-340f-49d6-ae1b-d32a76e6f234

![The desktop](docs/desktop.png)

| Hub | Control | Assistant | Setup |
| --- | --- | --- | --- |
| ![Hub](docs/hub.png) | ![Control panel](docs/control.png) | ![Assistant](docs/assistant.png) | ![Setup](docs/setup.png) |

## Download

1. Get `lucidesk.exe` from the [releases](https://github.com/zainzahid10/lucidesk-source/releases) and put it in a folder of its own: its settings and the models you choose are kept beside it.
2. Run it. There is no installer. The program is not signed, so Windows may warn about an unknown publisher; if you would rather not trust a download, [build it yourself](#build).
3. To remove it: open the setup, press "Give my Windows back", quit, and delete the folder.

## Start

Run `lucidesk.exe`. The first time, the setup asks what may change: the desktop, dark apps, the Windows taskbar, the Windows key, starting with Windows, and the lock screen. Nothing changes before you say yes.

If the taskbar of Windows is hidden, a tiny second copy of the program waits in the background and brings it back even when Lucidesk is killed.

- **Hub**: `Ctrl+Alt+Space`, or just type on the desktop. Finds apps, works out sums, starts timers. With no app found, `Enter` asks the assistant.
- **Bar**: it leaves by itself when a film, a game or a page goes full screen.
- **Desktop**: drag icons where you want them. The wallpaper stands still to save power; View, Moving wallpaper brings it to life. A right-click has View, Sort by, Refresh, New, a terminal and more.
- **Right-click anywhere**: one look for every menu, with our commands and all that Windows and other programs offer (Open with, Send to, New, VS Code, Git, your archiver).

  ![A menu](docs/menu.png)
- **Lock screen**: the sky of the desktop behind the clock of Windows. The clock and the sign-in stay those of Windows, because no program may change them.
- **This PC**: every drive with its free space, your folders, the network and the Recycle Bin, where a right-click puts things back.

  ![This PC](docs/this-pc.png)
- **Files**: copy, move, rename and delete (to the Recycle Bin).
- **Control and Time**: Wi-Fi, Bluetooth, airplane mode, volume, brightness, battery, media, calendar, timer.
- **Give my Windows back**: in the setup. Right-click the desktop or the bar to get there.

## The assistant

Say "Hello Jarvis" (or another name you choose) after switching on waiting for the name. A light drops in from the upper edge of the screen, says "At your service. What do you need?", and glows with your voice and its own. Go on talking without the name; say "Shut down, Jarvis", or nothing, and it is gone until you greet it again. It never takes the keyboard from what you are doing, and a press on it sends it away. "Hello Jarvis, open Chrome" works in one go, and so does "Hello buddy". The name without a greeting does not wake it.

![Called by its name](docs/called.png)

`Ctrl+Alt+J` opens its panel, for typing and for reading what was said. It knows these without thinking, in English and Roman Urdu: "open YouTube in Chrome", "Chrome mein Work wali profile kholo", "search lofi on YouTube", "new tab", "scroll down", "type hello", "take a screenshot", "open display settings", "find the file budget", volume, brightness, timers, music and more. Everything else goes to the model, which takes a few seconds. "Restart the computer" is done only after a second yes.

The speaker button there changes between the voices that are here, and none.

The setup looks at your memory, processor and graphics, recommends a model that fits, and says how large it is. It downloads only after your yes, checks every file, and continues where a broken download stopped.

| Part | What | License |
| --- | --- | --- |
| Mind | Qwen, five sizes, on [llama.cpp](https://github.com/ggml-org/llama.cpp) | Apache-2.0, MIT |
| Ears | Whisper on [whisper.cpp](https://github.com/ggml-org/whisper.cpp) | MIT |
| Voice | Kokoro on [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx), or the voices of Windows | Apache-2.0 |

Simple commands in English and Roman Urdu work without any model. The assistant can open and close things and change settings; it has no command to delete, send or buy. It types and presses keys only in the window in front, and only when asked; Enter only when you say "press enter".

**The internet** is off until you press the globe in its panel. Then it may look up the weather ([Open-Meteo](https://open-meteo.com)), headlines (BBC), rates of money ([ExchangeRate-API](https://www.exchangerate-api.com)) and facts (Wikipedia, Wikidata). It thinks on your computer either way. What it reads there can only become words: no page can make it do anything.

**Browser profiles.** To open them by name it reads their names from the settings of Chrome, Edge and Brave, and nothing else there.

**Privacy.** Your voice and your conversation stay on your computer. While it waits to be greeted the microphone is on; anything else is dropped at once and nothing is recorded. The network is used to download the models you asked for and, with the globe on, for the words it looks up.

**Battery.** At rest it draws nothing, and the wallpaper is one still picture. Waiting for its name is done by the small recogniser that comes with Windows, some thousandths of a second for a sentence; Whisper is only woken when that one heard something like "Hello Jarvis". It needs the English speech recognition of Windows; without it Whisper hears every sentence, which costs far more. In a loud room it is still what costs most: switch it off there and use `Ctrl+Alt+J`.

## What it needs

- Windows 10 (version 1809 or newer) or Windows 11, 64 bit. Checked on Windows 11 only so far; on Windows 10 it uses the icon font that is there, and reports are welcome.
- No special graphics card. The wallpaper measures the card and draws as finely as it can afford; without any card the processor draws a still picture.
- About 130 MB of memory without the assistant. The assistant takes about 1 to 4 GB more with the three models for laptops, and gives it back when you stop talking.

## Good to know

- The bar is at the lower edge. Right-click it to move it to the top.
- The ears mishear now and then, more so with noise or an accent.
- Task View keeps the wallpaper of Windows.
- "Give my Windows back" restores the lock picture you had. If it was Windows Spotlight, it opens the settings page where Spotlight is chosen, because a program cannot do that.
- The natural voice speaks English only and needs time to think: 2 to 5 seconds for a short sentence on a laptop processor from 2020. A [Piper voice for sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx/releases/tag/tts-models), unpacked into `ai\speaker`, is several times as quick and is used first; read the license in its `MODEL_CARD`, because not every one is free. Each needs an English voice of Windows, which tells it how words sound.
- Files dragged from File Explorer cannot be dropped on this desktop yet.
- Tray icons and notifications of other programs are not shown yet.
- Windows speaks only the languages whose voices are installed.
- The program is not signed, so Smart App Control blocks it when it is on.

## Build

You need [Rust](https://rustup.rs) on 64-bit Windows. Its installer offers the Microsoft build tools if they are missing.

```
git clone https://github.com/zainzahid10/lucidesk-source.git
cd lucidesk-source
cargo build --release
```

The program is then `target\release\lucidesk.exe`.

`cargo test` runs the tests. `test/live.ps1` uses the real program on your desktop and measures it (`-Desk` for the setup, the desktop and the assistant); leave the mouse and keyboard alone for about a minute. `test/fullscreen.ps1` checks that the bar makes room for films, `test/menu.ps1` and `test/desk-menu.ps1` check the right-click menus.

To test with real models: set `LUCIDESK_AI` to the folder that holds them.

## Contribute

Bugs and ideas: [open an issue](https://github.com/zainzahid10/lucidesk-source/issues). Code: fork the repository, make a branch, and send a pull request; [CONTRIBUTING.md](CONTRIBUTING.md) has the few rules.

## License

MIT
