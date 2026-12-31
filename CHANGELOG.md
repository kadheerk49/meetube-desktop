<div align="center">

# MeeTube Desktop Changelog

Every MeeTube Desktop release, newest first.

</div>

| Version | Released | Highlights |
| :-- | :-- | :-- |
| [**0.2.5** Beta](#025-beta) | 2026-12-31 | 30 MeeTune themes, ask Gemini about a video, new menu looks |
| [**0.2.1** Beta](#021-beta) | 2026-12-29 | Sign in on Linux, smoother scrolling |
| [**0.2.0** Beta](#020-beta) | 2026-12-27 | MeeTune: YouTube Music on your computer |
| [**0.1.7** Beta](#017-beta) | 2026-12-23 | Video plays on PCs without Vulkan |
| [**0.1.6** Beta](#016-beta) | 2026-12-23 | Downloads, 17 more languages |
| [**0.1.5** Beta](#015-beta) | 2026-12-23 | Hello, desktop |

## 0.2.5 Beta

> **MeeTune, your way**<br>
> 📅 2026-12-31

### ✨ Highlights

- **30 themes for MeeTune:** pick one in MeeTune's settings, or add a theme file of your own. The glass look stays the default.
- **More from your music:** crossfade, skip silence, skip what isn't music, and repeat just a part of a song. You can also stop at the end of a song and hide explicit songs.
- **Your whole library:** make, rename and delete playlists, save the queue as one, drag songs around in the queue, read comments and download songs.
- **Richer lyrics:** word by word where they exist, with a translation or Latin letters under them. If they run early or late, you can shift them.
- **Quicker to use:** press Ctrl + K for a list of what MeeTune can do, P for the mini player, F for full screen and F5 to reload.
- **Ask about this video:** Gemini answers questions about the video you're watching, with your own free key from Google (#4).
- **New menu looks:** liquid glass, frosted, tinted, see-through, solid or AMOLED, as transparent and soft as you like.
- **Hide Shorts:** one switch in Settings keeps them off Home, Subscriptions, search, channels and Up next (#5).

### 🔧 Changed

- **Home refreshes:** click Home in the sidebar to load it again.
- **The small music pill** in MeeTube now has a cross to close it.
- **Playlists page:** all your playlists in one place, with a search. Subscriptions now shows the channels' pictures (#6).
- **Shorts:** save them to a playlist, or download them (#10).
- **Media keys on Linux:** play, pause and skip from your keyboard, your desktop's media controls or playerctl. Thanks to @kadheerk49 (#7).
- **Media keys on Windows** now work for MeeTune too.
- **Links in comments and descriptions:** plain web addresses can be clicked, and you can select and copy the text. Thanks to @kadheerk49 (#13).
- **One window on Linux and Mac:** a YouTube link opens in the MeeTube that is already open, as on Windows (#14).
- **ListenBrainz:** MeeTune can add the songs you play to your ListenBrainz account.

### 🐛 Fixes

- **No video on Mac:** videos play now (#3).
- **Copy, paste and web links** work again on Windows, Linux and Mac (#12).
- **"Not a bot" on a VPN:** on Windows, when you're signed in, a video YouTube blocks this way now plays in YouTube's own player inside MeeTube (#9).
- **Freeze on Intel Arc:** full screen with Ambient mode on should no longer freeze. I have no Arc card to try it on, so tell me if yours still does (#11).
- **Faint text in menus** is easier to read in many MeeTune themes.

## 0.2.1 Beta

> **Sign in on Linux**<br>
> 📅 2026-12-29

### ✨ Highlights

- **Sign in on Linux:** Google's own page opens in a separate window, as on Windows. It needs WebKitGTK 4.1, which many systems have; the README says what to install if yours doesn't.
- **Smoother touchpad scrolling:** fast swipes no longer jump, and the page no longer freezes for a moment when a video passes under the pointer. On Linux, a swipe now glides on after you lift your fingers.
- **Alt + Left goes back**, also while you type in the search box. On a Mac it still moves the cursor by a word there.

### 🐛 Fixes

- **No video on Ubuntu 24.04:** the app asked for videos in a way that older versions of mpv refuse. They play now, and go on where you left off.

## 0.2.0 Beta

> **Hello, MeeTune**<br>
> 📅 2026-12-27

### ✨ Highlights

- **MeeTune:** YouTube Music in the same window, one press away in the sidebar. It has its own Home, Explore, search and library, and a radio that keeps going when the queue ends.
- **Lyrics in time:** the line being sung lights up. Pick from five animations and five fonts, and set the size and the alignment.
- **Your player, your look:** four player styles, four covers with a spinning vinyl among them, and three seek bars, in Settings, MeeTune.
- **Music while you browse:** back in MeeTube, the song goes on in a small pill you can drag where you want it.
- **Colours from the cover:** the window takes the colours of the song, and lights up in those of any cover you point at.

### 🔧 Changed

- **All in your language:** the last English texts, error messages too, are now translated in every language MeeTube has, and what YouTube sends comes in the same one.

### 🐛 Fixes

- **Empty Home after a break:** when MeeTube had been closed for hours, Home could open as if you were signed out. It now waits for your sign-in to be renewed.

## 0.1.7 Beta

> **Video on PCs without Vulkan**<br>
> 📅 2026-12-23

### 🐛 Fixes

- **"libmpv-2.dll didn't load":** on Windows PCs without Vulkan, like older ones and virtual machines, no video played. MeeTube now brings the missing file itself, so there is nothing to install.

## 0.1.6 Beta

> **Downloads**<br>
> 📅 2026-12-23

### ✨ Highlights

- **Downloads:** keep a video as an MP4 in the quality you pick, up to 8K, or only its sound as M4A or MP3 (64 to 320 kbps). The new Downloads page plays them without internet.
- **17 more languages:** MeeTube follows your computer's language, or pick one in Settings, Language and text.
- **Settings in pages:** Appearance, Playback, Sound and the rest each have a page of their own, and scrolling them is smoother.

### 🐛 Fixes

- **Likes and comments:** their counts now come from YouTube, so they no longer go missing on some videos and Shorts. Where the uploader hides the likes, the button says Like.
- **No more boxes for letters:** on Linux and Mac, text in Malayalam, Hindi, Japanese, Arabic and other scripts is now drawn with your system's fonts. On Linux you may need the Noto fonts.
- **Staying signed in:** on Windows, MeeTube now renews your sign-in while it runs. It used to end after about an hour. Sign in once more after this update.

## 0.1.5 Beta

> **Hello, desktop**<br>
> 📅 2026-12-23 · the first beta

### ✨ Highlights

- **MeeTube on your computer:** a light native app for Windows, Linux and Mac, with no ads and the same glass look as on your phone.
- **Your phone is the remote:** link MeeTube or YouTube on your phone with a code in Settings > Phone, then send videos to the PC and control them from the phone, like a TV.
- **Preview on hover:** rest the pointer on a video and it plays right there.
- **Up to 4K:** H.264, VP9 and AV1 play on your graphics card, with chapters and previews on the seek bar.
- **Shorts in their own player:** the next one starts at once, and on Home they sit in one row under the first videos.
- **Live streams:** church services and live streams made for kids play too, with live chat to read.
- **Comments:** replies, and a menu to report one or open its channel. Signed in, you can dislike and reply.
- **Your account (Windows for now):** sign in for your own Home with its topics, subscriptions, likes, history and Watch later.
- **Skip the sponsors:** SponsorBlock skips sponsors, self promotion and subscribe reminders, and dislike counts are back.
- **Sound your way:** equalizer, headphone profiles, volume boost, stable volume and spatial sound.
- **Smooth scrolling:** it keeps your screen's own pace, 144 Hz and more.
- **Glow and looks:** the window takes the colours of the video. Light, dark or pure black, with any accent colour.
- Mini player, picture in picture and cinema mode.
- Queue, captions, transcript, playback speed and a sleep timer.
- Voice search on Windows.

### Good to know

- Linux and Mac are brand new and little tested.
- Signing in works only on Windows for now.
- The files aren't signed. Windows SmartScreen may ask first. On a Mac, try to open the app once, then allow it in System Settings > Privacy & Security.
- Linux needs the system's libmpv: `libmpv2` on Debian and Ubuntu.
- The app tells you when the next beta is out. On Windows it installs it too; on Linux and Mac it opens the download page.
